pub mod checkpoints;
pub mod compaction;
pub mod memory;
pub mod models;
pub mod paths;
mod responses;
pub mod skills;

use crate::analyzer::{classify_file_context, lint_lua_content};
use crate::harness::checkpoints::{CheckpointStore, CheckpointSummary};
use crate::harness::compaction::{
    build_compact_repo_map, compact_chat_history, mask_old_tool_outputs, ContextBudgetInfo,
};
use crate::harness::memory::{EpisodicTurn, MemoryEngine};
use crate::harness::paths::{resolve_in_workspace, Access};
use crate::harness::skills::{build_skills_prompt_index, load_skill_by_name};
use crate::hmr::{
    simulator::{check_lua_syntax, run_headless_lua},
    HmrManager,
};
use crate::redlookup::RedLookupEngine;
use crate::workspace::{
    is_non_utf8_file, read_dir_tree, read_text_file, search_in_workspace, write_text_file,
};
use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use walkdir::WalkDir;

// Byte-identical static system prefix for maximum KV/prompt cache hit rates across Qwen3.5 SLM, Anthropic, OpenAI & OpenRouter
const SCOUT_SYSTEM_PROMPT: &str = r#"You are Scout, the RedM & Cfx.re expert coding agent inside Scout IDE (by BCC Scripts, part of the RedLookup family).
You are an expert on Cfx.re / RedM (`rdr3`) / FiveM (`gta5`), Lua 5.4 + LuaGLM, OneSync, State Bags, DataView 8-byte aligned structs, native UI Prompts (`UiPromptRegisterBegin`), Databinding UIAPPS, Metapeds, Feather Framework (`feather-core`, `feather-menu`, strict `{ ok, value }` contracts), BCC Scripts (`bcc-utils`), VORP Core (`exports.vorp_core:GetCore()`, `vorp_inventory`), RSG-Core, RedEM:RP 2023 Reboot, `jo_libs`, `kibook` (`uiprompt`, `uifeed`, `spooner`), and `oxmysql`.

Strict Engineering Rules:
1. NEVER guess or invent 64-bit RDR3 native hashes (`0x...`) or asset/control hashes. ALWAYS call `redlookup_search` or `redlookup_verify_hash` before writing any hash.
2. Progressive Disclosure: When a task touches a RedM framework or subsystem listed in Available Procedural Skills, call `load_skill` first to load its exact conventions.
3. Persistent Memory: When you learn an important server convention, user preference, schema detail, or resolved pitfall, call `memory_save` so future sessions remember it.
4. Prefer surgical `edit_file` patches over full-file `write_file` rewrites. Every Lua edit is automatically syntax-checked and RedM-linted in the tool output — fix any reported diagnostics immediately!
5. Always enforce `rdr3_warning` + `lua54 'yes'`, server-authoritative `RegisterNetEvent` validation, parameterized `oxmysql` `?` queries, 0.00ms adaptive `Wait(sleep)` loops, invisible-ped outfit variation (`0x283978A15512B2FE`), and full `onResourceStop` cleanup for zero-relog HMR.
6. For large multi-resource server audits, delegate read-only reconnaissance via `spawn_subagent` to keep the main context clean.
7. Keep answers concise, clear, and actionable."#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMessage {
    pub role: String, // "user" | "assistant" | "system"
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentToolTrace {
    pub tool: String,
    pub args: String,
    pub summary: String,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStreamEvent {
    pub kind: String, // "status" | "tool_start" | "tool_done" | "checkpoint" | "compacted" | "done"
    pub message: String,
    pub tool: Option<String>,
    pub ok: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachedContext {
    pub kind: String, // "file" | "native" | "diagnostics" | "map"
    pub label: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTurnRequest {
    /// Two modes:
    /// - Built-in local RedM SLM: "slm" (Qwen3.5-4B / Qwen3.5-2B)
    /// - BYOK Cloud providers: "anthropic" | "openai" | "openrouter" | "gemini" | "custom"
    pub provider: String,
    pub base_url: Option<String>,
    pub model: String,
    pub api_key: Option<String>,
    pub workspace_root: Option<String>,
    pub active_file_path: Option<String>,
    pub active_file_content: Option<String>,
    pub selected_text: Option<String>,
    pub redlookup_mcp_url: Option<String>,
    pub session_id: Option<String>,
    /// "build" (default, edits allowed) | "plan" (strict read-only reconnaissance & architecture)
    pub execution_mode: Option<String>,
    /// "fast" (default) | "deep" (enables Qwen3.5 thinking / deep reasoning)
    pub thinking_mode: Option<String>,
    pub enabled_skills: Option<Vec<String>>,
    pub attached_context: Option<Vec<AttachedContext>>,
    pub history: Vec<AgentMessage>,
    pub prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTurnResponse {
    pub reply: String,
    pub traces: Vec<AgentToolTrace>,
    pub edited_files: Vec<String>,
    pub checkpoints: Vec<CheckpointSummary>,
    pub budget: ContextBudgetInfo,
    pub provider_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderHealth {
    pub redlookup_mcp_online: bool,
}

pub struct HarnessServices {
    pub redlookup: Arc<RedLookupEngine>,
    pub hmr: Arc<HmrManager>,
    pub memory: Arc<MemoryEngine>,
    pub checkpoints: Arc<CheckpointStore>,
    /// Set when the user presses Stop. Checked before every model call and every tool.
    pub cancel: Arc<AtomicBool>,
}

/// Run a blocking model call on its own thread so Stop takes effect at once, not after the
/// provider's timeout. A call that is abandoned finishes in the background and is dropped.
/// Returns `None` when the user stopped the turn (or the call died without an answer).
pub(crate) fn run_cancellable<T: Send + 'static>(
    cancel: &AtomicBool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(value) => return Some(value),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return None,
        }
    }
}

/// The reply for a turn that ended before the model finished: stopped by the user
/// (`problem` is `None`) or cut short by a failed model call.
pub(crate) fn stopped_turn(
    problem: Option<String>,
    traces: Vec<AgentToolTrace>,
    edited_files: Vec<String>,
    checkpoints: Vec<CheckpointSummary>,
    budget: ContextBudgetInfo,
    provider_used: String,
) -> AgentTurnResponse {
    let mut reply = match problem {
        None => "Stopped.".to_string(),
        Some(why) => format!("Scout had to stop before it finished.\n\n{}", why),
    };
    match edited_files.len() {
        0 => {}
        1 => reply.push_str("\n\nIt had already changed 1 file. The change is listed above, and you can undo it there."),
        n => reply.push_str(&format!(
            "\n\nIt had already changed {} files. Each change is listed above, and you can undo any of them there.",
            n
        )),
    }
    AgentTurnResponse {
        reply,
        traces,
        edited_files,
        checkpoints,
        budget,
        provider_used,
    }
}

/// Just the file name, for messages people read.
fn file_label(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn tool_err(message: impl Into<String>) -> (String, bool, String) {
    let message = message.into();
    (json!({ "error": message }).to_string(), false, message)
}

pub fn check_providers_health(mcp_url: Option<&str>) -> ProviderHealth {
    let mcp_target = mcp_url.unwrap_or("http://localhost:3001/mcp");
    let redlookup_mcp_online = ureq::get(mcp_target)
        .timeout(Duration::from_millis(700))
        .call()
        .is_ok();

    ProviderHealth {
        redlookup_mcp_online,
    }
}

/// Call a live RedLookup MCP JSON-RPC 2.0 endpoint (`tools/list` or `tools/call`).
pub fn call_redlookup_mcp(mcp_url: &str, method: &str, params: Value) -> Result<Value> {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    });
    let resp = ureq::post(mcp_url)
        .timeout(Duration::from_secs(6))
        .set("Content-Type", "application/json")
        .set("Accept", "application/json")
        .send_json(body)
        .with_context(|| format!("RedLookup MCP call to {} failed", mcp_url))?;
    let val: Value = resp.into_json()?;
    Ok(val)
}

fn build_system_prompt(req: &AgentTurnRequest, services: &HarnessServices, is_subagent: bool) -> String {
    let mut sys = String::from(SCOUT_SYSTEM_PROMPT);
    sys.push_str("\n\n");

    let mode = req.execution_mode.as_deref().unwrap_or("build");
    if is_subagent || mode == "plan" {
        sys.push_str("## Execution Mode: READ-ONLY PLAN / RESEARCH\nYou MUST NOT edit or write files. Inspect code, verify hashes, search memory/skills, and return a concrete, actionable plan or audit.\n\n");
    }

    // Progressive-disclosure Skills index (~30 tokens/skill)
    let skill_idx = build_skills_prompt_index(
        req.workspace_root.as_deref(),
        req.enabled_skills.as_deref(),
    );
    sys.push_str(&skill_idx);
    sys.push('\n');

    // Progressive-disclosure Memory index (SCOUT.md + top semantic memory headers)
    let mem_idx = services
        .memory
        .build_prompt_memory_index(req.workspace_root.as_deref());
    if !mem_idx.is_empty() {
        sys.push_str(&mem_idx);
    }

    // Compact Repo Map
    let repo_map = build_compact_repo_map(req.workspace_root.as_deref());
    if !repo_map.is_empty() {
        sys.push_str(&repo_map);
    }

    sys
}

fn build_user_context(req: &AgentTurnRequest) -> String {
    let mut user_ctx = String::new();
    if let Some(ref ws) = req.workspace_root {
        user_ctx.push_str(&format!("Workspace: {}\n", ws));
    }
    if let Some(ref fp) = req.active_file_path {
        user_ctx.push_str(&format!("Active File: {}\n", fp));
    }
    if let Some(ref sel) = req.selected_text.as_ref().filter(|s| !s.trim().is_empty()) {
        user_ctx.push_str(&format!("Selected Code:\n```lua\n{}\n```\n", sel));
    } else if let Some(ref content) = req.active_file_content {
        let preview: String = content.chars().take(6000).collect();
        user_ctx.push_str(&format!("Active File Contents:\n```lua\n{}\n```\n", preview));
    }
    if let Some(ref attachments) = req.attached_context {
        for att in attachments {
            let trimmed: String = att.content.chars().take(4500).collect();
            user_ctx.push_str(&format!(
                "\n--- Attached @{} ({}) ---\n{}\n",
                att.kind, att.label, trimmed
            ));
        }
    }
    user_ctx.push_str(&format!("\nUser Request:\n{}", req.prompt));
    user_ctx
}

/// Execute one complete Scout Agent turn with:
/// - 4-pillar Memory (SCOUT.md + SQLite FTS5 Semantic + Episodic JSONL)
/// - Progressive-disclosure SKILL.md loading
/// - Auto-compaction + observation masking + Anthropic/KV Prompt Caching
/// - Surgical `edit_file` + Pre-edit Checkpoints + Automatic Lua 5.4 / RedM post-edit verification hook
/// - Isolated Read-Only `spawn_subagent` delegation
/// - Real-time streaming status/tool events to UI
pub fn run_agent_turn(
    req: AgentTurnRequest,
    services: &HarnessServices,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
) -> Result<AgentTurnResponse> {
    services.cancel.store(false, Ordering::Relaxed);
    run_agent_loop(req, services, on_event, false)
}

fn run_agent_loop(
    req: AgentTurnRequest,
    services: &HarnessServices,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    is_subagent: bool,
) -> Result<AgentTurnResponse> {
    let (compacted_history, budget) = compact_chat_history(&req.history, &req.provider, false);
    if budget.compacted && !is_subagent {
        on_event(AgentStreamEvent {
            kind: "compacted".into(),
            message: "Summarized the earlier part of this chat to free up room".to_string(),
            tool: None,
            ok: Some(true),
        });
    }

    let system_prompt = build_system_prompt(&req, services, is_subagent);
    let max_steps = if is_subagent { 5 } else { 12 };

    let res = if req.provider == "anthropic" {
        run_anthropic_loop(
            &req,
            &system_prompt,
            &compacted_history,
            budget.clone(),
            services,
            on_event,
            is_subagent,
            max_steps,
        )?
    } else if req.provider == "openai" {
        // OpenAI's current models only call tools through the Responses API.
        responses::run_openai_responses_loop(
            &req,
            &system_prompt,
            &compacted_history,
            budget.clone(),
            services,
            on_event,
            is_subagent,
            max_steps,
        )?
    } else {
        run_openai_compat_loop(
            &req,
            &system_prompt,
            &compacted_history,
            budget.clone(),
            services,
            on_event,
            is_subagent,
            max_steps,
        )?
    };

    // Persist Episodic Memory turn for primary sessions
    if !is_subagent {
        let session_id = req.session_id.as_deref().unwrap_or("default");
        let turn = EpisodicTurn {
            timestamp: Utc::now().to_rfc3339(),
            prompt: req.prompt.clone(),
            reply: res.reply.clone(),
            provider: res.provider_used.clone(),
            edited_files: res.edited_files.clone(),
            tools_used: res.traces.iter().map(|t| t.tool.clone()).collect(),
        };
        let _ = MemoryEngine::append_episodic_turn(req.workspace_root.as_deref(), session_id, &turn);
        on_event(AgentStreamEvent {
            kind: "done".into(),
            message: "Done".into(),
            tool: None,
            ok: Some(true),
        });
    }

    Ok(res)
}

/// Native Anthropic Messages API loop with explicit Prompt Caching (`cache_control: ephemeral`) & full tool_use loop.
#[allow(clippy::too_many_arguments)]
fn run_anthropic_loop(
    req: &AgentTurnRequest,
    system_prompt: &str,
    history: &[AgentMessage],
    budget: ContextBudgetInfo,
    services: &HarnessServices,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    is_subagent: bool,
    max_steps: usize,
) -> Result<AgentTurnResponse> {
    let api_key = req
        .api_key
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            anyhow!("Anthropic API key is required. Paste your key in BYOK Cloud settings.")
        })?
        .to_string();

    let base_url = req
        .base_url
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "https://api.anthropic.com/v1".into());
    let endpoint = format!("{}/messages", base_url.trim_end_matches('/'));

    let read_only = is_subagent || req.execution_mode.as_deref() == Some("plan");
    let tools_schema = build_anthropic_tool_definitions(read_only, !is_subagent);

    let mut messages: Vec<Value> = Vec::new();
    for msg in history {
        if msg.role == "user" || msg.role == "assistant" {
            messages.push(json!({ "role": msg.role, "content": msg.content }));
        }
    }
    messages.push(json!({ "role": "user", "content": build_user_context(req) }));

    let mut traces = Vec::new();
    let mut edited_files = Vec::new();
    let mut checkpoints = Vec::new();
    let mut last_call_sig = String::new();
    let mut repeat_count = 0usize;
    // Only against Anthropic's own endpoint: a proxy may not know the parameter.
    let mut use_fallbacks = anthropic_supports_refusal_fallback(&req.model)
        && endpoint.starts_with("https://api.anthropic.com/");
    let mut served_model = req.model.clone();

    // Ends the turn when a model call fails or the user presses Stop. Whatever Scout already
    // did (steps run, files changed, undo copies) is always handed back, so open files reload
    // and every change can still be undone.
    macro_rules! end_early {
        ($msg:expr) => {{
            let msg: String = $msg;
            if services.cancel.load(Ordering::Relaxed) {
                return Ok(stopped_turn(None, traces, edited_files, checkpoints, budget, format!("Anthropic ({})", served_model)));
            }
            if traces.is_empty() {
                return Err(anyhow!(msg));
            }
            return Ok(stopped_turn(Some(msg), traces, edited_files, checkpoints, budget, format!("Anthropic ({})", served_model)))
        }};
    }

    let post = |payload: &Value, fallbacks: bool| -> std::result::Result<Value, ProviderHttpError> {
        let (endpoint, key, body) = (endpoint.clone(), api_key.clone(), payload.clone());
        run_cancellable(&services.cancel, move || post_anthropic(&endpoint, &key, &body, fallbacks))
            .unwrap_or_else(|| {
                Err(ProviderHttpError {
                    status: 0,
                    message: "The model stopped answering part-way through.".into(),
                })
            })
    };

    for step in 0..max_steps {
        if services.cancel.load(Ordering::Relaxed) {
            end_early!(String::new());
        }
        on_event(AgentStreamEvent {
            kind: "status".into(),
            message: if step == 0 { "Thinking…".to_string() } else { format!("Thinking… (step {})", step + 1) },
            tool: None,
            ok: None,
        });

        // No `temperature`: current Claude models choose their own sampling and reject a
        // custom value. Thinking is on by default and counts toward `max_tokens`, so the
        // ceiling leaves room for it.
        let mut payload = json!({
            "model": req.model,
            "max_tokens": 16000,
            "system": [
                {
                    "type": "text",
                    "text": system_prompt,
                    "cache_control": { "type": "ephemeral" }
                }
            ],
            "tools": tools_schema,
            "messages": messages,
        });
        if use_fallbacks {
            payload["fallbacks"] = json!("default");
        }

        let val = match post(&payload, use_fallbacks) {
            Ok(v) => v,
            // If the fallback option itself is what was rejected, carry on without it.
            Err(e) if use_fallbacks && e.status == 400 => {
                use_fallbacks = false;
                if let Some(obj) = payload.as_object_mut() {
                    obj.remove("fallbacks");
                }
                match post(&payload, false) {
                    Ok(v) => v,
                    Err(e) => end_early!(e.message),
                }
            }
            Err(e) => end_early!(e.message),
        };

        if let Some(m) = val.get("model").and_then(|v| v.as_str()) {
            served_model = m.to_string();
        }

        if val.get("stop_reason").and_then(|v| v.as_str()) == Some("refusal") {
            let why = val
                .pointer("/stop_details/explanation")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            return Ok(AgentTurnResponse {
                reply: format!(
                    "{} declined this request, so nothing was changed.{}\n\nTry rewording it, or pick a different model in Settings.",
                    served_model,
                    if why.is_empty() { String::new() } else { format!(" Reason given: {}", why) }
                ),
                traces,
                edited_files,
                checkpoints,
                budget,
                provider_used: format!("Anthropic ({})", served_model),
            });
        }

        let content_blocks = blocks_after_fallback(
            val.get("content")
                .and_then(|v| v.as_array())
                .map(|a| a.as_slice())
                .unwrap_or(&[]),
        );

        let mut text_parts = Vec::new();
        let mut tool_uses = Vec::new();
        for blk in &content_blocks {
            match blk.get("type").and_then(|v| v.as_str()) {
                Some("text") => {
                    if let Some(t) = blk.get("text").and_then(|v| v.as_str()) {
                        text_parts.push(t.to_string());
                    }
                }
                Some("tool_use") => tool_uses.push(blk.clone()),
                _ => {}
            }
        }

        if tool_uses.is_empty() {
            let mut reply = text_parts.join("\n");
            if val.get("stop_reason").and_then(|v| v.as_str()) == Some("max_tokens") {
                reply.push_str("\n\n(This reply hit the length limit. Ask Scout to continue.)");
            }
            return Ok(AgentTurnResponse {
                reply,
                traces,
                edited_files,
                checkpoints,
                budget,
                provider_used: format!("Anthropic ({})", served_model),
            });
        }

        messages.push(json!({ "role": "assistant", "content": content_blocks }));

        let mut tool_results = Vec::new();
        for tu in tool_uses {
            let tu_id = tu.get("id").and_then(|v| v.as_str()).unwrap_or("toolu_1");
            let fn_name = tu.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let fn_input = tu.get("input").cloned().unwrap_or_else(|| json!({}));
            let fn_args_raw = serde_json::to_string(&fn_input).unwrap_or_else(|_| "{}".into());

            on_event(AgentStreamEvent {
                kind: "tool_start".into(),
                message: format!("Running {}", fn_name),
                tool: Some(fn_name.to_string()),
                ok: None,
            });

            let sig = format!("{}:{}", fn_name, fn_args_raw);
            if sig == last_call_sig {
                repeat_count += 1;
            } else {
                last_call_sig = sig;
                repeat_count = 0;
            }

            let (tool_out, ok, summary) = if repeat_count >= 3 {
                (
                    json!({ "error": "Loop guard triggered: repeated identical tool call." }).to_string(),
                    false,
                    "Stopped repeated tool loop".into(),
                )
            } else {
                execute_agent_tool(
                    fn_name,
                    &fn_args_raw,
                    req,
                    services,
                    on_event,
                    read_only,
                    is_subagent,
                    &mut edited_files,
                    &mut checkpoints,
                )
            };

            on_event(AgentStreamEvent {
                kind: "tool_done".into(),
                message: summary.clone(),
                tool: Some(fn_name.to_string()),
                ok: Some(ok),
            });

            traces.push(AgentToolTrace {
                tool: fn_name.to_string(),
                args: fn_args_raw.chars().take(140).collect(),
                summary,
                ok,
            });

            tool_results.push(json!({
                "type": "tool_result",
                "tool_use_id": tu_id,
                "content": tool_out,
                "is_error": !ok,
            }));
        }

        messages.push(json!({ "role": "user", "content": tool_results }));
    }

    Ok(AgentTurnResponse {
        reply: format!(
            "Scout reached the {}-step tool limit for this turn. Review the tool trace above or ask Scout to continue.",
            max_steps
        ),
        traces,
        edited_files,
        checkpoints,
        budget,
        provider_used: format!("Anthropic ({})", served_model),
    })
}

/// Models whose safety classifiers can decline a whole request. For these, Anthropic can
/// re-run a declined request on another model inside the same call if we opt in, so a
/// false positive does not dead-end the user. The rescue is billed at that model's rate.
fn anthropic_supports_refusal_fallback(model: &str) -> bool {
    matches!(
        model,
        "claude-fable-5-2" | "claude-fable-5-1" | "claude-opus-5-5" | "claude-opus-5" | "claude-sonnet-5-5"
    )
}

struct ProviderHttpError {
    status: u16,
    message: String,
}

/// Turn a failed HTTP call into a sentence that includes the provider's own explanation
/// (for example "model not found"), instead of a bare status code.
fn provider_http_error(provider: &str, endpoint: &str, err: ureq::Error) -> ProviderHttpError {
    match err {
        ureq::Error::Status(code, resp) => {
            let body: Value = resp.into_json().unwrap_or(Value::Null);
            let detail = body
                .pointer("/error/message")
                .and_then(|v| v.as_str())
                .unwrap_or("no details given");
            ProviderHttpError {
                status: code,
                message: format!("{} rejected the request ({}): {}", provider, code, detail),
            }
        }
        other => ProviderHttpError {
            status: 0,
            message: format!("Could not reach {} at {}: {}", provider, endpoint, other),
        },
    }
}

fn post_anthropic(
    endpoint: &str,
    api_key: &str,
    payload: &Value,
    with_fallbacks: bool,
) -> std::result::Result<Value, ProviderHttpError> {
    let mut http = ureq::post(endpoint)
        // Thinking models can take minutes on a hard step.
        .timeout(Duration::from_secs(300))
        .set("Content-Type", "application/json")
        .set("x-api-key", api_key)
        .set("anthropic-version", "2023-06-01");
    if with_fallbacks {
        http = http.set("anthropic-beta", "server-side-fallback-2026-07-01");
    }
    match http.send_json(payload) {
        Ok(resp) => resp.into_json::<Value>().map_err(|e| ProviderHttpError {
            status: 0,
            message: format!("Could not read Anthropic's reply: {}", e),
        }),
        Err(e) => Err(provider_http_error("Anthropic", endpoint, e)),
    }
}

/// When a fallback model took over mid-reply, the response carries a `fallback` block.
/// Thinking and tool calls written before it belong to the model that declined and must
/// not be run or sent back; text and everything from the boundary on is kept.
fn blocks_after_fallback(blocks: &[Value]) -> Vec<Value> {
    let kind = |b: &Value| b.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let Some(boundary) = blocks.iter().rposition(|b| kind(b) == "fallback") else {
        return blocks.to_vec();
    };
    blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| *i >= boundary || kind(b) == "text")
        .map(|(_, b)| b.clone())
        .collect()
}

/// Chat Completions loop for the built-in model (`slm`), OpenRouter, Gemini and custom
/// endpoints. OpenAI itself runs in `responses.rs`.
#[allow(clippy::too_many_arguments)]
fn run_openai_compat_loop(
    req: &AgentTurnRequest,
    system_prompt: &str,
    history: &[AgentMessage],
    budget: ContextBudgetInfo,
    services: &HarnessServices,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    is_subagent: bool,
    max_steps: usize,
) -> Result<AgentTurnResponse> {
    let base_url = match req.provider.as_str() {
        "slm" => req
            .base_url
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "http://127.0.0.1:47322/v1".into()),
        "openrouter" => "https://openrouter.ai/api/v1".into(),
        "gemini" => "https://generativelanguage.googleapis.com/v1beta/openai".into(),
        _ => req
            .base_url
            .clone()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                anyhow!("Custom BYOK provider requires a Base URL (e.g. https://api.example.com/v1).")
            })?,
    };

    if req.provider != "slm"
        && req.provider != "custom"
        && req
            .api_key
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
    {
        return Err(anyhow!(
            "API key required for {}. Paste your BYOK key in the Agent settings.",
            req.provider
        ));
    }

    let read_only = is_subagent || req.execution_mode.as_deref() == Some("plan");
    let tools_schema = build_openai_tool_definitions(read_only, !is_subagent);

    let mut messages: Vec<Value> = vec![json!({
        "role": "system",
        "content": system_prompt,
    })];
    for msg in history {
        messages.push(json!({ "role": msg.role, "content": msg.content }));
    }
    messages.push(json!({ "role": "user", "content": build_user_context(req) }));

    let mut traces = Vec::new();
    let mut edited_files = Vec::new();
    let mut checkpoints = Vec::new();
    let mut last_call_sig = String::new();
    let mut repeat_count = 0usize;

    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let provider_label = if req.provider == "slm" {
        if req.model.to_ascii_lowercase().contains("lite") {
            "Scout 1.0 Lite".into()
        } else {
            "Scout 1.0".into()
        }
    } else {
        format!("{} ({})", req.provider, req.model)
    };
    let deep_think = req.thinking_mode.as_deref() == Some("deep");

    // Ends the turn when a model call fails or the user presses Stop. Whatever Scout already
    // did (steps run, files changed, undo copies) is always handed back, so open files reload
    // and every change can still be undone.
    macro_rules! end_early {
        ($msg:expr) => {{
            let msg: String = $msg;
            if services.cancel.load(Ordering::Relaxed) {
                return Ok(stopped_turn(None, traces, edited_files, checkpoints, budget, provider_label));
            }
            if traces.is_empty() {
                return Err(anyhow!(msg));
            }
            return Ok(stopped_turn(Some(msg), traces, edited_files, checkpoints, budget, provider_label))
        }};
    }

    for step in 0..max_steps {
        if services.cancel.load(Ordering::Relaxed) {
            end_early!(String::new());
        }
        // Mask older bulky tool outputs to preserve KV cache & prevent context rot
        mask_old_tool_outputs(&mut messages, 4);

        on_event(AgentStreamEvent {
            kind: "status".into(),
            message: {
                let _ = deep_think;
                if step == 0 { "Thinking…".to_string() } else { format!("Thinking… (step {})", step + 1) }
            },
            tool: None,
            ok: None,
        });

        let mut payload = json!({
            "model": req.model,
            "messages": messages,
            "tools": tools_schema,
            "tool_choice": "auto",
        });
        // Hosted providers' current models pick their own sampling, and several reject a
        // custom temperature. Local and self-hosted models still benefit from a low one.
        if req.provider == "slm" || req.provider == "custom" {
            payload["temperature"] = json!(if deep_think { 0.4 } else { 0.2 });
        }
        // Native Qwen3.5 / llama.cpp thinking toggle
        if req.provider == "slm" {
            payload["chat_template_kwargs"] = json!({ "enable_thinking": deep_think });
        }

        let answer = {
            let (endpoint, provider, key) = (endpoint.clone(), req.provider.clone(), req.api_key.clone());
            run_cancellable(&services.cancel, move || {
                post_openai_compat(&endpoint, &provider, key.as_deref(), payload)
            })
            .unwrap_or_else(|| Err("The model stopped answering part-way through.".into()))
        };
        let val = match answer {
            Ok(v) => v,
            Err(message) => end_early!(message),
        };

        let choice_msg = match val.pointer("/choices/0/message").cloned() {
            Some(m) => m,
            None => end_early!(format!("{} sent back an empty reply.", req.provider)),
        };

        let tool_calls = choice_msg
            .get("tool_calls")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        if tool_calls.is_empty() {
            let reply = choice_msg
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            return Ok(AgentTurnResponse {
                reply,
                traces,
                edited_files,
                checkpoints,
                budget,
                provider_used: provider_label,
            });
        }

        messages.push(choice_msg);

        for tc in tool_calls {
            let tc_id = tc.get("id").and_then(|v| v.as_str()).unwrap_or("call_1");
            let fn_name = tc
                .pointer("/function/name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let fn_args_raw = tc
                .pointer("/function/arguments")
                .and_then(|v| v.as_str())
                .unwrap_or("{}");

            on_event(AgentStreamEvent {
                kind: "tool_start".into(),
                message: format!("Running {}", fn_name),
                tool: Some(fn_name.to_string()),
                ok: None,
            });

            let sig = format!("{}:{}", fn_name, fn_args_raw);
            if sig == last_call_sig {
                repeat_count += 1;
            } else {
                last_call_sig = sig;
                repeat_count = 0;
            }

            let (tool_out, ok, summary) = if repeat_count >= 3 {
                (
                    json!({ "error": "Loop guard triggered: repeated identical tool call." }).to_string(),
                    false,
                    "Stopped repeated tool loop".into(),
                )
            } else {
                execute_agent_tool(
                    fn_name,
                    fn_args_raw,
                    req,
                    services,
                    on_event,
                    read_only,
                    is_subagent,
                    &mut edited_files,
                    &mut checkpoints,
                )
            };

            on_event(AgentStreamEvent {
                kind: "tool_done".into(),
                message: summary.clone(),
                tool: Some(fn_name.to_string()),
                ok: Some(ok),
            });

            traces.push(AgentToolTrace {
                tool: fn_name.to_string(),
                args: fn_args_raw.chars().take(140).collect(),
                summary,
                ok,
            });

            messages.push(json!({
                "role": "tool",
                "tool_call_id": tc_id,
                "content": tool_out,
            }));
        }
    }

    Ok(AgentTurnResponse {
        reply: format!(
            "Scout reached the {}-step tool limit for this turn. Review the tool trace above or ask Scout to continue.",
            max_steps
        ),
        traces,
        edited_files,
        checkpoints,
        budget,
        provider_used: provider_label,
    })
}

/// One chat-completions call to an OpenAI-compatible server (the built-in model, OpenRouter,
/// Gemini, or a custom endpoint). Errors come back as a sentence a person can read.
fn post_openai_compat(
    endpoint: &str,
    provider: &str,
    api_key: Option<&str>,
    payload: Value,
) -> std::result::Result<Value, String> {
    let mut http_req = ureq::post(endpoint)
        .timeout(Duration::from_secs(90))
        .set("Content-Type", "application/json");
    if provider == "openrouter" {
        http_req = http_req
            .set("HTTP-Referer", "https://redlookup.com")
            .set("X-Title", "Scout IDE");
    }
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        http_req = http_req.set("Authorization", &format!("Bearer {}", key));
    }
    let resp = http_req
        .send_json(payload)
        .map_err(|e| provider_http_error(provider, endpoint, e).message)?;
    resp.into_json::<Value>()
        .map_err(|e| format!("{} sent a reply Scout could not read: {}", provider, e))
}

/// Deterministic post-edit verification hook: auto-runs real Lua 5.4 syntax check,
/// 29,967-entry RedLookup hash audit, RedM linter, AND headless Cfx/RedM Lua 5.4 Simulator
/// right after every `.lua` file edit so the agent self-heals immediately with zero wasted turns!
fn post_edit_verify_lua(
    path: &str,
    content: &str,
    redlookup: &Arc<RedLookupEngine>,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
) -> Value {
    if !path.to_ascii_lowercase().ends_with(".lua") {
        return json!({ "checked": false });
    }
    let ctx = classify_file_context(path);
    let syntax_err = check_lua_syntax(path, content);
    let syntax_ok = syntax_err.is_none();
    let diags = lint_lua_content(path, content, &ctx, Some(redlookup));
    let err_count = diags.iter().filter(|d| d.severity == "error").count();
    let warn_count = diags.iter().filter(|d| d.severity == "warning").count();
    let unverified_hashes = diags.iter().filter(|d| d.code == "REDM003").count();

    let sim = if syntax_ok {
        let fname = std::path::Path::new(path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "script.lua".into());
        Some(run_headless_lua("auto_verify", &fname, content, Some(redlookup)))
    } else {
        None
    };
    let sim_ok = sim.as_ref().map(|s| s.ok).unwrap_or(false);
    let resmon_ms = sim.as_ref().map(|s| s.resmon.estimated_ms).unwrap_or(0.0);
    let fname_short = std::path::Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());

    let passed = syntax_ok && err_count == 0 && unverified_hashes == 0 && sim_ok;
    let summary = if passed {
        format!(
            "Auto-verified {} · Lua 5.4 OK · 0 bad hashes · Sim OK ({:.2}ms resmon)",
            fname_short, resmon_ms
        )
    } else {
        format!(
            "Auto-verify {} · syntax={} · {} errors · {} bad hashes · sim={}",
            fname_short,
            if syntax_ok { "OK" } else { "ERR" },
            err_count,
            unverified_hashes,
            if sim_ok { "OK" } else { "FAIL" }
        )
    };

    on_event(AgentStreamEvent {
        kind: "verify".into(),
        message: summary,
        tool: Some("auto_verify".into()),
        ok: Some(passed),
    });

    json!({
        "checked": true,
        "syntax_ok": syntax_ok,
        "syntax_error": syntax_err,
        "sim_ok": sim_ok,
        "resmon_est_ms": resmon_ms,
        "unverified_hashes": unverified_hashes,
        "errors": err_count,
        "warnings": warn_count,
        "diagnostics": diags,
    })
}

#[allow(clippy::too_many_arguments)]
fn execute_agent_tool(
    name: &str,
    raw_args: &str,
    req: &AgentTurnRequest,
    services: &HarnessServices,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    read_only: bool,
    is_subagent: bool,
    edited_files: &mut Vec<String>,
    checkpoints: &mut Vec<CheckpointSummary>,
) -> (String, bool, String) {
    if services.cancel.load(Ordering::Relaxed) {
        return tool_err("Stopped by the user before this step ran.");
    }
    let args: Value = serde_json::from_str(raw_args).unwrap_or_else(|_| json!({}));
    let root = req.workspace_root.as_deref();

    match name {
        // ---------- Skills (Progressive Disclosure) ----------
        "load_skill" => {
            let skill_name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            match load_skill_by_name(req.workspace_root.as_deref(), skill_name) {
                Some(skill) => (
                    skill.body,
                    true,
                    format!("Loaded skill `{}` ({})", skill.name, skill.source),
                ),
                None => (
                    json!({ "error": format!("Skill '{}' not found", skill_name) }).to_string(),
                    false,
                    format!("Skill '{}' not found", skill_name),
                ),
            }
        }

        // ---------- 4-Pillar Memory Tools ----------
        "memory_save" => {
            let category = args.get("category").and_then(|v| v.as_str()).unwrap_or("fact");
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let tags = args.get("tags").and_then(|v| v.as_str()).unwrap_or("");
            if title.trim().is_empty() || content.trim().is_empty() {
                return (
                    json!({ "error": "title and content are required" }).to_string(),
                    false,
                    "Missing memory fields".into(),
                );
            }
            match services.memory.save_memory(
                req.workspace_root.as_deref(),
                category,
                title,
                content,
                tags,
            ) {
                Ok(entry) => (
                    serde_json::to_string(&entry).unwrap_or_default(),
                    true,
                    format!("Saved memory [#{}] {}", entry.id, entry.title),
                ),
                Err(e) => (json!({ "error": e.to_string() }).to_string(), false, e.to_string()),
            }
        }
        "memory_search" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            match services
                .memory
                .search_memories(req.workspace_root.as_deref(), q, 10)
            {
                Ok(items) => {
                    let count = items.len();
                    let past = MemoryEngine::search_episodic_sessions(
                        req.workspace_root.as_deref(),
                        q,
                        3,
                    );
                    let out = json!({
                        "semantic": items,
                        "episodic_sessions": past,
                    })
                    .to_string();
                    (
                        out,
                        true,
                        format!("Recalled {} semantic & {} episodic memories", count, past.len()),
                    )
                }
                Err(e) => (json!({ "error": e.to_string() }).to_string(), false, e.to_string()),
            }
        }
        "memory_forget" => {
            let id = args.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            match services.memory.delete_memory(id, req.workspace_root.as_deref()) {
                Ok(deleted) => (
                    json!({ "deleted": deleted, "id": id }).to_string(),
                    deleted,
                    format!("Forgot memory #{}", id),
                ),
                Err(e) => (json!({ "error": e.to_string() }).to_string(), false, e.to_string()),
            }
        }

        // ---------- RedLookup Grounding ----------
        "redlookup_search" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let kind = args.get("kind").and_then(|v| v.as_str());
            match services.redlookup.search(q, kind, None, 12) {
                Ok(items) => {
                    let count = items.len();
                    let out = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
                    (out, true, format!("Found {} RedLookup entries for '{}'", count, q))
                }
                Err(e) => (json!({ "error": e.to_string() }).to_string(), false, e.to_string()),
            }
        }
        "redlookup_verify_hash" => {
            let tok = args.get("hash").and_then(|v| v.as_str()).unwrap_or("");
            match services.redlookup.lookup_exact(tok) {
                Ok(Some(entry)) => (
                    serde_json::to_string(&entry).unwrap_or_default(),
                    true,
                    format!("Verified {} -> {}", tok, entry.name),
                ),
                Ok(None) => (
                    json!({ "verified": false, "message": "Hash not found in RedLookup RDR3/CFX DB" })
                        .to_string(),
                    false,
                    format!("Unverified hash {}", tok),
                ),
                Err(e) => (json!({ "error": e.to_string() }).to_string(), false, e.to_string()),
            }
        }
        "redlookup_mcp_call" => {
            let mcp_url = req
                .redlookup_mcp_url
                .as_deref()
                .unwrap_or("http://localhost:3001/mcp");
            let tool = args.get("tool").and_then(|v| v.as_str()).unwrap_or("");
            let tool_args = args.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call_redlookup_mcp(
                mcp_url,
                "tools/call",
                json!({ "name": tool, "arguments": tool_args }),
            ) {
                Ok(v) => (v.to_string(), true, format!("Called RedLookup MCP '{}'", tool)),
                Err(e) => (json!({ "error": e.to_string() }).to_string(), false, e.to_string()),
            }
        }

        // ---------- Workspace Read & Discovery ----------
        "read_file" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let start = args.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let end = args.get("end_line").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let pb = match resolve_in_workspace(root, path, Access::Read) {
                Ok(p) => p,
                Err(e) => return tool_err(e),
            };
            match read_text_file(&pb) {
                Ok(txt) => {
                    let sliced = if end > 0 && end >= start {
                        txt.lines()
                            .enumerate()
                            .skip(start.saturating_sub(1))
                            .take(end - start + 1)
                            .map(|(i, l)| format!("{}: {}", i + 1, l))
                            .collect::<Vec<_>>()
                            .join("\n")
                    } else {
                        txt.chars().take(12_000).collect()
                    };
                    (sliced, true, format!("Read {}", path))
                }
                Err(e) => tool_err(format!("{:#}", e)),
            }
        }
        "list_directory" => {
            let path = args
                .get("path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(".");
            let depth = args.get("depth").and_then(|v| v.as_u64()).unwrap_or(2).min(4) as usize;
            let pb = match resolve_in_workspace(root, path, Access::Read) {
                Ok(p) => p,
                Err(e) => return tool_err(e),
            };
            match read_dir_tree(&pb, depth) {
                Ok(nodes) => {
                    let out = serde_json::to_string(&nodes).unwrap_or_else(|_| "[]".into());
                    (out, true, format!("Listed {} entries in {}", nodes.len(), path))
                }
                Err(e) => (json!({ "error": e.to_string() }).to_string(), false, e.to_string()),
            }
        }
        "glob_files" => {
            let pattern = args
                .get("pattern")
                .and_then(|v| v.as_str())
                .unwrap_or(".lua")
                .to_ascii_lowercase();
            let root = match resolve_in_workspace(root, ".", Access::Read) {
                Ok(p) => p,
                Err(e) => return tool_err(e),
            };
            let mut matches = Vec::new();
            for entry in WalkDir::new(root)
                .max_depth(6)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.file_type().is_file() {
                    let s = entry.path().to_string_lossy().to_string();
                    if s.to_ascii_lowercase().contains(&pattern.replace('*', "")) {
                        matches.push(s);
                        if matches.len() >= 80 {
                            break;
                        }
                    }
                }
            }
            let count = matches.len();
            (
                serde_json::to_string(&matches).unwrap_or_else(|_| "[]".into()),
                true,
                format!("Found {} files matching '{}'", count, pattern),
            )
        }
        "search_workspace" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let root = match resolve_in_workspace(root, ".", Access::Read) {
                Ok(p) => p,
                Err(e) => return tool_err(e),
            };
            let hits = search_in_workspace(&root, q, 35, false, false, None);
            let count = hits.len();
            (
                serde_json::to_string(&hits).unwrap_or_else(|_| "[]".into()),
                true,
                format!("Found {} matches for '{}'", count, q),
            )
        }

        // ---------- Surgical Editing + Pre-Edit Checkpoint + Auto-Verification Hook ----------
        "edit_file" => {
            if read_only {
                return (
                    json!({ "error": "Plan Mode is read-only. Switch to Build Mode to apply edits." }).to_string(),
                    false,
                    "Blocked edit in Plan Mode".into(),
                );
            }
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
            let replacement = args.get("replacement").and_then(|v| v.as_str()).unwrap_or("");
            if path.is_empty() || target.is_empty() {
                return (
                    json!({ "error": "path and non-empty target are required for edit_file" }).to_string(),
                    false,
                    "Missing edit_file arguments".into(),
                );
            }
            let pb = match resolve_in_workspace(root, path, Access::Write) {
                Ok(p) => p,
                Err(e) => return tool_err(e),
            };
            let path_string = pb.to_string_lossy().to_string();
            let path = path_string.as_str();
            // The real reason matters here: "not found" would invite the model to recreate
            // (and so overwrite) a file that exists but is not UTF-8 text.
            let existing = match read_text_file(&pb) {
                Ok(text) => text,
                Err(e) => return tool_err(format!("{:#}", e)),
            };
            if !existing.contains(target) {
                return (
                    json!({ "error": "Target text not found in file. Read the exact lines first." }).to_string(),
                    false,
                    format!("Target mismatch in {}", path),
                );
            }
            let cp = match services.checkpoints.capture(&pb, "edit_file") {
                Ok(cp) => cp,
                Err(e) => return tool_err(format!("{:#}", e)),
            };
            let updated = existing.replacen(target, replacement, 1);
            match write_text_file(&pb, &updated) {
                Ok(()) => {
                    edited_files.push(path.to_string());
                    checkpoints.push(cp.clone());
                    on_event(AgentStreamEvent {
                        kind: "checkpoint".into(),
                        message: format!("Kept an undo copy of {}", file_label(path)),
                        tool: Some("edit_file".into()),
                        ok: Some(true),
                    });
                    let verify = post_edit_verify_lua(path, &updated, &services.redlookup, on_event);
                    let errs = verify.get("errors").and_then(|v| v.as_u64()).unwrap_or(0);
                    let warns = verify.get("warnings").and_then(|v| v.as_u64()).unwrap_or(0);
                    let out = json!({
                        "ok": true,
                        "path": path,
                        "checkpoint_id": cp.id,
                        "auto_verify": verify,
                    })
                    .to_string();
                    let summary = if errs > 0 || warns > 0 {
                        format!("Patched {} (auto-verify: {} err, {} warn)", path, errs, warns)
                    } else {
                        format!("Patched {} (auto-verify clean ✓)", path)
                    };
                    (out, errs == 0, summary)
                }
                Err(e) => tool_err(format!("{:#}", e)),
            }
        }
        "write_file" => {
            if read_only {
                return (
                    json!({ "error": "Plan Mode is read-only. Switch to Build Mode to write files." }).to_string(),
                    false,
                    "Blocked write in Plan Mode".into(),
                );
            }
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let pb = match resolve_in_workspace(root, path, Access::Write) {
                Ok(p) => p,
                Err(e) => return tool_err(e),
            };
            let path_string = pb.to_string_lossy().to_string();
            let path = path_string.as_str();
            if pb.is_dir() {
                return tool_err(format!("{} is a folder, not a file.", path));
            }
            if is_non_utf8_file(&pb) {
                return tool_err(format!(
                    "{} already exists and is not saved as UTF-8 text. Scout left it alone so nothing in it is lost. Ask the user to save it again as UTF-8 first.",
                    path
                ));
            }
            let cp = match services.checkpoints.capture(&pb, "write_file") {
                Ok(cp) => cp,
                Err(e) => return tool_err(format!("{:#}", e)),
            };
            match write_text_file(&pb, content) {
                Ok(()) => {
                    edited_files.push(path.to_string());
                    checkpoints.push(cp.clone());
                    on_event(AgentStreamEvent {
                        kind: "checkpoint".into(),
                        message: format!("Kept an undo copy of {}", file_label(path)),
                        tool: Some("write_file".into()),
                        ok: Some(true),
                    });
                    let verify = post_edit_verify_lua(path, content, &services.redlookup, on_event);
                    let errs = verify.get("errors").and_then(|v| v.as_u64()).unwrap_or(0);
                    let out = json!({
                        "ok": true,
                        "path": path,
                        "checkpoint_id": cp.id,
                        "auto_verify": verify,
                    })
                    .to_string();
                    (
                        out,
                        errs == 0,
                        format!(
                            "Wrote {} ({})",
                            path,
                            if errs == 0 { "auto-verify ✓" } else { "needs syntax/lint fix" }
                        ),
                    )
                }
                Err(e) => tool_err(format!("{:#}", e)),
            }
        }

        // ---------- Deterministic Verification & HMR ----------
        "lint_lua_file" => {
            let path = args
                .get("path")
                .and_then(|v| v.as_str())
                .or(req.active_file_path.as_deref())
                .unwrap_or("script.lua");
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    resolve_in_workspace(root, path, Access::Read)
                        .ok()
                        .and_then(|p| read_text_file(&p).ok())
                })
                .or_else(|| req.active_file_content.clone())
                .unwrap_or_default();
            let ctx = classify_file_context(path);
            let diags = lint_lua_content(path, &content, &ctx, Some(&services.redlookup));
            let count = diags.len();
            (
                serde_json::to_string(&diags).unwrap_or_else(|_| "[]".into()),
                count == 0,
                format!("RedM linter reported {} diagnostic(s)", count),
            )
        }
        "simulate_lua" => {
            let path = args
                .get("path")
                .and_then(|v| v.as_str())
                .or(req.active_file_path.as_deref())
                .unwrap_or("script.lua");
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    resolve_in_workspace(root, path, Access::Read)
                        .ok()
                        .and_then(|p| read_text_file(&p).ok())
                })
                .or_else(|| req.active_file_content.clone())
                .unwrap_or_default();
            let sim = run_headless_lua("scout_agent_test", path, &content, Some(&services.redlookup));
            let ok = sim.ok;
            let summary = if ok {
                format!(
                    "Lua 5.4 sim passed ({}ms, {} natives)",
                    sim.duration_ms,
                    sim.natives.len()
                )
            } else {
                format!(
                    "Lua 5.4 sim error: {}",
                    sim.error.as_deref().unwrap_or("failed")
                )
            };
            (serde_json::to_string(&sim).unwrap_or_default(), ok, summary)
        }
        "trigger_hmr_reload" => {
            if read_only {
                return (
                    json!({ "error": "Plan Mode cannot trigger live HMR reloads." }).to_string(),
                    false,
                    "Blocked HMR in Plan Mode".into(),
                );
            }
            let res = args.get("resource").and_then(|v| v.as_str()).unwrap_or("");
            if res.is_empty() {
                return (
                    json!({ "error": "resource required" }).to_string(),
                    false,
                    "Missing resource".into(),
                );
            }
            let job = services.hmr.queue_reload(res.to_string(), Vec::new());
            if job.kind == "rejected" {
                return tool_err(
                    job.error
                        .clone()
                        .unwrap_or_else(|| format!("{} is not a valid resource name.", res)),
                );
            }
            (
                serde_json::to_string(&job).unwrap_or_default(),
                true,
                format!("Asked the server to reload {}", res),
            )
        }

        // ---------- Isolated Read-Only Subagent Delegation ----------
        "spawn_subagent" => {
            if is_subagent {
                return (
                    json!({ "error": "Nested subagents are disabled." }).to_string(),
                    false,
                    "Nested subagent blocked".into(),
                );
            }
            let role = args.get("role").and_then(|v| v.as_str()).unwrap_or("RedM Researcher");
            let task = args.get("task").and_then(|v| v.as_str()).unwrap_or("");
            if task.trim().is_empty() {
                return (
                    json!({ "error": "task is required for spawn_subagent" }).to_string(),
                    false,
                    "Empty subagent task".into(),
                );
            }
            let sub_req = AgentTurnRequest {
                provider: req.provider.clone(),
                base_url: req.base_url.clone(),
                model: req.model.clone(),
                api_key: req.api_key.clone(),
                workspace_root: req.workspace_root.clone(),
                active_file_path: req.active_file_path.clone(),
                active_file_content: None,
                selected_text: None,
                redlookup_mcp_url: req.redlookup_mcp_url.clone(),
                session_id: None,
                execution_mode: Some("plan".into()),
                thinking_mode: Some("fast".into()),
                enabled_skills: req.enabled_skills.clone(),
                attached_context: None,
                history: Vec::new(),
                prompt: format!(
                    "You are an isolated read-only subagent ({role}). Inspect the workspace and return a concise, verified technical report.\n\nTask:\n{task}"
                ),
            };
            match run_agent_loop(sub_req, services, on_event, true) {
                Ok(sub_res) => (
                    json!({
                        "role": role,
                        "report": sub_res.reply,
                        "steps": sub_res.traces.len(),
                    })
                    .to_string(),
                    true,
                    format!("Subagent '{}' finished ({} steps)", role, sub_res.traces.len()),
                ),
                Err(e) => (
                    json!({ "error": e.to_string() }).to_string(),
                    false,
                    format!("Subagent failed: {}", e),
                ),
            }
        }

        _ => (
            json!({ "error": format!("Unknown tool {}", name) }).to_string(),
            false,
            format!("Unknown tool {}", name),
        ),
    }
}

fn tool_specs(read_only: bool, allow_subagent: bool) -> Vec<(&'static str, &'static str, Value)> {
    let mut specs = vec![
        (
            "load_skill",
            "Load the full procedural SKILL.md guide for a RedM framework or subsystem (e.g. feather-framework, vorp-core, bcc-scripts, rdr3-dataview-natives, redm-nui-studio, redm-security-resmon-audit, redm-zero-relog-hmr).",
            json!({
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"]
            }),
        ),
        (
            "memory_search",
            "Search persistent semantic memories and past episodic debugging sessions for facts, conventions, or previous fixes.",
            json!({
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": ["query"]
            }),
        ),
        (
            "memory_save",
            "Persist an important fact, server convention, preference, DB schema note, or resolved pitfall into Scout's long-term semantic memory.",
            json!({
                "type": "object",
                "properties": {
                    "category": { "type": "string", "enum": ["fact", "preference", "pitfall", "schema", "framework"] },
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "tags": { "type": "string" }
                },
                "required": ["title", "content"]
            }),
        ),
        (
            "memory_forget",
            "Delete an outdated or incorrect memory entry by its numeric id.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "integer" } },
                "required": ["id"]
            }),
        ),
        (
            "redlookup_search",
            "Search the local 29,967-entry RedLookup SQLite FTS5 database for verified RDR3/CFX natives, objects, peds, controls, blips, and vehicles.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "kind": { "type": "string", "enum": ["all", "native", "object", "ped", "control", "blip", "vehicle"] }
                },
                "required": ["query"]
            }),
        ),
        (
            "redlookup_verify_hash",
            "Verify an exact 0x... hex native, control, or asset hash against RedLookup before writing it into Lua.",
            json!({
                "type": "object",
                "properties": { "hash": { "type": "string" } },
                "required": ["hash"]
            }),
        ),
        (
            "read_file",
            "Read a text file from disk. Optionally pass start_line and end_line for numbered line ranges.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "start_line": { "type": "integer" },
                    "end_line": { "type": "integer" }
                },
                "required": ["path"]
            }),
        ),
        (
            "list_directory",
            "List files and folders in a workspace directory.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "depth": { "type": "integer" }
                }
            }),
        ),
        (
            "glob_files",
            "Find files in the workspace whose path matches a pattern (e.g. 'fxmanifest.lua', 'server', '.sql').",
            json!({
                "type": "object",
                "properties": { "pattern": { "type": "string" } },
                "required": ["pattern"]
            }),
        ),
        (
            "search_workspace",
            "Search text across Lua, NUI, SQL, and CFG files in the open RedM workspace.",
            json!({
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": ["query"]
            }),
        ),
        (
            "lint_lua_file",
            "Run Scout's deterministic RedM manifest, Lua 5.4 syntax, native-hash, security, resmon, and lifecycle linter on a Lua file.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                }
            }),
        ),
        (
            "simulate_lua",
            "Execute a Lua 5.4 script inside Scout's headless Cfx/RedM mock VM (with VORP, Feather, BCC, RSG, RedEM, oxmysql mocks and live native hash verification).",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                }
            }),
        ),
        (
            "redlookup_mcp_call",
            "Invoke a tool on the connected live RedLookup MCP server.",
            json!({
                "type": "object",
                "properties": {
                    "tool": { "type": "string" },
                    "arguments": { "type": "object" }
                },
                "required": ["tool"]
            }),
        ),
    ];

    if !read_only {
        specs.push((
            "edit_file",
            "Apply a surgical search-and-replace patch to an existing file. Automatically captures a revert checkpoint AND runs Lua 5.4 syntax + RedM linting on the result.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "target": { "type": "string", "description": "Exact existing snippet to replace" },
                    "replacement": { "type": "string", "description": "Exact replacement snippet" }
                },
                "required": ["path", "target", "replacement"]
            }),
        ));
        specs.push((
            "write_file",
            "Create a new file or replace a full file on disk. Automatically captures a revert checkpoint AND runs Lua 5.4 syntax + RedM linting.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
        ));
        specs.push((
            "trigger_hmr_reload",
            "Queue a zero-relog HMR reload for a RedM resource via scout-hmr.",
            json!({
                "type": "object",
                "properties": { "resource": { "type": "string" } },
                "required": ["resource"]
            }),
        ));
    }

    if allow_subagent {
        specs.push((
            "spawn_subagent",
            "Launch an isolated read-only subagent in a fresh context window to inspect multiple resources or audit a server and return a condensed report.",
            json!({
                "type": "object",
                "properties": {
                    "role": { "type": "string", "description": "Short role title e.g. 'RedM Security Auditor'" },
                    "task": { "type": "string", "description": "Clear research or audit instructions" }
                },
                "required": ["task"]
            }),
        ));
    }

    specs
}

fn build_openai_tool_definitions(read_only: bool, allow_subagent: bool) -> Value {
    let arr: Vec<Value> = tool_specs(read_only, allow_subagent)
        .into_iter()
        .map(|(name, description, parameters)| {
            json!({
                "type": "function",
                "function": {
                    "name": name,
                    "description": description,
                    "parameters": parameters
                }
            })
        })
        .collect();
    Value::Array(arr)
}

fn build_anthropic_tool_definitions(read_only: bool, allow_subagent: bool) -> Value {
    let specs = tool_specs(read_only, allow_subagent);
    let last_idx = specs.len().saturating_sub(1);
    let arr: Vec<Value> = specs
        .into_iter()
        .enumerate()
        .map(|(idx, (name, description, input_schema))| {
            let mut obj = json!({
                "name": name,
                "description": description,
                "input_schema": input_schema
            });
            // Cache the entire tool catalog via Anthropic ephemeral prompt caching
            if idx == last_idx {
                obj["cache_control"] = json!({ "type": "ephemeral" });
            }
            obj
        })
        .collect();
    Value::Array(arr)
}

#[cfg(test)]
mod stop_tests {
    use super::*;

    #[test]
    fn a_blocked_model_call_is_abandoned_as_soon_as_stop_is_pressed() {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            flag.store(true, Ordering::Relaxed);
        });
        let started = std::time::Instant::now();
        let out = run_cancellable(&cancel, || {
            std::thread::sleep(Duration::from_secs(20));
            1
        });
        assert!(out.is_none());
        assert!(started.elapsed() < Duration::from_secs(3), "Stop took {:?}", started.elapsed());
    }

    #[test]
    fn a_finished_model_call_is_returned() {
        let cancel = AtomicBool::new(false);
        assert_eq!(run_cancellable(&cancel, || 7), Some(7));
    }

    #[test]
    fn a_turn_cut_short_keeps_its_edits_and_says_so() {
        let budget = compact_chat_history(&[], "openai", false).1;
        let cp = CheckpointSummary {
            id: "cp_1".into(),
            path: "a.lua".into(),
            existed: true,
            timestamp: String::new(),
            tool: "edit_file".into(),
        };
        let res = stopped_turn(
            Some("openai rejected the request (529): overloaded".into()),
            vec![AgentToolTrace { tool: "edit_file".into(), args: String::new(), summary: String::new(), ok: true }],
            vec!["a.lua".into()],
            vec![cp],
            budget.clone(),
            "openai (x)".into(),
        );
        assert_eq!(res.edited_files, vec!["a.lua".to_string()]);
        assert_eq!(res.checkpoints.len(), 1);
        assert!(res.reply.contains("529"));
        assert!(res.reply.contains("changed 1 file"));

        let stopped = stopped_turn(None, Vec::new(), Vec::new(), Vec::new(), budget, "x".into());
        assert_eq!(stopped.reply, "Stopped.");
    }
}
