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

    let mut handoff = String::from(
        "## Compacted Session Working State (Auto-Handoff)\nEarlier conversation was condensed to preserve context quality:\n",
    );
    for (idx, m) in older.iter().enumerate() {
        let snippet: String = m
            .content
            .replace('\n', " ")
            .chars()
            .take(220)
            .collect();
        handoff.push_str(&format!("- [Turn {} · {}] {}\n", idx + 1, m.role, snippet));
    }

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
