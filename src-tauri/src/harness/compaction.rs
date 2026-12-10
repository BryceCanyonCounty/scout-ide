use crate::analyzer::analyze_workspace;
use crate::harness::AgentMessage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextBudgetInfo {
    pub estimated_tokens: usize,
    pub max_tokens: usize,
    pub usage_pct: u8,
    pub compacted: bool,
}

/// Fast, conservative token estimator (~3.7 chars per token for Lua/JSON code).
pub fn estimate_tokens(text: &str) -> usize {
    (text.len() / 4).max(1)
}

pub fn max_context_for_provider(provider: &str) -> usize {
    match provider {
        "slm" => 24_000, // Qwen3.5-4B/2B runs 32K comfortably with Q8 KV cache
        "anthropic" => 160_000,
        "gemini" => 180_000,
        "openai" | "openrouter" => 120_000,
        _ => 32_000,
    }
}

/// Build a compact, high-signal RedM Repo Map (<1,400 chars) so the agent instantly knows
/// the detected frameworks, resources, and top exports/events without burning tool turns.
pub fn build_compact_repo_map(workspace_root: Option<&str>) -> String {
    let Some(ws) = workspace_root.filter(|s| !s.trim().is_empty()) else {
        return String::new();
    };
    let p = Path::new(ws);
    if !p.is_dir() {
        return String::new();
    }
    let analysis = analyze_workspace(p, None);
    let mut out = String::from("## Workspace RedM Repo Map\n");
    if !analysis.frameworks.is_empty() {
        let fws: Vec<String> = analysis
            .frameworks
            .iter()
            .map(|f| format!("{} ({})", f.label, f.resources.len()))
            .collect();
        out.push_str(&format!("Detected Frameworks: {}\n", fws.join(", ")));
    }
    if !analysis.resources.is_empty() {
        let names: Vec<String> = analysis
            .resources
            .iter()
            .take(35)
            .map(|r| {
                if r.has_nui {
                    format!("{}[NUI]", r.name)
                } else {
                    r.name.clone()
                }
            })
            .collect();
        out.push_str(&format!(
            "Resources ({} total): {}\n",
            analysis.resources.len(),
            names.join(", ")
        ));
    }
    let err_count = analysis
        .diagnostics
        .iter()
        .filter(|d| d.severity == "error")
        .count();
    let warn_count = analysis
        .diagnostics
        .iter()
        .filter(|d| d.severity == "warning")
        .count();
    out.push_str(&format!(
        "Workspace Health: {} errors, {} warnings across {} indexed events/exports.\n",
        err_count,
        warn_count,
        analysis.events.len()
    ));
    out
}

/// Auto-compact older chat turns into a structured Working State Handoff when exceeding 72% budget,
/// eliminating context rot and premature "context anxiety".
pub fn compact_chat_history(
    history: &[AgentMessage],
    provider: &str,
    force: bool,
) -> (Vec<AgentMessage>, ContextBudgetInfo) {
    let max_tokens = max_context_for_provider(provider);
    let raw_tokens: usize = history
        .iter()
        .map(|m| estimate_tokens(&m.content) + 12)
        .sum();

    let threshold = (max_tokens * 72) / 100;
    if !force && raw_tokens < threshold && history.len() <= 16 {
        let pct = ((raw_tokens * 100) / max_tokens).min(100) as u8;
        return (
            history.to_vec(),
            ContextBudgetInfo {
                estimated_tokens: raw_tokens,
                max_tokens,
                usage_pct: pct,
                compacted: false,
            },
        );
    }

    // Keep the most recent 4 messages verbatim and compress everything older into a handoff block
    let keep_tail = history.len().min(4);
    let split_at = history.len().saturating_sub(keep_tail);
    let older = &history[..split_at];
    let recent = &history[split_at..];

    let pairs: Vec<(String, String)> = older.iter().map(|m| (m.role.clone(), m.content.clone())).collect();
    let handoff = handoff_text(&pairs);

    let mut compacted = Vec::with_capacity(recent.len() + 1);
    if !older.is_empty() {
        compacted.push(AgentMessage {
            role: "user".into(),
            content: handoff,
        });
    }
    compacted.extend_from_slice(recent);

    let new_tokens: usize = compacted
        .iter()
        .map(|m| estimate_tokens(&m.content) + 12)
        .sum();
    let pct = ((new_tokens * 100) / max_tokens).min(100) as u8;

    (
        compacted,
        ContextBudgetInfo {
            estimated_tokens: new_tokens,
            max_tokens,
            usage_pct: pct,
            compacted: !older.is_empty(),
        },
    )
}

/// Mask bulky tool outputs from older steps inside an active multi-step agent loop
/// while keeping the latest tool responses intact (2025/2026 observation masking pattern).
pub fn mask_old_tool_outputs(messages: &mut [Value], keep_recent: usize) {
    let len = messages.len();
    if len <= keep_recent + 2 {
        return;
    }
    let cutoff = len.saturating_sub(keep_recent);
    for msg in messages.iter_mut().take(cutoff).skip(1) {
        let is_tool = msg.get("role").and_then(|v| v.as_str()) == Some("tool");
        if is_tool {
            if let Some(txt) = msg.get("content").and_then(|v| v.as_str()) {
                if txt.len() > 650 {
                    let preview: String = txt.chars().take(280).collect();
                    msg["content"] = Value::String(format!(
                        "{}...\n[Scout Context Mask: {} chars omitted from earlier step to save KV cache]",
                        preview,
                        txt.len() - 280
                    ));
                }
            }
        }
    }
}

/// One short line per earlier turn, newest kept when there are too many to list.
fn handoff_text(older: &[(String, String)]) -> String {
    const MAX_CHARS: usize = 6_000;
    let mut lines: Vec<String> = older
        .iter()
        .enumerate()
        .map(|(idx, (role, content))| {
            let snippet: String = content.replace('\n', " ").chars().take(220).collect();
            format!("- [Turn {} · {}] {}\n", idx + 1, role, snippet)
        })
        .collect();
    let mut total: usize = lines.iter().map(|l| l.len()).sum();
    let mut dropped = 0;
    while total > MAX_CHARS && lines.len() > 1 {
        total -= lines.remove(0).len();
        dropped += 1;
    }
    let mut handoff = String::from(
        "## Compacted Session Working State (Auto-Handoff)\nEarlier conversation was condensed to preserve context quality:\n",
    );
    if dropped > 0 {
        handoff.push_str(&format!("- ({} older turns left out)\n", dropped));
    }
    for l in lines {
        handoff.push_str(&l);
    }
    handoff
}

// ---------- Whole-request size ----------

/// Tokens in a piece of a request, counted on the careful side (about 3.5 characters per
/// token, which suits code and JSON), so a request is never thought smaller than it is.
pub fn estimate_value_tokens(v: &Value) -> usize {
    let len = match v {
        Value::String(s) => s.len(),
        other => serde_json::to_string(other).map(|s| s.len()).unwrap_or(0),
    };
    (len * 2).div_ceil(7)
}

/// Everything one model call sends: the instructions, the tool list and every message
/// (attachments, the open file, tool results and earlier tool-call arguments included).
pub fn estimate_request_tokens(system: &str, tools: &Value, messages: &[Value]) -> usize {
    let fixed = if system.is_empty() { 0 } else { (system.len() * 2).div_ceil(7) };
    fixed + estimate_value_tokens(tools) + messages_tokens(messages)
}

fn messages_tokens(messages: &[Value]) -> usize {
    messages.iter().map(|m| estimate_value_tokens(m) + 4).sum()
}

/// How big a request may get before Scout makes room: 85% of the model's window, less what
/// the reply itself may use.
pub fn request_limit(provider: &str, reply_tokens: usize) -> usize {
    let window = max_context_for_provider(provider);
    (window * 85 / 100).min(window.saturating_sub(reply_tokens))
}

/// The most one tool result may hold, in characters: about a fifth of the model's window.
pub fn tool_result_cap_chars(provider: &str) -> usize {
    (max_context_for_provider(provider) * 4 / 5).clamp(8_000, 60_000)
}

/// The meter shown in the panel, for a whole request.
pub fn budget_for(provider: &str, estimated_tokens: usize, compacted: bool) -> ContextBudgetInfo {
    let max_tokens = max_context_for_provider(provider);
    ContextBudgetInfo {
        estimated_tokens,
        max_tokens,
        usage_pct: ((estimated_tokens * 100) / max_tokens.max(1)).min(100) as u8,
        compacted,
    }
}

/// True when a provider turned a request down because it did not fit the model's window.
pub fn is_context_overflow(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    let rejected = m.contains("(400)") || m.contains("(413)") || m.contains("context_length_exceeded");
    rejected
        && (m.contains("context") || m.contains("too long") || m.contains("too many tokens") || m.contains("n_ctx"))
}

/// What `fit_request` did.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct RequestFit {
    pub estimated_tokens: usize,
    /// Earlier turns were summarised.
    pub summarized: bool,
    /// Bulky older tool results or tool-call arguments were shortened.
    pub shortened: bool,
}

/// Make one request fit the model's window.
///
/// `messages` is everything sent as messages; `history` is where the earlier chat turns sit in
/// it (start, count), and the message right after them is this turn's request. `fixed_tokens`
/// is whatever is sent outside `messages` (instructions, tool list). With `force` (after the
/// model said the request was too long) every step runs even if the estimate looks fine.
///
/// In order: shorten bulky results and arguments from earlier steps, summarise earlier
/// turns, shorten harder, and last of all shorten the request and the newest result.
pub fn fit_request(
    messages: &mut Vec<Value>,
    history: &mut (usize, usize),
    fixed_tokens: usize,
    limit: usize,
    force: bool,
) -> RequestFit {
    let est = |m: &Vec<Value>| fixed_tokens + messages_tokens(m);
    let mut fit = RequestFit { estimated_tokens: est(messages), ..Default::default() };
    if !force && fit.estimated_tokens <= limit {
        return fit;
    }
    let request_at = history.0 + history.1;

    // 1. Earlier steps of this turn (the newest two messages stay whole).
    let recent_from = messages.len().saturating_sub(2).max(request_at + 1);
    for m in messages.iter_mut().take(recent_from).skip(request_at + 1) {
        fit.shortened |= shorten_strings(m, 1_200);
    }
    fit.estimated_tokens = est(messages);
    if !force && fit.estimated_tokens <= limit {
        return fit;
    }

    // 2. Earlier turns become one summary.
    if history.1 > 0 {
        let older: Vec<(String, String)> = messages[history.0..request_at]
            .iter()
            .map(|m| {
                let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user").to_string();
                let content = match m.get("content") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                };
                (role, content)
            })
            .collect();
        let summary = serde_json::json!({ "role": "user", "content": handoff_text(&older) });
        messages.splice(history.0..request_at, [summary]);
        history.1 = 1;
        fit.summarized = true;
        fit.estimated_tokens = est(messages);
        if !force && fit.estimated_tokens <= limit {
            return fit;
        }
    }

    // 3. Everything but the request and the newest message, harder.
    let request_at = history.0 + history.1;
    let last = messages.len().saturating_sub(1);
    for (i, m) in messages.iter_mut().enumerate().skip(request_at + 1) {
        if i < last {
            fit.shortened |= shorten_strings(m, 300);
        }
    }
    fit.estimated_tokens = est(messages);
    if fit.estimated_tokens <= limit {
        return fit;
    }

    // 4. Still too big: the request and the newest result share what is left.
    let others: usize = fixed_tokens
        + messages
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != request_at && *i != last)
            .map(|(_, m)| estimate_value_tokens(m) + 4)
            .sum::<usize>();
    // Three characters a token, less room for the notes and the JSON around each text.
    let room_chars = limit.saturating_sub(others) * 3;
    let parts = if last == request_at { 1 } else { 2 };
    let each = (room_chars / parts).saturating_sub(300).max(1_000);
    fit.shortened |= shorten_strings(&mut messages[request_at], each);
    if last != request_at {
        fit.shortened |= shorten_strings(&mut messages[last], each);
    }
    fit.estimated_tokens = est(messages);
    fit
}

/// Keys whose text must go back exactly as the provider sent it (ids, signed reasoning).
const KEEP_KEYS: &[&str] = &[
    "id", "call_id", "tool_use_id", "tool_call_id", "name", "role", "type", "signature", "encrypted_content", "data",
];

/// Shorten every string longer than `max` characters inside `v`, keeping its start and end.
/// Tool-call arguments sent as a JSON string stay valid JSON. Returns whether anything changed.
pub fn shorten_strings(v: &mut Value, max: usize) -> bool {
    match v {
        Value::String(s) if s.chars().count() > max => {
            *s = shorten_text(s, max);
            true
        }
        Value::String(_) => false,
        Value::Array(items) => items.iter_mut().fold(false, |acc, i| shorten_strings(i, max) | acc),
        Value::Object(obj) => {
            let kind = obj.get("type").and_then(|t| t.as_str()).unwrap_or("");
            if matches!(kind, "reasoning" | "thinking" | "redacted_thinking") {
                return false;
            }
            let mut changed = false;
            for (key, val) in obj.iter_mut() {
                if KEEP_KEYS.contains(&key.as_str()) {
                    continue;
                }
                if key == "arguments" {
                    if let Value::String(raw) = val {
                        if let Ok(mut parsed) = serde_json::from_str::<Value>(raw) {
                            if shorten_strings(&mut parsed, max) {
                                *raw = parsed.to_string();
                                changed = true;
                            }
                            continue;
                        }
                    }
                }
                changed |= shorten_strings(val, max);
            }
            changed
        }
        _ => false,
    }
}

/// Keep the start and the end of `text` (two thirds and one third of `max` characters) with a
/// note in between saying how much was left out.
pub fn shorten_text(text: &str, max: usize) -> String {
    let total = text.chars().count();
    if total <= max {
        return text.to_string();
    }
    let head = max * 2 / 3;
    let tail = max - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(total - tail).collect();
    format!(
        "{start}\n[... {} characters left out here to save room. Read the file again if you need this part.]\n{end}",
        total - head - tail
    )
}

#[cfg(test)]
mod request_size_tests {
    use super::*;
    use serde_json::json;

    fn tool_msg(len: usize) -> Value {
        json!({ "role": "tool", "tool_call_id": "c1", "content": "x".repeat(len) })
    }

    #[test]
    fn the_estimate_counts_the_whole_request() {
        let tools = json!([{ "type": "function", "function": { "name": "read_file", "description": "d".repeat(700) } }]);
        let small = estimate_request_tokens("", &tools, &[json!({ "role": "user", "content": "hi" })]);
        let system = "s".repeat(7_000);
        let with_system = estimate_request_tokens(&system, &tools, &[json!({ "role": "user", "content": "hi" })]);
        assert!(with_system >= small + 2_000, "the system prompt counts");
        assert!(small >= 200, "the tool list counts");
        let call = json!({ "role": "assistant", "tool_calls": [{ "id": "c1", "function": {
            "name": "write_file", "arguments": json!({ "path": "a.lua", "content": "y".repeat(35_000) }).to_string() } }] });
        let with_call = estimate_request_tokens("", &tools, &[call]);
        assert!(with_call >= 10_000, "earlier write_file contents count: {with_call}");
        // Careful side: never fewer than one token per four characters.
        assert!(estimate_value_tokens(&Value::String("z".repeat(4_000))) >= 1_000);
    }

    #[test]
    fn a_request_that_fits_is_left_alone() {
        let mut msgs = vec![json!({ "role": "system", "content": "sys" }), json!({ "role": "user", "content": "do it" })];
        let mut history = (1, 0);
        let fit = fit_request(&mut msgs, &mut history, 100, 20_000, false);
        assert!(!fit.summarized && !fit.shortened);
        assert_eq!(msgs.len(), 2);
    }

    #[test]
    fn old_tool_results_and_arguments_shrink_first() {
        let mut msgs = vec![
            json!({ "role": "system", "content": "sys" }),
            json!({ "role": "user", "content": "please fix it" }),
            json!({ "role": "assistant", "tool_calls": [{ "id": "c0", "function": {
                "name": "write_file", "arguments": json!({ "path": "a.lua", "content": "y".repeat(40_000) }).to_string() } }] }),
            tool_msg(40_000),
            json!({ "role": "assistant", "content": "", "tool_calls": [] }),
            tool_msg(2_000),
        ];
        let mut history = (1, 0);
        let fit = fit_request(&mut msgs, &mut history, 2_500, 12_000, false);
        assert!(fit.shortened);
        assert!(fit.estimated_tokens <= 12_000, "{fit:?}");
        // The arguments are still valid JSON with the path intact.
        let args = msgs[2].pointer("/tool_calls/0/function/arguments").and_then(|a| a.as_str()).unwrap();
        let parsed: Value = serde_json::from_str(args).unwrap();
        assert_eq!(parsed["path"], "a.lua");
        // The newest result and the request are whole.
        assert_eq!(msgs[5]["content"].as_str().unwrap().len(), 2_000);
        assert_eq!(msgs[1]["content"], "please fix it");
    }

    #[test]
    fn earlier_turns_are_summarised_when_shrinking_is_not_enough() {
        let mut msgs = vec![json!({ "role": "system", "content": "sys" })];
        for i in 0..10 {
            msgs.push(json!({ "role": if i % 2 == 0 { "user" } else { "assistant" }, "content": "t".repeat(8_000) }));
        }
        msgs.push(json!({ "role": "user", "content": "User Request:\nnow do this" }));
        let mut history = (1, 10);
        let fit = fit_request(&mut msgs, &mut history, 2_500, 10_000, false);
        assert!(fit.summarized);
        assert_eq!(history, (1, 1));
        assert_eq!(msgs.len(), 3);
        assert!(fit.estimated_tokens <= 10_000, "{fit:?}");
        assert!(msgs[2]["content"].as_str().unwrap().ends_with("now do this"));
    }

    #[test]
    fn a_forced_fit_still_keeps_the_users_request() {
        let mut msgs = vec![
            json!({ "role": "system", "content": "sys" }),
            json!({ "role": "user", "content": format!("{}\nUser Request:\nkeep me", "a".repeat(60_000)) }),
            tool_msg(60_000),
        ];
        let mut history = (1, 0);
        let fit = fit_request(&mut msgs, &mut history, 2_500, 9_000, true);
        assert!(fit.estimated_tokens <= 9_000, "{fit:?}");
        assert!(msgs[1]["content"].as_str().unwrap().ends_with("keep me"));
    }

    #[test]
    fn signed_reasoning_is_never_touched() {
        let mut v = json!({ "role": "assistant", "content": [
            { "type": "thinking", "thinking": "t".repeat(5_000), "signature": "s".repeat(5_000) },
            { "type": "tool_use", "id": "toolu_1", "name": "write_file", "input": { "content": "c".repeat(5_000) } }
        ]});
        assert!(shorten_strings(&mut v, 300));
        assert_eq!(v.pointer("/content/0/thinking").unwrap().as_str().unwrap().len(), 5_000);
        assert!(v.pointer("/content/1/input/content").unwrap().as_str().unwrap().len() < 1_000);
    }

    #[test]
    fn overflow_errors_are_recognised() {
        assert!(is_context_overflow("The model answered with an error (400): the request exceeds the available context size, try increasing it"));
        assert!(is_context_overflow("anthropic rejected the request (400): prompt is too long: 210000 tokens > 200000 maximum"));
        assert!(!is_context_overflow("openai rejected the request (401): bad key"));
        assert!(!is_context_overflow("The model answered with an error (400): invalid tool schema"));
    }

    #[test]
    fn tool_results_are_capped_in_proportion_to_the_window() {
        assert!(tool_result_cap_chars("slm") < tool_result_cap_chars("anthropic"));
        assert!(tool_result_cap_chars("slm") <= 24_000);
        assert!(request_limit("slm", 4_096) <= 24_000 - 4_096);
    }
}
