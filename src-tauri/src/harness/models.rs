//! Ask a cloud provider which models the user's key can actually use.
//!
//! Model IDs change every few months. Rather than ship a list that goes stale, the
//! Models page asks the provider directly and only falls back to a short built-in
//! list when there is no key yet or the network is unavailable.

use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CloudModel {
    /// Exact string to send as `model`.
    pub id: String,
    /// Human name when the provider gives one, otherwise the id.
    pub label: String,
    /// Context window in tokens, when the provider reports it.
    pub context: Option<u64>,
}

/// Words that mark a model as something other than a text chat model (speech, images,
/// embeddings, …). Scout needs text in, text + tool calls out.
const NON_CHAT_MARKERS: &[&str] = &[
    "embedding",
    "embed",
    "whisper",
    "tts",
    "transcribe",
    "audio",
    "realtime",
    "live",
    "image",
    "imagen",
    "banana",
    "dall-e",
    "sora",
    "veo",
    "omni",
    "moderation",
    "search",
    "instruct",
    "babbage",
    "davinci",
    "robotics",
    "aqa",
];

fn looks_like_chat_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    !NON_CHAT_MARKERS.iter().any(|m| lower.contains(m))
}

fn get_json(url: &str, headers: &[(&str, String)]) -> Result<Value> {
    let mut req = ureq::get(url).timeout(Duration::from_secs(20));
    for (name, value) in headers {
        req = req.set(name, value);
    }
    match req.call() {
        Ok(resp) => Ok(resp.into_json()?),
        Err(ureq::Error::Status(code, _)) if code == 401 || code == 403 => Err(anyhow!(
            "The provider did not accept this API key. Check that it is correct and still active."
        )),
        Err(ureq::Error::Status(code, _)) => Err(anyhow!(
            "The provider answered with an error ({code}) when asked for its models."
        )),
        Err(_) => Err(anyhow!(
            "Could not reach the provider. Check your internet connection."
        )),
    }
}

fn bearer(key: Option<&str>) -> Vec<(&'static str, String)> {
    match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => vec![("Authorization", format!("Bearer {k}"))],
        None => Vec::new(),
    }
}

fn require_key(key: Option<&str>) -> Result<String> {
    key.map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Add your API key first."))
}

fn data_array(val: &Value) -> Vec<Value> {
    val.get("data")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("")
}

/// Anthropic: `GET /v1/models`, newest first, paginated.
fn list_anthropic(api_key: Option<&str>, base_url: Option<&str>) -> Result<Vec<CloudModel>> {
    let key = require_key(api_key)?;
    let base = base_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://api.anthropic.com/v1")
        .trim_end_matches('/')
        .to_string();
    let headers = [
        ("x-api-key", key),
        ("anthropic-version", "2023-06-01".to_string()),
    ];

    let mut out = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..5 {
        let mut url = format!("{base}/models?limit=100");
        if let Some(a) = &after {
            url.push_str(&format!("&after_id={a}"));
        }
        let val = get_json(&url, &headers)?;
        for m in data_array(&val) {
            let id = str_field(&m, "id");
            if id.is_empty() {
                continue;
            }
            let name = str_field(&m, "display_name");
            out.push(CloudModel {
                id: id.to_string(),
                label: if name.is_empty() { id.to_string() } else { name.to_string() },
                context: m.get("max_input_tokens").and_then(|v| v.as_u64()),
            });
        }
        let has_more = val.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false);
        after = val.get("last_id").and_then(|v| v.as_str()).map(str::to_string);
        if !has_more || after.is_none() {
            break;
        }
    }
    Ok(out)
}

/// OpenAI and anything that copies its `GET /models` shape (Gemini's compatibility
/// layer, custom endpoints). Sorted newest first when the provider gives dates.
fn list_openai_shaped(url: &str, api_key: Option<&str>, chat_only: bool) -> Result<Vec<CloudModel>> {
    let val = get_json(url, &bearer(api_key))?;
    let mut rows: Vec<(i64, CloudModel)> = Vec::new();
    for m in data_array(&val) {
        // Gemini returns ids as "models/gemini-…"; chat completions takes the bare id.
        let id = str_field(&m, "id").trim_start_matches("models/");
        if id.is_empty() || (chat_only && !looks_like_chat_model(id)) {
            continue;
        }
        let name = str_field(&m, "display_name");
        rows.push((
            m.get("created").and_then(|v| v.as_i64()).unwrap_or(0),
            CloudModel {
                id: id.to_string(),
                label: if name.is_empty() { id.to_string() } else { name.to_string() },
                context: None,
            },
        ));
    }
    // Stable sort: providers that send no dates keep their own order.
    rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    Ok(rows.into_iter().map(|(_, m)| m).collect())
}

/// OpenRouter's list is public and carries capabilities, so filter precisely: text
/// output, tool calling supported, and no batch-only variants.
fn list_openrouter(api_key: Option<&str>) -> Result<Vec<CloudModel>> {
    let val = get_json("https://openrouter.ai/api/v1/models", &bearer(api_key))?;
    let mut rows: Vec<(i64, CloudModel)> = Vec::new();
    for m in data_array(&val) {
        let id = str_field(&m, "id");
        if id.is_empty() || id.ends_with(":batch") {
            continue;
        }
        let has_tools = m
            .get("supported_parameters")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().any(|p| p.as_str() == Some("tools")))
            .unwrap_or(false);
        let text_only_output = m
            .pointer("/architecture/output_modalities")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().all(|p| p.as_str() == Some("text")))
            .unwrap_or(true);
        if !has_tools || !text_only_output {
            continue;
        }
        let name = str_field(&m, "name");
        rows.push((
            m.get("created").and_then(|v| v.as_i64()).unwrap_or(0),
            CloudModel {
                id: id.to_string(),
                label: if name.is_empty() { id.to_string() } else { name.to_string() },
                context: m.get("context_length").and_then(|v| v.as_u64()),
            },
        ));
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    Ok(rows.into_iter().map(|(_, m)| m).collect())
}

pub fn list_cloud_models(
    provider: &str,
    api_key: Option<&str>,
    base_url: Option<&str>,
) -> Result<Vec<CloudModel>> {
    match provider {
        "anthropic" => list_anthropic(api_key, base_url),
        "openai" => {
            require_key(api_key)?;
            list_openai_shaped("https://api.openai.com/v1/models", api_key, true)
        }
        "gemini" => {
            require_key(api_key)?;
            let all = list_openai_shaped(
                "https://generativelanguage.googleapis.com/v1beta/openai/models",
                api_key,
                true,
            )?;
            Ok(all.into_iter().filter(|m| m.id.starts_with("gemini")).collect())
        }
        "openrouter" => list_openrouter(api_key),
        "custom" => {
            let base = base_url
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("Enter the base URL of your endpoint first."))?;
            let url = format!("{}/models", base.trim_end_matches('/'));
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err(anyhow!("The base URL must start with http:// or https://"));
            }
            list_openai_shaped(&url, api_key, false)
        }
        other => Err(anyhow!("Unknown provider: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_non_chat_models() {
        assert!(looks_like_chat_model("gpt-6.2-sol"));
        assert!(looks_like_chat_model("gemini-4-hydrogen"));
        assert!(!looks_like_chat_model("text-embedding-3-large"));
        assert!(!looks_like_chat_model("gemini-4-live"));
        assert!(!looks_like_chat_model("gpt-realtime"));
    }

    #[test]
    fn asks_for_a_key_before_calling_out() {
        let err = list_cloud_models("openai", Some("  "), None).unwrap_err();
        assert!(err.to_string().contains("API key"));
        assert!(list_cloud_models("custom", None, None).is_err());
        assert!(list_cloud_models("nope", None, None).is_err());
    }

    /// Hits the network (OpenRouter's list is public, no key). Run with `--ignored`.
    #[test]
    #[ignore]
    fn openrouter_live_list_has_tool_capable_models() {
        let models = list_cloud_models("openrouter", None, None).expect("list loads");
        assert!(models.len() > 20);
        assert!(models.iter().all(|m| !m.id.ends_with(":batch")));
        assert!(models.iter().any(|m| m.id.starts_with("anthropic/")));
    }
}
