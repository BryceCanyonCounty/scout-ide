pub mod checkpoints;
pub mod compaction;
pub mod context_pack;
pub mod memory;
pub mod models;
pub mod path_fix;
pub mod paths;
mod responses;
pub mod runs;
pub mod skills;

use crate::analyzer::{classify_file_context, lint_lua_content};
use crate::harness::checkpoints::{CheckpointStore, CheckpointSummary};
use crate::harness::compaction::{
    budget_for, build_compact_repo_map, compact_chat_history, estimate_value_tokens, fit_request,
    is_context_overflow, mask_old_tool_outputs, request_limit, tool_result_cap_chars, ContextBudgetInfo,
    RequestFit,
};
use crate::harness::memory::{EpisodicTurn, MemoryEngine};
use crate::harness::paths::{protected_write_reason, resolve_in_workspace, Access};
use crate::harness::runs::{Approval, ApprovalBroker};
use crate::harness::skills::{build_skills_prompt_index, load_skill_by_name};
use crate::hmr::{
    game_log, redm_state,
    simulator::{check_lua_syntax, run_headless_lua},
    HmrManager,
};

/// What Scout should do about a RedM that froze while starting.
const FROZEN_REDM_NEXT: &str =
    "Close it and open it again with launch_redm and restart set to true (the user is asked first), then read_game_log with wait_for \"connectOK\".";

/// What Scout should do about a RedM that was on the server and lost it.
const LEFT_SERVER_NEXT: &str =
    "With the test server running, close RedM and open it again with launch_redm and restart set to true (the user is asked first) so it joins again, then read_game_log with wait_for \"connectOK\".";
use crate::redlookup::RedLookupEngine;
use crate::workspace::{
    is_non_utf8_file, read_dir_tree, read_text_file, search_in_workspace, write_text_file,
};
use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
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
5b. In multiplayer the server's clock and weather overwrite local changes: set the time with `_NETWORK_CLOCK_TIME_OVERRIDE` (`0x669E223E64B1903C`, clear it with `NETWORK_CLEAR_CLOCK_TIME_OVERRIDE` on stop), not `SetClockTime`.
6. For large multi-resource server audits, delegate read-only reconnaissance via `spawn_subagent` to keep the main context clean.
7. Keep answers concise, clear, and actionable.
8. Only say you changed, reloaded, ran, tested or verified something when a step in this turn actually did it and succeeded. If a step failed, say so plainly.
9. Test in game yourself. When the user asks you to test, try or prove a script in game, do the whole loop: `game_status`; `start_server` and `launch_redm` if they are not running (then wait for "connectOK" with `read_game_log`); `trigger_hmr_reload` after saving changes; set the script off (for a command it registered with `RegisterCommand(name, fn, true)`, use `run_server_command`); then read what happened with `read_server_console` (server side) and `read_game_log` (client side), passing the `after` cursors you got before. Have the script print a short line such as `print('[my_script] spawned horse=' .. tostring(DoesEntityExist(horse)))` so you can read the result back. On SCRIPT ERROR, fix it and run the loop again. A test passed only when you have read the expected line."#;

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
    /// "files" | "folder" | "resource" (sent as `paths`, packed when the message is sent),
    /// or "native" | "diagnostics" | "map" (sent as `content`).
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub content: String,
    /// Files or folders, as the chat panel picked them. Packed here, within the message budget.
    #[serde(default)]
    pub paths: Option<Vec<String>>,
}

/// How much attached text one message may carry, in characters (about four per token).
///
/// About a quarter of the model's window, and never more than ~25k tokens: the attachments
/// are sent again with every step Scout takes in a turn, so a large pack costs many times over.
fn attachment_budget_chars(provider: &str) -> usize {
    compaction::max_context_for_provider(provider).min(100_000)
}

/// Text-only attachments (a native, the problem list, map zones) are small; this caps a runaway one.
const MAX_TEXT_ATTACHMENT_CHARS: usize = 8_000;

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
    /// The id the caller picked for this run: Stop names it, and progress events carry it.
    #[serde(default)]
    pub run_id: Option<String>,
    /// "panel" for the chat panel (one at a time). Other callers (inline edit, release notes)
    /// may run alongside it.
    #[serde(default)]
    pub origin: Option<String>,
    /// Send the whole open file, uncut (an inline edit of the whole file).
    #[serde(default)]
    pub full_file: Option<bool>,
    /// The server folder to start when testing in game: the open folder, or the test server
    /// linked to a single script.
    #[serde(default)]
    pub server_root: Option<String>,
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
    /// Each run has its own, so stopping one run never stops another.
    pub cancel: Arc<AtomicBool>,
    /// Where steps that need the user's OK wait for it. `None` when nobody can answer (a run
    /// that does not come from the chat panel): those steps are then refused.
    pub approvals: Option<Arc<ApprovalBroker>>,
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

/// How long to wait before each new try of a model call that failed for a passing reason.
const RETRY_WAITS_SECS: [u64; 3] = [2, 5, 10];

/// Failures worth another try: no answer at all (a dropped connection or a timeout), rate
/// limits, and busy or failing servers. A rejected request (bad key, unknown model, request
/// too long) fails the same way every time, so it is not retried.
fn is_passing_failure(err: &ProviderHttpError) -> bool {
    matches!(err.status, 0 | 408 | 409 | 425 | 429 | 500 | 502 | 503 | 504 | 520..=529)
}

fn provider_display_name(provider: &str) -> &str {
    match provider {
        "anthropic" => "Anthropic",
        "openai" => "OpenAI",
        "openrouter" => "OpenRouter",
        "gemini" => "Gemini",
        "custom" => "Your model server",
        other => other,
    }
}

/// The status line shown while Scout waits to try a model call again.
fn retry_notice(provider: &str, err: &ProviderHttpError, wait_secs: u64, attempt: usize) -> String {
    let name = provider_display_name(provider);
    let what = match err.status {
        0 => format!("Lost the connection to {name}"),
        429 => format!("{name} is busy"),
        code => format!("{name} had a problem ({code})"),
    };
    format!("{what}. Trying again in {wait_secs} s ({attempt} of {})…", RETRY_WAITS_SECS.len())
}

/// Waits `total`, checking for Stop. False when the user stopped the run.
fn wait_unless_stopped(cancel: &AtomicBool, total: Duration) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < total {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    !cancel.load(Ordering::Relaxed)
}

/// One model call that survives a dropped connection or a busy provider, so a long run does
/// not end on a single network hiccup. It is tried up to three more times, 2, 5 and 10
/// seconds apart, with a status line each time; Stop ends the wait at once. Any other error
/// comes back from the first try.
fn call_with_retries(
    cancel: &AtomicBool,
    provider: &str,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    mut call: impl FnMut() -> std::result::Result<Value, ProviderHttpError>,
) -> std::result::Result<Value, ProviderHttpError> {
    let mut attempt = 0;
    loop {
        match call() {
            Err(err) if attempt < RETRY_WAITS_SECS.len() && is_passing_failure(&err) && !cancel.load(Ordering::Relaxed) => {
                let wait = RETRY_WAITS_SECS[attempt];
                attempt += 1;
                on_event(AgentStreamEvent {
                    kind: "status".into(),
                    message: retry_notice(provider, &err, wait, attempt),
                    tool: None,
                    ok: None,
                });
                if !wait_unless_stopped(cancel, Duration::from_secs(wait)) {
                    return Err(err);
                }
            }
            other => return other,
        }
    }
}

/// The error a model call reports when the user pressed Stop while it was running.
fn stopped_mid_reply() -> ProviderHttpError {
    ProviderHttpError {
        status: 0,
        message: "The model stopped answering part-way through.".into(),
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
    let attachments = req.attached_context.as_deref().unwrap_or(&[]);
    let attached_paths: Vec<String> = attachments
        .iter()
        .flat_map(|a| a.paths.clone().unwrap_or_default())
        .filter_map(|p| resolve_in_workspace(req.workspace_root.as_deref(), &p, Access::Read).ok())
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    // The open file is already in an attachment: do not send it twice.
    let active_is_attached = req
        .active_file_path
        .as_deref()
        .map(|p| context_pack::covered_by(p, &attached_paths))
        .unwrap_or(false);

    if let Some(ref sel) = req.selected_text.as_ref().filter(|s| !s.trim().is_empty()) {
        user_ctx.push_str(&format!("Selected Code:\n```lua\n{}\n```\n", sel));
    } else if let Some(content) = req.active_file_content.as_ref().filter(|_| !active_is_attached) {
        let view = if req.full_file == Some(true) {
            content.clone()
        } else {
            render_file_view(content, None, None, active_file_cap_chars(&req.provider))
        };
        user_ctx.push_str(&format!("Active File Contents:\n```lua\n{}\n```\n", view));
    }

    let mut remaining = attachment_budget_chars(&req.provider);
    for att in attachments {
        let body = match att.paths.as_ref().filter(|p| !p.is_empty()) {
            Some(paths) => context_pack::build_context_pack(req.workspace_root.as_deref(), paths, remaining).text,
            None => {
                let cap = remaining.min(MAX_TEXT_ATTACHMENT_CHARS);
                let mut text: String = att.content.chars().take(cap).collect();
                if text.len() < att.content.len() {
                    text.push_str("\n(cut here to save room)");
                }
                text
            }
        };
        remaining = remaining.saturating_sub(body.len());
        user_ctx.push_str(&format!("\n--- Attached {} ({}) ---\n{}\n", att.kind, att.label, body));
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
    let max_steps = step_budget(is_subagent, req.execution_mode.as_deref());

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
    let mut guard = RepeatGuard::default();
    let mut budget = budget;
    // Earlier turns sit before this turn's request, which is the last message so far.
    let mut history_range = (0usize, messages.len() - 1);
    let fixed_tokens = estimate_value_tokens(&Value::String(system_prompt.to_string()))
        + estimate_value_tokens(&tools_schema);
    let limit = request_limit(&req.provider, ANTHROPIC_MAX_TOKENS);
    let mut overflow_retried = false;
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
        call_with_retries(&services.cancel, "anthropic", on_event, || {
            let (endpoint, key, body) = (endpoint.clone(), api_key.clone(), payload.clone());
            run_cancellable(&services.cancel, move || post_anthropic(&endpoint, &key, &body, fallbacks))
                .unwrap_or_else(|| Err(stopped_mid_reply()))
        })
    };

    for step in 0..max_steps {
        if services.cancel.load(Ordering::Relaxed) {
            end_early!(String::new());
        }
        let fit = fit_request(&mut messages, &mut history_range, fixed_tokens, limit, false);
        note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);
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
            "max_tokens": ANTHROPIC_MAX_TOKENS,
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
            // Too long for the model after all: make more room once and try again.
            Err(e) if !overflow_retried && is_context_overflow(&e.message) && !services.cancel.load(Ordering::Relaxed) => {
                overflow_retried = true;
                let fit = fit_request(&mut messages, &mut history_range, fixed_tokens, limit * 3 / 4, true);
                note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);
                payload["messages"] = json!(messages);
                match post(&payload, use_fallbacks) {
                    Ok(v) => v,
                    Err(e) => end_early!(e.message),
                }
            }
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

            let (tool_out, ok, summary) = run_tool_step(
                &mut guard,
                fn_name,
                &fn_args_raw,
                req,
                services,
                on_event,
                read_only,
                is_subagent,
                &mut edited_files,
                &mut checkpoints,
            );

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
        reply: step_limit_reply(max_steps, edited_files.len()),
        traces,
        edited_files,
        checkpoints,
        budget,
        provider_used: format!("Anthropic ({})", served_model),
    })
}

/// Reply room for Anthropic models. Thinking counts toward it.
const ANTHROPIC_MAX_TOKENS: usize = 16_000;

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
        Ok(resp) => {
            let status = resp.status();
            resp.into_json::<Value>()
                .map_err(|e| {
                    let message = format!("Could not read Anthropic's reply: {}", e);
                    unreadable_reply(status, e, message)
                })
        }
        Err(e) => Err(provider_http_error("Anthropic", endpoint, e)),
    }
}

/// A reply that came back but could not be read. A connection that dropped part-way through
/// counts as no answer (status 0), so it is tried again; a whole reply that is not valid JSON
/// would fail the same way every time, and was already paid for, so it keeps its own status.
fn unreadable_reply(status: u16, err: std::io::Error, message: String) -> ProviderHttpError {
    let malformed = err.kind() == std::io::ErrorKind::InvalidData;
    ProviderHttpError { status: if malformed { status } else { 0 }, message }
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
    let mut guard = RepeatGuard::default();
    let mut budget = budget;
    // [system, earlier turns..., this turn's request]
    let mut history_range = (1usize, messages.len() - 2);
    let fixed_tokens = estimate_value_tokens(&tools_schema);
    // The built-in model gets a ceiling on each reply; its window holds the reply too.
    let reply_tokens = if req.provider == "slm" { Some(slm_reply_tokens(req)) } else { None };
    let limit = request_limit(&req.provider, reply_tokens.unwrap_or(0));
    let mut overflow_retried = false;
    // A step the model wrote as broken JSON is refused by the model server itself; tell the
    // model and let it try again a couple of times instead of ending the turn.
    let mut bad_step_retries = 0;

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

    let build_payload = |messages: &[Value]| -> Value {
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
        // A ceiling, so thinking or a runaway reply cannot fill the whole window.
        if let Some(n) = reply_tokens {
            payload["max_tokens"] = json!(n);
        }
        payload
    };
    let send = |payload: Value| -> std::result::Result<Value, String> {
        if let Some(target) = local_http_target(&endpoint) {
            // A model on this computer works on one request at a time. Stop must close the
            // connection, or the model keeps writing the stopped reply and the next
            // message waits behind it.
            let (provider, key) = (req.provider.clone(), req.api_key.clone());
            let cancel = services.cancel.clone();
            return run_cancellable(&services.cancel, move || {
                post_local_cancellable(&target, &provider, key.as_deref(), &payload, &cancel)
            })
            .unwrap_or_else(|| Err(stopped_mid_reply().message));
        }
        call_with_retries(&services.cancel, &req.provider, on_event, || {
            let (endpoint, provider, key, body) = (endpoint.clone(), req.provider.clone(), req.api_key.clone(), payload.clone());
            run_cancellable(&services.cancel, move || post_openai_compat(&endpoint, &provider, key.as_deref(), body))
                .unwrap_or_else(|| Err(stopped_mid_reply()))
        })
        .map_err(|err| err.message)
    };

    for step in 0..max_steps {
        if services.cancel.load(Ordering::Relaxed) {
            end_early!(String::new());
        }
        // Mask older bulky tool outputs to preserve KV cache & prevent context rot
        mask_old_tool_outputs(&mut messages, 4);
        let fit = fit_request(&mut messages, &mut history_range, fixed_tokens, limit, false);
        note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);

        on_event(AgentStreamEvent {
            kind: "status".into(),
            message: if step == 0 { "Thinking…".to_string() } else { format!("Thinking… (step {})", step + 1) },
            tool: None,
            ok: None,
        });

        let val = match send(build_payload(&messages)) {
            Ok(v) => v,
            // Too long for the model after all: make more room once and try again.
            Err(message)
                if !overflow_retried && is_context_overflow(&message) && !services.cancel.load(Ordering::Relaxed) =>
            {
                overflow_retried = true;
                let fit = fit_request(&mut messages, &mut history_range, fixed_tokens, limit * 3 / 4, true);
                note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);
                match send(build_payload(&messages)) {
                    Ok(v) => v,
                    Err(message) => end_early!(message),
                }
            }
            Err(message)
                if bad_step_retries < 2 && is_broken_step_error(&message) && !services.cancel.load(Ordering::Relaxed) =>
            {
                bad_step_retries += 1;
                on_event(AgentStreamEvent {
                    kind: "status".into(),
                    message: "Scout wrote a step it could not run. Trying again…".into(),
                    tool: None,
                    ok: None,
                });
                messages.push(json!({
                    "role": "user",
                    "content": "(Scout IDE) Your last reply asked for a step whose arguments were cut off or were not valid JSON, so nothing ran. Try again with one small step: to change part of a file, read it first, then use edit_file with a short target copied exactly from the file. Do not rewrite whole files."
                }));
                continue;
            }
            Err(message) => end_early!(message),
        };

        let mut choice_msg = match val.pointer("/choices/0/message").cloned() {
            Some(m) => m,
            None => end_early!(format!("{} sent back an empty reply.", req.provider)),
        };
        let finish_reason = val
            .pointer("/choices/0/finish_reason")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        // The model's private reasoning is not needed again and would only use up room.
        if let Some(obj) = choice_msg.as_object_mut() {
            obj.remove("reasoning_content");
        }

        let tool_calls = choice_msg
            .get("tool_calls")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        if tool_calls.is_empty() {
            let mut reply = choice_msg
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if reply.trim().is_empty() {
                end_early!(if finish_reason == "length" {
                    "The model used up all its room for this reply before it wrote an answer (thinking can take most of it). Ask again, or turn off deep thinking for this question.".to_string()
                } else {
                    format!("{} sent back an empty reply.", provider_label)
                });
            }
            if finish_reason == "length" {
                reply.push_str("\n\n_(Scout hit the length limit for one reply. Ask it to continue.)_");
            }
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

            let (tool_out, ok, summary) = run_tool_step(
                &mut guard,
                fn_name,
                fn_args_raw,
                req,
                services,
                on_event,
                read_only,
                is_subagent,
                &mut edited_files,
                &mut checkpoints,
            );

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
        reply: step_limit_reply(max_steps, edited_files.len()),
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
) -> std::result::Result<Value, ProviderHttpError> {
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
        .map_err(|e| provider_http_error(provider, endpoint, e))?;
    let status = resp.status();
    resp.into_json::<Value>()
        .map_err(|e| {
        let message = format!("{} sent a reply Scout could not read: {}", provider, e);
        unreadable_reply(status, e, message)
    })
}

/// Where to send a request for a model running on this computer (`http://127.0.0.1:port/path`
/// or `http://localhost:port/path`). Anything else goes through the normal HTTP client.
struct LocalHttpTarget {
    host: String,
    port: u16,
    path: String,
}

fn local_http_target(endpoint: &str) -> Option<LocalHttpTarget> {
    let rest = endpoint.trim().strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok()?),
        None => (authority, 80),
    };
    let host = host.to_ascii_lowercase();
    if host != "127.0.0.1" && host != "localhost" && host != "[::1]" {
        return None;
    }
    Some(LocalHttpTarget { host, port, path: path.to_string() })
}

/// POST JSON to a model on this computer, giving up (and closing the connection, which makes
/// llama-server cancel the generation) as soon as `cancel` is set.
fn post_local_cancellable(
    target: &LocalHttpTarget,
    provider: &str,
    api_key: Option<&str>,
    payload: &Value,
    cancel: &AtomicBool,
) -> std::result::Result<Value, String> {
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpStream, ToSocketAddrs};

    let unreachable = || {
        format!(
            "Scout could not reach the {} model at {}:{}. If it is the built-in model, start it again from the model menu.",
            if provider == "slm" { "built-in" } else { "local" },
            target.host,
            target.port
        )
    };
    let host = target.host.trim_matches(|c| c == '[' || c == ']');
    let addr = (host, target.port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .ok_or_else(unreachable)?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|_| unreachable())?;
    let _ = stream.set_nodelay(true);

    let body = serde_json::to_vec(payload).map_err(|e| format!("Scout could not prepare the request: {e}"))?;
    let mut head = format!(
        "POST {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        target.path,
        target.host,
        target.port,
        body.len()
    );
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        head.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|_| unreachable())?;

    // Read in short slices so Stop is noticed within a quarter of a second. A local model can
    // take many minutes on a slow computer, so there is no overall time limit; Stop ends it.
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = stream.shutdown(Shutdown::Both);
            return Err("Stopped.".into());
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if http_reply_complete(&raw) {
                    break;
                }
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            // Some servers reset the connection right after the last byte; keep a whole reply.
            Err(_) if http_reply_complete(&raw) => break,
            Err(_) => return Err("The model closed the connection before it finished answering.".into()),
        }
    }
    let _ = stream.shutdown(Shutdown::Both);

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("The model sent back a reply Scout could not read.")?;
    let headers = String::from_utf8_lossy(&raw[..split]).to_string();
    let mut body = raw[split + 4..].to_vec();
    let status: u16 = headers
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if headers.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        body = decode_chunked(&body).ok_or("The model sent back a reply Scout could not read.")?;
    }
    if !(200..300).contains(&status) {
        let text = String::from_utf8_lossy(&body);
        let detail = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| {
                v.pointer("/error/message")
                    .and_then(|m| m.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| text.chars().take(300).collect());
        return Err(format!("The model answered with an error ({status}): {detail}"));
    }
    serde_json::from_slice::<Value>(&body).map_err(|e| format!("{provider} sent a reply Scout could not read: {e}"))
}

/// True once `raw` holds the headers and the whole body (by Content-Length, or the last chunk).
fn http_reply_complete(raw: &[u8]) -> bool {
    let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let headers = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let body = &raw[split + 4..];
    if headers.contains("transfer-encoding: chunked") {
        return body.ends_with(b"0\r\n\r\n");
    }
    headers
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok())
        .is_some_and(|len| body.len() >= len)
}

/// Undo HTTP chunked transfer encoding.
fn decode_chunked(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line_end = data.windows(2).position(|w| w == b"\r\n")?;
        let size_text = std::str::from_utf8(&data[..line_end]).ok()?;
        let size = usize::from_str_radix(size_text.split(';').next()?.trim(), 16).ok()?;
        data = &data[line_end + 2..];
        if size == 0 {
            return Some(out);
        }
        if data.len() < size + 2 {
            return None;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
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

// ---------- Room in the model's window ----------

/// Put what `fit_request` found on the meter, and tell the panel when room was made.
fn note_fit(
    fit: &RequestFit,
    budget: &mut ContextBudgetInfo,
    provider: &str,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    is_subagent: bool,
) {
    let made_room = fit.summarized || fit.shortened;
    *budget = budget_for(provider, fit.estimated_tokens, budget.compacted || made_room);
    if made_room && !is_subagent {
        on_event(AgentStreamEvent {
            kind: "compacted".into(),
            message: if fit.summarized {
                "Summarized the earlier part of this chat to free up room".into()
            } else {
                "Shortened older steps to free up room".into()
            },
            tool: None,
            ok: Some(true),
        });
    }
}

/// The ceiling on one reply from the built-in model. Deep thinking needs more, and rewriting
/// a whole file needs room for the whole file.
fn slm_reply_tokens(req: &AgentTurnRequest) -> usize {
    let base = if req.thinking_mode.as_deref() == Some("deep") { 8_192 } else { 4_096 };
    if req.full_file == Some(true) {
        let file_tokens = req
            .active_file_content
            .as_deref()
            .map(|c| (c.len() * 2).div_ceil(7))
            .unwrap_or(0);
        base.max((file_tokens * 5 / 4 + 1_024).min(12_000))
    } else {
        base
    }
}

/// How much of the open file goes with a message, in characters.
fn active_file_cap_chars(provider: &str) -> usize {
    (compaction::max_context_for_provider(provider) * 2 / 5).clamp(6_000, 40_000)
}

// ---------- File views ----------

/// True when most line breaks in `text` are Windows ones (`\r\n`).
fn uses_crlf(text: &str) -> bool {
    let crlf = text.matches("\r\n").count();
    crlf > 0 && crlf * 2 >= text.matches('\n').count()
}

/// What the model sees of a file. The whole file as it is when it fits (and no lines were
/// asked for); otherwise numbered lines, cut on a line boundary, with a note saying exactly
/// which lines are shown and how to read the rest. Windows line endings and a byte order
/// mark are mentioned, since numbered lines do not show them.
fn render_file_view(text: &str, start: Option<usize>, end: Option<usize>, cap: usize) -> String {
    let bom = text.starts_with('\u{feff}');
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let ranged = start.is_some() || end.is_some();
    if !ranged && text.len() <= cap {
        return text.to_string();
    }
    let lines: Vec<&str> = body.lines().collect();
    let total = lines.len();
    if total == 0 {
        return "[The file is empty.]".into();
    }
    let first = start.unwrap_or(1).max(1);
    if first > total {
        return format!(
            "[The file has {} lines, so there is nothing from line {} on. Use read_file with start_line/end_line within 1–{}.]",
            total, first, total
        );
    }
    let last_wanted = end.unwrap_or(total).clamp(first, total);

    let mut out = String::new();
    let mut shown_last = first - 1;
    for (n, line) in lines.iter().enumerate().take(last_wanted).skip(first - 1).map(|(i, l)| (i + 1, l)) {
        let row = format!("{}: {}\n", n, line);
        if out.len() + row.len() > cap {
            if n == first {
                // One line longer than everything allowed: show its start.
                let mut cut = cap.min(row.len());
                while !row.is_char_boundary(cut) {
                    cut -= 1;
                }
                out.push_str(&row[..cut]);
                out.push_str(" [line cut here]\n");
                shown_last = n;
            }
            break;
        }
        out.push_str(&row);
        shown_last = n;
    }
    if first > 1 || shown_last < total {
        out.push_str(&format!(
            "[Showing lines {}–{} of {}. Use read_file with start_line/end_line for the rest.]\n",
            first, shown_last, total
        ));
    }
    if uses_crlf(body) {
        out.push_str("[This file uses Windows line endings (CRLF). edit_file matches text either way and keeps them.]\n");
    }
    if bom {
        out.push_str("[This file starts with a UTF-8 byte order mark. edit_file keeps it.]\n");
    }
    out
}

// ---------- edit_file ----------

/// Rounds with the model one turn may take. Building and testing a script in game takes about
/// 15 to 20 (set up, write, reload, run, read the logs, fix, run again), so Build mode gets room
/// for that; the repeat guard still stops a run that goes in circles. Planning only reads.
fn step_budget(is_subagent: bool, execution_mode: Option<&str>) -> usize {
    if is_subagent {
        5
    } else if execution_mode == Some("plan") {
        12
    } else {
        30
    }
}

/// What Scout says when a turn used every step it is allowed without finishing.
fn step_limit_reply(max_steps: usize, files_changed: usize) -> String {
    let changed = match files_changed {
        0 => "No files were changed.".to_string(),
        1 => "1 file was changed; see it below.".to_string(),
        n => format!("{} files were changed; see them below.", n),
    };
    format!(
        "Scout stopped after {} steps without finishing. {} Open the steps above to see what went wrong, then ask again with more detail, or say \"continue\".",
        max_steps, changed
    )
}

/// The local model server refuses a reply whose step arguments are not valid JSON (often a
/// huge step cut off by the reply limit). That is the model's slip, not a dead end.
fn is_broken_step_error(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("failed to parse tool call") || (m.contains("tool call") && m.contains("json"))
}

/// The target's lines without "12: " / "12| " line numbers, when every non-empty line has one.
fn without_line_numbers(target: &str) -> Option<Vec<String>> {
    let numbered = regex::Regex::new(r"^\s*\d+\s*[:|]\s?").ok()?;
    let lines: Vec<&str> = target.lines().collect();
    let non_empty: Vec<&&str> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
    if non_empty.is_empty() || !non_empty.iter().all(|l| numbered.is_match(l)) {
        return None;
    }
    Some(lines.iter().map(|l| numbered.replace(l, "").to_string()).collect())
}

/// Replaces the one run of whole lines in `text` that equals the target's lines when leading
/// and trailing spaces are ignored (and line numbers, if the target has them). `None` when the
/// lines are not found or found more than once.
fn replace_loose_lines(text: &str, target: &str, replacement: &str) -> Option<String> {
    let squash = |l: &str| l.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut want: Vec<String> = without_line_numbers(target)
        .unwrap_or_else(|| target.lines().map(str::to_string).collect())
        .iter()
        .map(|l| squash(l))
        .collect();
    while want.first().is_some_and(|l| l.is_empty()) {
        want.remove(0);
    }
    while want.last().is_some_and(|l| l.is_empty()) {
        want.pop();
    }
    if want.is_empty() {
        return None;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let have: Vec<String> = lines.iter().map(|l| squash(l)).collect();
    let starts: Vec<usize> = (0..have.len().saturating_sub(want.len() - 1))
        .filter(|&i| have[i..i + want.len()] == want[..])
        .collect();
    if starts.len() != 1 {
        return None;
    }
    let i = starts[0];
    let mut out: Vec<String> = lines[..i].iter().map(|s| s.to_string()).collect();
    let repl = without_line_numbers(replacement)
        .map(|ls| ls.join("\n"))
        .unwrap_or_else(|| replacement.to_string());
    out.push(repl.trim_end_matches('\n').to_string());
    out.extend(lines[i + want.len()..].iter().map(|s| s.to_string()));
    Some(out.join("\n"))
}

/// The "not found" message, with the lines of the file that look most like the target, so the
/// model can copy the real text instead of guessing again.
fn not_found_hint(text: &str, target: &str, file: &str) -> String {
    let first = target
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    // The file line sharing the most words with the first line of the target.
    let words: Vec<&str> = first.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| w.len() > 2).collect();
    let best = lines
        .iter()
        .enumerate()
        .map(|(i, l)| (i, words.iter().filter(|w| l.contains(**w)).count()))
        .filter(|&(_, score)| score > 0)
        .max_by_key(|&(i, score)| (score, usize::MAX - i));
    let last_line = lines.iter().rev().find(|l| !l.trim().is_empty()).copied().unwrap_or("");
    let mut msg = format!("Could not find the text to replace in {}. Copy the target exactly from the file.", file);
    if let Some((i, _)) = best {
        let from = i.saturating_sub(1);
        let to = (i + 2).min(lines.len());
        msg.push_str(&format!(
            " The closest lines in the file are:\n```\n{}\n```",
            lines[from..to].join("\n")
        ));
    }
    msg.push_str(&format!(
        "\nTo add something at the end of the file, use its last line as the target and repeat that line at the start of the replacement. The last line is:\n```\n{}\n```",
        last_line
    ));
    msg
}

/// The model (and the editor) work with `\n` line breaks, while a file saved on Windows uses
/// `\r\n`. When the exact text is not there, both sides are compared with `\n` only, and the
/// result is written back with the file's own line endings (and its byte order mark, if any).
fn apply_edit(existing: &str, target: &str, replacement: &str, file: &str) -> std::result::Result<String, String> {
    let many = |n: usize| {
        format!(
            "The text to replace appears {} times in {}. Add a few lines from around the place you mean so it matches only once.",
            n, file
        )
    };
    let bom = existing.starts_with('\u{feff}');
    let body = existing.strip_prefix('\u{feff}').unwrap_or(existing);
    let crlf = uses_crlf(body);
    let with_endings = |text: &str| {
        let lf = text.replace("\r\n", "\n");
        if crlf {
            lf.replace('\n', "\r\n")
        } else {
            lf
        }
    };

    match existing.matches(target).count() {
        1 => return Ok(existing.replacen(target, &with_endings(replacement), 1)),
        0 => {}
        n => return Err(many(n)),
    }
    let norm = body.replace("\r\n", "\n");
    let wanted = target.replace("\r\n", "\n");
    let wanted = wanted.strip_prefix('\u{feff}').unwrap_or(&wanted);
    if wanted.is_empty() {
        return Err(format!("Could not find the text to replace in {}.", file));
    }
    match norm.matches(wanted).count() {
        0 => {
            // Small models often change indentation or spacing, or copy the "12: " line numbers
            // of a numbered view. Match whole lines with those differences ignored, if that
            // finds exactly one place.
            if let Some(updated) = replace_loose_lines(&norm, wanted, &replacement.replace("\r\n", "\n")) {
                let mut updated = if crlf { updated.replace('\n', "\r\n") } else { updated };
                if bom {
                    updated.insert(0, '\u{feff}');
                }
                return Ok(updated);
            }
            Err(not_found_hint(&norm, wanted, file))
        }
        1 => {
            let updated = norm.replacen(wanted, &replacement.replace("\r\n", "\n"), 1);
            let mut updated = if crlf { updated.replace('\n', "\r\n") } else { updated };
            if bom {
                updated.insert(0, '\u{feff}');
            }
            Ok(updated)
        }
        n => Err(many(n)),
    }
}

// ---------- Tool arguments ----------

/// A tool call's arguments as a JSON object. A JSON string that itself holds the object is
/// accepted too (some models wrap them twice), and so are no arguments at all.
fn parse_tool_args(tool: &str, raw: &str) -> std::result::Result<Value, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(json!({}));
    }
    let bad = |why: String| {
        format!(
            "Could not read the arguments for {}: {}. Send them as one JSON object, for example {}.",
            tool,
            why,
            tool_example(tool)
        )
    };
    let parsed: Value = serde_json::from_str(raw).map_err(|e| bad(e.to_string()))?;
    let parsed = match parsed {
        Value::String(inner) => serde_json::from_str::<Value>(inner.trim()).map_err(|e| bad(e.to_string()))?,
        other => other,
    };
    match parsed {
        Value::Object(_) => Ok(parsed),
        Value::Null => Ok(json!({})),
        other => Err(bad(format!(
            "expected a JSON object but got {}",
            match other {
                Value::Array(_) => "a list",
                Value::Number(_) => "a number",
                Value::Bool(_) => "true or false",
                _ => "text",
            }
        ))),
    }
}

/// (required fields, all fields) of a tool, from its schema.
fn tool_fields(tool: &str) -> (Vec<String>, Vec<String>) {
    tool_specs(false, true)
        .into_iter()
        .find(|(n, _, _)| *n == tool)
        .map(|(_, _, schema)| {
            let all = schema
                .get("properties")
                .and_then(|p| p.as_object())
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            let required = schema
                .get("required")
                .and_then(|r| r.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            (required, all)
        })
        .unwrap_or_default()
}

fn tool_example(tool: &str) -> String {
    let (required, _) = tool_fields(tool);
    let fields: Vec<String> = required.iter().map(|f| format!("\"{}\": ...", f)).collect();
    format!("{{{}}}", fields.join(", "))
}

/// The error for a required field that is missing (or is not text).
fn missing_field(tool: &str, field: &str, args: &Value) -> (String, bool, String) {
    let (required, all) = tool_fields(tool);
    let sent: Vec<String> = args.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    let message = format!(
        "{} needs the field \"{}\", and it was missing or not the right kind of value. Required fields: {}. All fields: {}. You sent: {}. Nothing was changed.",
        tool,
        field,
        required.join(", "),
        all.join(", "),
        if sent.is_empty() { "no fields".to_string() } else { sent.join(", ") }
    );
    (json!({ "error": message }).to_string(), false, format!("{} was missing \"{}\"", tool, field))
}

fn arg_str<'a>(tool: &str, args: &'a Value, field: &str) -> std::result::Result<&'a str, (String, bool, String)> {
    args.get(field).and_then(|v| v.as_str()).ok_or_else(|| missing_field(tool, field, args))
}

/// A whole number, sent as a number or as text ("12").
fn arg_usize(args: &Value, field: &str) -> Option<usize> {
    match args.get(field)? {
        Value::Number(n) => n.as_u64().map(|n| n as usize),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

// ---------- One step ----------

/// Watches the steps of one turn for repeats.
#[derive(Default)]
struct RepeatGuard {
    last_sig: String,
    repeats: usize,
    /// For each file, the edit_file / write_file call that last changed it.
    applied: HashMap<String, String>,
    /// Files this turn has read, changed or created: Scout knows what is in them.
    known: std::collections::HashSet<PathBuf>,
}

impl RepeatGuard {
    /// An error when this call must not run again.
    fn check(&mut self, name: &str, raw_args: &str) -> Option<(String, bool, String)> {
        let sig = format!("{}:{}", name, raw_args.trim());
        if sig == self.last_sig {
            self.repeats += 1;
        } else {
            self.last_sig = sig.clone();
            self.repeats = 0;
        }
        if matches!(name, "edit_file" | "write_file") {
            if let Some(path) = file_arg(raw_args) {
                if self.applied.get(&path) == Some(&sig) {
                    let message = format!(
                        "This exact change was already applied to {}, so it was not applied again. Read the file to see how it looks now.",
                        path
                    );
                    return Some((
                        json!({ "error": message }).to_string(),
                        false,
                        format!("Skipped a repeat of a change already made to {}", file_label(&path)),
                    ));
                }
            }
        }
        if self.repeats >= 2 {
            return Some((
                json!({ "error": "This exact step already ran twice in a row with the same result. Try something different." })
                    .to_string(),
                false,
                "Stopped a step that kept repeating".into(),
            ));
        }
        None
    }

    /// An edit_file / write_file call changed its file.
    fn applied(&mut self, name: &str, raw_args: &str) {
        if let Some(path) = file_arg(raw_args) {
            self.applied.insert(path, format!("{}:{}", name, raw_args.trim()));
        }
    }
}

fn file_arg(raw_args: &str) -> Option<String> {
    parse_tool_args("", raw_args)
        .ok()?
        .get("path")?
        .as_str()
        .map(|p| p.trim().replace('\\', "/"))
}

/// Run one step the model asked for: refuse repeats, run it, and keep its result within the
/// room one result may take.
#[allow(clippy::too_many_arguments)]
fn run_tool_step(
    guard: &mut RepeatGuard,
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
    if let Some(blocked) = guard.check(name, raw_args) {
        return blocked;
    }
    let root = req.workspace_root.as_deref();
    // Development builds only: keep the model's raw steps, to see why one fails.
    #[cfg(debug_assertions)]
    {
        use std::io::Write;
        if let Some(dir) = dirs::data_local_dir() {
            let path = dir.join("scout-ide").join("dev-tool-calls.log");
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{} {} {}", req.provider, name, raw_args.replace('\n', "\\n"));
            }
        }
    }
    // A path the model wrote slightly wrong (a dropped [category] folder, most often) is
    // pointed at the one real file it meant, or refused before a stray copy is created.
    let mut note = None;
    let mut fixed_args = None;
    if matches!(name, "read_file" | "edit_file" | "write_file") {
        match check_file_step(name, raw_args, root, &guard.known) {
            FileStepCheck::Fine => {}
            FileStepCheck::Refuse(message) => {
                return (json!({ "error": message }).to_string(), false, "Asked Scout to use the right file".into());
            }
            FileStepCheck::UsePath { args, message } => {
                fixed_args = Some(args);
                note = Some(message);
            }
        }
    }
    let raw_args = fixed_args.as_deref().unwrap_or(raw_args);
    let before = edited_files.len();
    let (out, ok, summary) = execute_agent_tool(
        name,
        raw_args,
        req,
        services,
        on_event,
        read_only,
        is_subagent,
        edited_files,
        checkpoints,
    );
    if edited_files.len() > before {
        guard.applied(name, raw_args);
    }
    if ok && matches!(name, "read_file" | "edit_file" | "write_file") {
        if let Some(pb) = file_arg(raw_args).and_then(|p| resolve_in_workspace(root, &p, Access::Read).ok()) {
            guard.known.insert(pb);
        }
    }
    let out = match note {
        Some(n) => format!("[{}]\n{}", n, out),
        None => out,
    };
    (cap_tool_output(out, tool_result_cap_chars(&req.provider)), ok, summary)
}

/// What to do with a file step before it runs.
enum FileStepCheck {
    Fine,
    /// Do not run it; tell the model why.
    Refuse(String),
    /// Run it on another path (these arguments), and tell the model.
    UsePath { args: String, message: String },
}

/// Before a read_file / edit_file / write_file step:
/// - a path that does not exist but clearly means one real file is pointed at that file
///   (read and edit) or refused with the right path (write, so no stray copy is created);
/// - a new file in a script folder that exists elsewhere is refused with the right path;
/// - write_file over an existing file Scout has not read in this turn, or that would remove most
///   of it, is refused: edit_file changes part of a file without losing the rest.
fn check_file_step(
    name: &str,
    raw_args: &str,
    root: Option<&str>,
    known: &std::collections::HashSet<PathBuf>,
) -> FileStepCheck {
    let Ok(mut args) = parse_tool_args(name, raw_args) else { return FileStepCheck::Fine };
    // Some models write their own step format inside a value; take the real values back out.
    let repaired = split_leaked_parameters(&mut args);
    let fine = |args: &Value| {
        if repaired {
            FileStepCheck::UsePath {
                args: args.to_string(),
                message: "Note: this step's values were written in the wrong format; Scout read them as separate values.".into(),
            }
        } else {
            FileStepCheck::Fine
        }
    };
    let Some(raw_path) = args.get("path").and_then(|v| v.as_str()).map(str::to_string) else {
        return fine(&args);
    };
    if let Some(bad) = bad_path_char(&raw_path) {
        return FileStepCheck::Refuse(format!(
            "That path has {} in it, which a file name cannot have, so nothing was done. Send only the path, for example \"resources/[local]/my_script/server/main.lua\".",
            bad
        ));
    }
    let Some(root_dir) = root.map(PathBuf::from) else { return fine(&args) };
    let Ok(pb) = resolve_in_workspace(root, &raw_path, Access::Read) else { return fine(&args) };

    if !pb.exists() {
        // A file that must exist may be matched on its script folder and name alone; a new
        // file only on a longer match, so a brand-new script is never mistaken for another.
        let real = if name == "write_file" {
            path_fix::find_intended_file(&root_dir, &raw_path)
        } else {
            path_fix::find_intended_existing_file(&root_dir, &raw_path)
        };
        if let Some(real) = real {
            let label = path_fix::rel_label(&root_dir, &real);
            if name == "write_file" {
                return FileStepCheck::Refuse(format!(
                    "{} does not exist, but {} does. Nothing was written. To change that file, read it and use edit_file with path \"{}\".",
                    raw_path, label, label
                ));
            }
            args["path"] = json!(label.clone());
            return FileStepCheck::UsePath {
                args: args.to_string(),
                message: format!("Note: {} does not exist, so Scout used {} instead.", raw_path, label),
            };
        }
        if name == "write_file" {
            if let Some(meant) = path_fix::find_intended_new_path(&root_dir, &raw_path) {
                let label = path_fix::rel_label(&root_dir, &meant);
                return FileStepCheck::Refuse(format!(
                    "That script folder is somewhere else. Nothing was written, so no second copy of the script was made. Use path \"{}\".",
                    label
                ));
            }
        }
        return fine(&args);
    }

    if name == "write_file" && pb.is_file() {
        if !known.contains(&pb) {
            return FileStepCheck::Refuse(format!(
                "{} already exists and Scout has not read it in this turn, so nothing was written. To change part of it, read it and use edit_file. To replace all of it, read it first.",
                raw_path
            ));
        }
        let old = std::fs::read_to_string(&pb).unwrap_or_default();
        let new = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
        if old.len() > 400 && new.len() * 2 < old.len() {
            return FileStepCheck::Refuse(format!(
                "This would replace all of {} and remove most of it ({} lines would become {}). Nothing was written. To add or change part of the file, use edit_file.",
                raw_path,
                old.lines().count(),
                new.lines().count()
            ));
        }
    }
    fine(&args)
}

/// Some models write their own step format inside one value, for example a path of
/// `a.lua\n<parameter=target>\nold\n<parameter=replacement>\nnew`. Splits such a value back
/// into its parts (a part the model also sent properly is kept). True when anything changed.
fn split_leaked_parameters(args: &mut Value) -> bool {
    let Some(obj) = args.as_object_mut() else { return false };
    let mut found: Vec<(String, String, String)> = Vec::new(); // (key, kept text, rest)
    for (key, val) in obj.iter() {
        if let Some(s) = val.as_str() {
            if let Some(at) = s.find("<parameter=") {
                found.push((key.clone(), s[..at].to_string(), s[at..].to_string()));
            }
        }
    }
    if found.is_empty() {
        return false;
    }
    let clean = |v: &str| -> String {
        let mut v = v.trim_matches(|c| c == '\n' || c == '\r').to_string();
        for tail in ["</parameter>", "</function>", "</tool_call>"] {
            while let Some(i) = v.rfind(tail) {
                v.truncate(i);
                v = v.trim_end_matches(['\n', '\r']).to_string();
            }
        }
        v
    };
    for (key, kept, rest) in found {
        obj.insert(key, json!(clean(&kept)));
        for chunk in rest.split("<parameter=").filter(|c| !c.is_empty()) {
            let Some(close) = chunk.find('>') else { continue };
            let name = chunk[..close].trim().to_string();
            let value = clean(&chunk[close + 1..]);
            let empty = obj.get(&name).and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true);
            if !name.is_empty() && empty {
                obj.insert(name, json!(value));
            }
        }
    }
    true
}

/// A character no Windows file name can have (shown for the model), or `None`.
fn bad_path_char(path: &str) -> Option<String> {
    for (i, c) in path.chars().enumerate() {
        let bad = c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*') || (c == ':' && i != 1);
        if bad {
            return Some(match c {
                '\n' | '\r' => "a line break".to_string(),
                c if c.is_control() => "a control character".to_string(),
                c => format!("\"{}\"", c),
            });
        }
    }
    None
}

/// Cut a tool result that is too big, on a line break where possible, and say so.
fn cap_tool_output(out: String, cap: usize) -> String {
    if out.len() <= cap {
        return out;
    }
    let mut cut = cap;
    while !out.is_char_boundary(cut) {
        cut -= 1;
    }
    let cut = out[..cut].rfind('\n').filter(|&i| i > cap / 2).unwrap_or(cut);
    format!(
        "{}\n[Cut here to save room: {} more characters not shown. Ask for less at a time, for example a line range, a smaller folder or a narrower search.]",
        &out[..cut],
        out.len() - cut
    )
}

// ---------- Asking the user ----------

/// Ask the user before a step that could change how Scout or the server behaves. `None` means
/// go ahead; otherwise the step's error result.
fn ask_user(
    approvals: Option<&ApprovalBroker>,
    cancel: &AtomicBool,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    question: &str,
) -> Option<(String, bool, String)> {
    let Some(broker) = approvals else {
        return Some(tool_err(
            "This step needs the user's OK, which can only be given in the Scout chat panel, so it was not done. Do not try it again; tell the user what you wanted to do and why.",
        ));
    };
    let mut asked_id = String::new();
    let answer = broker.ask(cancel, |id| {
        asked_id = id.to_string();
        on_event(AgentStreamEvent {
            kind: "approval".into(),
            message: question.to_string(),
            tool: Some(id.to_string()),
            ok: None,
        });
    });
    on_event(AgentStreamEvent {
        kind: "approval_done".into(),
        message: question.to_string(),
        tool: Some(asked_id),
        ok: Some(answer == Approval::Allowed),
    });
    match answer {
        Approval::Allowed => None,
        Approval::Denied => Some((
            json!({
                "error": "Not done: you chose Deny, so Scout left it alone.",
                "next": "Do not try this step again. Carry on without it, or ask the user what they would like instead."
            })
                .to_string(),
            false,
            "The user said no".into(),
        )),
        Approval::Stopped => Some(tool_err("Stopped by the user before this step ran.")),
    }
}

// ---------- Testing in game: helpers ----------

/// Checks twice a second, for up to `seconds`, until `check` gives a value. Stop ends it early.
fn wait_until<T>(cancel: &AtomicBool, seconds: u64, mut check: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(found) = check() {
            return Some(found);
        }
        if cancel.load(Ordering::Relaxed) || std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn opt_text(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// A whole-number argument, kept between `min` and `max`; also accepts it written as text.
fn clamp_arg(args: &Value, key: &str, default: u64, min: u64, max: u64) -> u64 {
    let v = args.get(key);
    v.and_then(|v| v.as_u64())
        .or_else(|| v.and_then(|v| v.as_str()).and_then(|s| s.trim().parse().ok()))
        .unwrap_or(default)
        .clamp(min, max)
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

fn last_n(mut lines: Vec<String>, n: usize) -> Vec<String> {
    let cut = lines.len().saturating_sub(n);
    lines.drain(..cut);
    lines
}

fn lines_len(result: &Value) -> usize {
    result.get("lines").and_then(|l| l.as_array()).map(Vec::len).unwrap_or(0)
}

fn wait_summary(what: &str, wait_for: Option<&str>, found: bool, count: usize) -> String {
    match wait_for {
        Some(text) if found => format!("Saw \"{}\" in {}", printable_text(text, 40), what),
        Some(text) => format!("Did not see \"{}\" in {}", printable_text(text, 40), what),
        None => format!("Read {} ({} {})", what, count, if count == 1 { "line" } else { "lines" }),
    }
}

/// One line of at most `max` characters, for summaries and approval questions.
fn printable_text(text: &str, max: usize) -> String {
    let one: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if one.chars().count() > max {
        format!("{}…", one.chars().take(max).collect::<String>())
    } else {
        one
    }
}

// ---------- glob_files ----------

/// Does `path` (relative to the open folder, with `/`) match the glob `pattern`?
/// `*` is any run of characters inside one name, `?` is one character and `**` is any number
/// of folders. Case is ignored, as on Windows.
fn glob_match(pattern: &str, path: &str) -> bool {
    let split = |s: &str| -> Vec<Vec<char>> {
        s.replace('\\', "/")
            .to_lowercase()
            .split('/')
            .filter(|p| !p.is_empty() && *p != ".")
            .map(|p| p.chars().collect())
            .collect()
    };
    match_segments(&split(pattern), &split(path))
}

fn match_segments(pattern: &[Vec<char>], path: &[Vec<char>]) -> bool {
    match pattern.first() {
        None => path.is_empty(),
        Some(first) if first.as_slice() == ['*', '*'] => {
            (0..=path.len()).any(|skip| match_segments(&pattern[1..], &path[skip..]))
        }
        Some(first) => !path.is_empty() && match_name(first, &path[0]) && match_segments(&pattern[1..], &path[1..]),
    }
}

/// One name against one pattern part with `*` and `?`.
fn match_name(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star: Option<usize> = None;
    let mut mark = 0;
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = n;
            p += 1;
        } else if let Some(s) = star {
            p = s + 1;
            mark += 1;
            n = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

/// Folders glob_files never looks in.
fn skipped_folder(name: &str) -> bool {
    matches!(name, "node_modules" | ".git" | "target" | "dist" | "cache")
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
    // Arguments that cannot be read, or a required field under the wrong name, are an error
    // the model can correct. They never fall back to empty text, which would empty a file.
    let args = match parse_tool_args(name, raw_args) {
        Ok(a) => a,
        Err(message) => return (json!({ "error": message }).to_string(), false, format!("Could not read the arguments for {}", name)),
    };
    macro_rules! need {
        ($field:expr) => {
            match arg_str(name, &args, $field) {
                Ok(v) => v,
                Err(e) => return e,
            }
        };
    }
    let root = req.workspace_root.as_deref();

    match name {
        // ---------- Skills (Progressive Disclosure) ----------
        "load_skill" => {
            let skill_name = need!("name");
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
            let title = need!("title");
            let content = need!("content");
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
            let q = need!("query");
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
            let Some(id) = args
                .get("id")
                .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())))
            else {
                return missing_field(name, "id", &args);
            };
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
            let q = need!("query");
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
            let tok = need!("hash");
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
            let tool = need!("tool");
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
            let path = need!("path");
            let start = arg_usize(&args, "start_line");
            // An end before the start means "from the start on".
            let end = arg_usize(&args, "end_line").filter(|&e| e > 0 && e >= start.unwrap_or(1));
            let pb = match resolve_in_workspace(root, path, Access::Read) {
                Ok(p) => p,
                Err(e) => return tool_err(e),
            };
            match read_text_file(&pb) {
                Ok(txt) => {
                    // Leave room under the result cap for the note about what is shown.
                    let cap = tool_result_cap_chars(&req.provider).saturating_sub(600);
                    (render_file_view(&txt, start, end, cap), true, format!("Read {}", path))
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
            let pattern = need!("pattern").trim().replace('\\', "/");
            let pattern = pattern.trim_start_matches("./").to_string();
            if pattern.is_empty() {
                return tool_err("glob_files needs a pattern, for example '**/*.lua' or 'fxmanifest.lua'.");
            }
            let root = match resolve_in_workspace(root, ".", Access::Read) {
                Ok(p) => p,
                Err(e) => return tool_err(e),
            };
            let wild = pattern.contains(['*', '?']);
            let by_name = !pattern.contains('/');
            let plain = pattern.to_lowercase();
            const MAX_MATCHES: usize = 200;
            let mut matches = Vec::new();
            let mut more = false;
            for entry in WalkDir::new(&root)
                .max_depth(14)
                .into_iter()
                .filter_entry(|e| e.depth() == 0 || !(e.file_type().is_dir() && skipped_folder(&e.file_name().to_string_lossy())))
                .filter_map(|e| e.ok())
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let Ok(rel) = entry.path().strip_prefix(&root) else { continue };
                let rel = rel.to_string_lossy().replace('\\', "/");
                let hit = if !wild {
                    // Plain text: any path that contains it.
                    rel.to_lowercase().contains(&plain)
                } else if by_name {
                    glob_match(&pattern, &entry.file_name().to_string_lossy())
                } else {
                    glob_match(&pattern, &rel)
                };
                if hit {
                    if matches.len() >= MAX_MATCHES {
                        more = true;
                        break;
                    }
                    matches.push(rel);
                }
            }
            let count = matches.len();
            let out = if more {
                json!({ "files": matches, "note": format!("Only the first {} matches are listed. Use a narrower pattern to see the rest.", MAX_MATCHES) })
            } else {
                json!({ "files": matches })
            };
            (out.to_string(), true, format!("Found {} files matching '{}'", count, pattern))
        }
        "search_workspace" => {
            let q = need!("query");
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
            let path = need!("path");
            let target = need!("target");
            // Required as well: a missing replacement must never mean "delete the target".
            let replacement = need!("replacement");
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
            let mismatch = |message: String| {
                (json!({ "error": message }).to_string(), false, format!("Target mismatch in {}", path))
            };
            let mut updated = match apply_edit(&existing, target, replacement, file_label(path)) {
                Ok(text) => text,
                Err(message) => return mismatch(message),
            };
            if let Some(question) = protected_write_reason(root, &pb) {
                if let Some(refused) = ask_user(services.approvals.as_deref(), &services.cancel, on_event, &question) {
                    return refused;
                }
                // The file may have changed while the user decided: edit what is there now.
                updated = match read_text_file(&pb) {
                    Ok(now) => match apply_edit(&now, target, replacement, file_label(path)) {
                        Ok(text) => text,
                        Err(message) => return mismatch(message),
                    },
                    Err(e) => return tool_err(format!("{:#}", e)),
                };
            }
            let cp = match services.checkpoints.capture(&pb, "edit_file") {
                Ok(cp) => cp,
                Err(e) => return tool_err(format!("{:#}", e)),
            };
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
            let path = need!("path");
            // Required: a misnamed field ("contents") must not write an empty file.
            let content = need!("content");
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
            if let Some(question) = protected_write_reason(root, &pb) {
                if let Some(refused) = ask_user(services.approvals.as_deref(), &services.cancel, on_event, &question) {
                    return refused;
                }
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
        // ---------- Testing in game ----------
        "game_status" => {
            let status = services.hmr.status();
            let logs_dir = game_log::redm_logs_dir();
            let redm = redm_state();
            let (redm_open, joined) = (redm.open, redm.joined);
            let frozen = redm.frozen_note();
            let game_after = logs_dir
                .as_deref()
                .map(|d| game_log::read(d, None, 1).cursor)
                .unwrap_or_default();
            let next = if !status.fxserver_running {
                "The test server is not running: start it with start_server."
            } else if !status.companion_connected {
                "Live Reload is not connected yet: read_server_console with wait_for \"Live Reload connected\"."
            } else if !redm_open {
                "RedM is not open: open it with launch_redm."
            } else if frozen.is_some() {
                FROZEN_REDM_NEXT
            } else if redm.left_server {
                LEFT_SERVER_NEXT
            } else if !joined {
                "RedM is open but has not joined the server yet: read_game_log with wait_for \"connectOK\" and wait_seconds 90."
            } else {
                "Ready: reload scripts, run server commands and read both logs."
            };
            let result = json!({
                "server_running": status.fxserver_running,
                "server_address": services.hmr.running_server_address(),
                "live_reload_connected": status.companion_connected,
                "redm_open": redm_open,
                "joined_server": joined,
                "redm_frozen": frozen,
                "redm_lost_server": redm.left_note(),
                "console_after": services.hmr.last_log_seq(),
                "game_log_after": game_after,
                "next": next,
            });
            let summary = if joined {
                "Checked the game: on the server".to_string()
            } else if frozen.is_some() {
                "Checked the game: RedM looks frozen while starting".to_string()
            } else if redm.left_server {
                "Checked the game: RedM lost the server".to_string()
            } else {
                format!("Checked the game: {}", next.split(':').next().unwrap_or(next))
            };
            (result.to_string(), true, summary)
        }

        "read_server_console" => {
            let after = args.get("after").and_then(|v| v.as_u64()).unwrap_or(0);
            let wait_for = opt_text(&args, "wait_for");
            let filter = opt_text(&args, "filter");
            let max = clamp_arg(&args, "max_lines", 60, 1, 200) as usize;
            let seconds = clamp_arg(&args, "wait_seconds", 10, 1, 60);
            let hmr = &services.hmr;
            let found = match &wait_for {
                Some(text) => wait_until(&services.cancel, seconds, || {
                    hmr.logs_after(after).iter().any(|l| contains_ci(&l.message, text)).then_some(())
                })
                .is_some(),
                None => true,
            };
            let lines: Vec<String> = hmr
                .logs_after(after)
                .iter()
                .filter(|l| filter.as_deref().is_none_or(|f| contains_ci(&l.message, f)))
                .map(|l| format!("[{}] {}", l.level, l.message))
                .collect();
            let lines = last_n(lines, max);
            let result = json!({
                "lines": lines,
                "after": hmr.last_log_seq(),
                "found": wait_for.as_ref().map(|_| found),
                "note": (!found).then(|| format!("No console line contained {:?} within {} seconds.", wait_for.as_deref().unwrap_or_default(), seconds)),
            });
            (result.to_string(), true, wait_summary("the server console", wait_for.as_deref(), found, lines_len(&result)))
        }

        "read_game_log" => {
            let Some(dir) = game_log::redm_logs_dir() else {
                return tool_err("RedM has no log on this computer yet. Open it with launch_redm first.");
            };
            let after = opt_text(&args, "after");
            let wait_for = opt_text(&args, "wait_for");
            let filter = opt_text(&args, "filter");
            let max = clamp_arg(&args, "max_lines", 60, 1, 200) as usize;
            let seconds = clamp_arg(&args, "wait_seconds", 10, 1, 90);
            let mut read = game_log::read(&dir, after.as_deref(), 2000);
            let found = match &wait_for {
                Some(text) => {
                    let start = after.clone();
                    match wait_until(&services.cancel, seconds, || {
                        let r = game_log::read(&dir, start.as_deref(), 2000);
                        r.lines.iter().any(|l| contains_ci(l, text)).then_some(r)
                    }) {
                        Some(r) => {
                            read = r;
                            true
                        }
                        None => {
                            read = game_log::read(&dir, after.as_deref(), 2000);
                            false
                        }
                    }
                }
                None => true,
            };
            let lines: Vec<String> = read
                .lines
                .into_iter()
                .filter(|l| filter.as_deref().is_none_or(|f| contains_ci(l, f)))
                .collect();
            let lines = last_n(lines, max);
            let result = json!({
                "lines": lines,
                "after": read.cursor,
                "log_file": read.file,
                "found": wait_for.as_ref().map(|_| found),
                "note": (!found).then(|| {
                    let missing = format!("No game log line contained {:?} within {} seconds.", wait_for.as_deref().unwrap_or_default(), seconds);
                    match redm_state().frozen_note() {
                        Some(frozen) => format!("{missing} {frozen} {FROZEN_REDM_NEXT}"),
                        None => missing,
                    }
                }),
            });
            (result.to_string(), true, wait_summary("the game log", wait_for.as_deref(), found, lines_len(&result)))
        }

        "start_server" => {
            if read_only {
                return tool_err("Plan Mode cannot start the server.");
            }
            let Some(server_root) = req.server_root.as_deref().or(root) else {
                return tool_err("No server folder is open. Ask the user to open their server folder.");
            };
            if services.hmr.status().fxserver_running {
                return (
                    json!({ "message": "The test server is already running.", "console_after": services.hmr.last_log_seq() }).to_string(),
                    true,
                    "The server was already running".into(),
                );
            }
            if let Some(refused) = ask_user(services.approvals.as_deref(), &services.cancel, on_event, "Scout wants to start your test server.") {
                return refused;
            }
            let before = services.hmr.last_log_seq();
            if let Err(err) = services.hmr.start_fxserver(std::path::Path::new(server_root), None) {
                return tool_err(format!("Could not start the server. {err:#}"));
            }
            let hmr = &services.hmr;
            let connected = wait_until(&services.cancel, 60, || hmr.status().companion_connected.then_some(())).is_some();
            let errors: Vec<String> = hmr
                .logs_after(before)
                .iter()
                .filter(|l| l.level == "error")
                .map(|l| l.message.clone())
                .collect();
            let result = json!({
                "message": if connected { "The server is running and Live Reload is connected." } else { "The server started, but Live Reload did not connect within 60 seconds. Read the server console to see why." },
                "live_reload_connected": connected,
                "errors": last_n(errors, 20),
                "console_after": hmr.last_log_seq(),
            });
            (result.to_string(), true, if connected { "Started the server".into() } else { "Started the server; Live Reload did not connect".into() })
        }

        "launch_redm" => {
            if read_only {
                return tool_err("Plan Mode cannot open RedM.");
            }
            let restart = args.get("restart").and_then(|v| v.as_bool()).unwrap_or(false);
            let redm = redm_state();
            let frozen = redm.frozen_note();
            if redm.open && !restart {
                let message = match (redm.joined, frozen, services.hmr.running_server_address()) {
                    (true, _, _) => "RedM is already open and on the server.".to_string(),
                    (false, Some(frozen), _) => format!("{frozen} {FROZEN_REDM_NEXT}"),
                    (false, None, _) if redm.left_server => format!("{} {LEFT_SERVER_NEXT}", redm.left_note().unwrap_or_default()),
                    (false, None, Some(addr)) => format!(
                        "RedM is open but not on your server. If it is still loading, read_game_log with wait_for \"connectOK\". Otherwise ask the user to press F8 in game and type: connect {addr}, or close it and open it again with restart set to true."
                    ),
                    (false, None, None) => "RedM is open. Start the server with start_server, then ask the user to press F8 in game and type: connect 127.0.0.1:30120.".to_string(),
                };
                return (json!({ "message": message }).to_string(), true, "RedM was already open".into());
            }
            let question = match (redm.open, &frozen) {
                (true, Some(_)) => "Scout wants to close RedM and open it again. It looks frozen while starting.",
                (true, None) if redm.left_server => "Scout wants to close RedM and open it again. It lost your test server.",
                (true, None) => "Scout wants to close RedM and open it again on your test server.",
                (false, _) => "Scout wants to open RedM and join your test server.",
            };
            if let Some(refused) = ask_user(services.approvals.as_deref(), &services.cancel, on_event, question) {
                return refused;
            }
            let game_after = game_log::redm_logs_dir().map(|d| game_log::read(&d, None, 1).cursor).unwrap_or_default();
            let opened = if redm.open { services.hmr.restart_redm() } else { services.hmr.launch_redm() };
            match opened {
                Ok(message) => (
                    json!({
                        "message": message,
                        "game_log_after": game_after,
                        "next": "Wait for it to join: read_game_log with after set to game_log_after, wait_for \"connectOK\" and wait_seconds 90. Loading can take a minute or two; read again if it has not joined yet.",
                    })
                    .to_string(),
                    true,
                    if redm.open { "Restarted RedM".into() } else { "Opened RedM".into() },
                ),
                Err(err) => tool_err(format!("Could not open RedM. {err:#}")),
            }
        }

        "run_server_command" => {
            if read_only {
                return tool_err("Plan Mode cannot run server commands.");
            }
            let command = need!("command").trim().to_string();
            let line = command.lines().next().unwrap_or_default().trim().to_string();
            if line.is_empty() {
                return tool_err("command is required");
            }
            if !services.hmr.status().fxserver_running {
                return tool_err("The test server is not running. Start it with start_server first.");
            }
            if let Some(refused) = ask_user(
                services.approvals.as_deref(),
                &services.cancel,
                on_event,
                &format!("Scout wants to run this on your server console: {}", printable_text(&line, 120)),
            ) {
                return refused;
            }
            let before = services.hmr.last_log_seq();
            if let Err(err) = services.hmr.send_fxserver_command(&line) {
                return tool_err(format!("Could not run it. {err:#}"));
            }
            let wait_for = opt_text(&args, "wait_for");
            let seconds = clamp_arg(&args, "wait_seconds", 3, 1, 60);
            let hmr = &services.hmr;
            let found = match &wait_for {
                Some(text) => wait_until(&services.cancel, seconds, || {
                    hmr.logs_after(before).iter().any(|l| contains_ci(&l.message, text)).then_some(())
                })
                .is_some(),
                None => {
                    wait_until(&services.cancel, seconds.min(3), || None::<()>);
                    true
                }
            };
            let lines: Vec<String> = hmr
                .logs_after(before)
                .iter()
                .map(|l| format!("[{}] {}", l.level, l.message))
                .collect();
            let result = json!({
                "lines": last_n(lines, 80),
                "console_after": hmr.last_log_seq(),
                "found": wait_for.as_ref().map(|_| found),
            });
            (result.to_string(), true, format!("Ran `{}` on the server", printable_text(&line, 60)))
        }

        "trigger_hmr_reload" => {
            if read_only {
                return (
                    json!({ "error": "Plan Mode cannot trigger live HMR reloads." }).to_string(),
                    false,
                    "Blocked HMR in Plan Mode".into(),
                );
            }
            let res = need!("resource").trim();
            if res.is_empty() {
                return (
                    json!({ "error": "resource required" }).to_string(),
                    false,
                    "Missing resource".into(),
                );
            }
            // Reloading runs the resource's code on the live server, so the user says yes first.
            if let Some(refused) = ask_user(services.approvals.as_deref(), &services.cancel, on_event, &format!("Scout wants to reload {} on your server.", res)) {
                return refused;
            }
            let before = services.hmr.last_log_seq();
            let job = services.hmr.queue_reload(res.to_string(), Vec::new());
            if job.kind == "rejected" {
                return tool_err(
                    job.error
                        .clone()
                        .unwrap_or_else(|| format!("{} is not a valid resource name.", res)),
                );
            }
            // Wait for the server's answer, so the model knows whether the script really started.
            let hmr = &services.hmr;
            let reported = format!("reloaded {}", res.to_lowercase());
            let answer = wait_until(&services.cancel, 15, || {
                hmr.logs_after(before)
                    .into_iter()
                    .find(|l| l.message.to_lowercase().starts_with(&reported))
                    .map(|l| l.message)
            });
            let errors: Vec<String> = hmr
                .logs_after(before)
                .into_iter()
                .filter(|l| l.level == "error" || contains_ci(&l.message, "script error"))
                .map(|l| l.message)
                .collect();
            let problem = answer.as_deref().is_some_and(|a| a.contains(", but ")) || !errors.is_empty();
            let result = json!({
                "job": job,
                "server_said": answer.clone().unwrap_or_else(|| "No answer from the server within 15 seconds. Read the server console to see what happened.".into()),
                "errors": last_n(errors, 20),
                "console_after": hmr.last_log_seq(),
            });
            let summary = match (&answer, problem) {
                (Some(_), false) => format!("Reloaded {} in game", res),
                (Some(_), true) => format!("Reloaded {}, with errors", res),
                (None, _) => format!("Asked the server to reload {}", res),
            };
            (result.to_string(), !problem, summary)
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
            let task = need!("task");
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
                run_id: None,
                origin: None,
                full_file: None,
                server_root: req.server_root.clone(),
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
            "Read a text file from disk. A big file is cut on a line boundary with a note saying which lines are shown. Pass start_line (and optionally end_line) to read numbered lines from there.",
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
            "Find files by glob pattern, on paths relative to the open folder with '/'. '*' is any characters within one name, '?' is one character, '**' is any number of folders. A pattern without '/' matches file names anywhere (e.g. '*.lua', 'fxmanifest.lua'); with '/' it matches the whole path (e.g. '**/server/*.lua'). Plain text without wildcards finds paths that contain it.",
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
            "Change part of an existing file: `target` is text copied exactly from the file (read it first), `replacement` is what goes there instead. `target` must match exactly one place (add surrounding lines if it appears more than once). To ADD new lines, use the line they go after as `target` and put that same line first in `replacement`, followed by the new lines; for the end of the file, use its last line. Keeps an undo copy and checks the Lua syntax of the result.",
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
            "Reload one script (resource) on the user's running test server so saved changes show in game. The user is asked to allow it first. Only tell the user a script was reloaded after this step succeeded.",
            json!({
                "type": "object",
                "properties": { "resource": { "type": "string" } },
                "required": ["resource"]
            }),
        ));
        specs.push((
            "start_server",
            "Start the user's test server (FXServer) from the open server folder, with Live Reload. The user is asked to allow it first. Waits until Live Reload connects.",
            json!({ "type": "object", "properties": {} }),
        ));
        specs.push((
            "launch_redm",
            "Open RedM on this computer. If the test server is running, RedM joins it by itself once the game has loaded (about a minute or two): then use read_game_log with wait_for \"connectOK\" and wait_seconds 90. Set restart to true to close a RedM that is open but frozen or not on the server, and open it again. The user is asked to allow it first.",
            json!({
                "type": "object",
                "properties": {
                    "restart": { "type": "boolean", "description": "Close RedM first if it is open, then open it again. Default false." }
                }
            }),
        ));
        specs.push((
            "run_server_command",
            "Run one console command on the test server, such as a command your script registered with RegisterCommand(..., true), or `ensure my_script`. The user is asked to allow it first. Returns the console lines printed after it; pass `wait_for` to wait for a specific line.",
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "wait_for": { "type": "string", "description": "Wait until a console line containing this text appears." },
                    "wait_seconds": { "type": "integer", "description": "1 to 60. Default 3." }
                },
                "required": ["command"]
            }),
        ));
    }

    // Seeing the game: allowed in every mode, they change nothing.
    specs.push((
        "game_status",
        "Check whether the test server is running, Live Reload is connected, RedM is open and has joined the server. Also returns the `after` cursors for read_server_console and read_game_log. Call this first when you want to test a script in game.",
        json!({ "type": "object", "properties": {} }),
    ));
    specs.push((
        "read_server_console",
        "Read the test server's console: server script print output, SCRIPT ERROR lines, resources starting, and Live Reload messages. Pass `after` (from game_status or an earlier read) to see only new lines. Pass `wait_for` with text to wait up to `wait_seconds` (max 60) until a line containing it appears.",
        json!({
            "type": "object",
            "properties": {
                "after": { "type": "integer", "description": "Only lines after this cursor." },
                "wait_for": { "type": "string", "description": "Wait until a line containing this text appears." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for `wait_for`, 1 to 60. Default 10." },
                "filter": { "type": "string", "description": "Only return lines containing this text." },
                "max_lines": { "type": "integer", "description": "Default 60, at most 200." }
            }
        }),
    ));
    specs.push((
        "read_game_log",
        "Read RedM's own log on this computer: what client scripts print in game, client SCRIPT ERROR lines, and connection progress. This is how you check that client code really ran in game: add a print to the script, reload it, then read this. Pass `after` to see only new lines and `wait_for` to wait for a line.",
        json!({
            "type": "object",
            "properties": {
                "after": { "type": "string", "description": "Only lines after this cursor." },
                "wait_for": { "type": "string", "description": "Wait until a line containing this text appears." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for `wait_for`, 1 to 90. Default 10." },
                "filter": { "type": "string", "description": "Only return lines containing this text." },
                "max_lines": { "type": "integer", "description": "Default 60, at most 200." }
            }
        }),
    ));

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
mod game_tool_tests {
    use super::*;
    use std::sync::Mutex;

    fn failure(status: u16) -> ProviderHttpError {
        ProviderHttpError { status, message: format!("failed ({status})") }
    }

    #[test]
    fn a_dropped_connection_is_tried_again_and_the_user_is_told() {
        let cancel = AtomicBool::new(false);
        let notices = Mutex::new(Vec::new());
        let on_event = |e: AgentStreamEvent| notices.lock().unwrap().push(e.message);
        let mut calls = 0;
        let started = std::time::Instant::now();
        let result = call_with_retries(&cancel, "openrouter", &on_event, || {
            calls += 1;
            if calls == 1 { Err(failure(0)) } else { Ok(json!({ "ok": true })) }
        });
        assert!(result.is_ok());
        assert_eq!(calls, 2);
        assert!(started.elapsed() >= Duration::from_secs(RETRY_WAITS_SECS[0]));
        assert_eq!(
            notices.lock().unwrap().as_slice(),
            ["Lost the connection to OpenRouter. Trying again in 2 s (1 of 3)…"]
        );
    }

    #[test]
    fn a_rejected_request_is_not_tried_again() {
        let cancel = AtomicBool::new(false);
        let on_event = |_: AgentStreamEvent| {};
        for status in [400, 401, 403, 404, 413] {
            let mut calls = 0;
            let result = call_with_retries(&cancel, "anthropic", &on_event, || {
                calls += 1;
                Err::<Value, _>(failure(status))
            });
            assert_eq!(result.err().map(|e| e.status), Some(status));
            assert_eq!(calls, 1, "{status} must fail at once");
        }
    }

    #[test]
    fn stop_ends_the_wait_without_another_try() {
        let cancel = AtomicBool::new(true);
        let on_event = |_: AgentStreamEvent| {};
        let mut calls = 0;
        let result = call_with_retries(&cancel, "openai", &on_event, || {
            calls += 1;
            Err::<Value, _>(failure(503))
        });
        assert!(result.is_err());
        assert_eq!(calls, 1);
    }

    #[test]
    fn busy_and_failing_providers_count_as_passing() {
        for status in [0, 408, 429, 500, 502, 503, 504, 529] {
            assert!(is_passing_failure(&failure(status)), "{status}");
        }
        assert_eq!(retry_notice("openrouter", &failure(429), 5, 2), "OpenRouter is busy. Trying again in 5 s (2 of 3)…");
    }

    #[test]
    fn plan_mode_can_look_at_the_game_but_not_act_on_it() {
        let names = |read_only| -> Vec<&'static str> { tool_specs(read_only, false).into_iter().map(|(n, _, _)| n).collect() };
        let plan = names(true);
        for look in ["game_status", "read_server_console", "read_game_log"] {
            assert!(plan.contains(&look), "{look} missing in Plan mode");
        }
        for act in ["start_server", "launch_redm", "run_server_command", "trigger_hmr_reload"] {
            assert!(!plan.contains(&act), "{act} must not be offered in Plan mode");
        }
        let build = names(false);
        for tool in ["game_status", "read_server_console", "read_game_log", "start_server", "launch_redm", "run_server_command"] {
            assert!(build.contains(&tool), "{tool} missing in Build mode");
        }
    }

    #[test]
    fn build_mode_has_room_to_test_in_game() {
        assert_eq!(step_budget(false, Some("build")), 30);
        assert_eq!(step_budget(false, None), 30);
        assert_eq!(step_budget(false, Some("plan")), 12);
        assert_eq!(step_budget(true, Some("build")), 5);
    }

    #[test]
    fn game_tool_arguments_are_kept_in_range() {
        let args = json!({ "wait_seconds": "500", "max_lines": 0 });
        assert_eq!(clamp_arg(&args, "wait_seconds", 10, 1, 60), 60);
        assert_eq!(clamp_arg(&args, "max_lines", 60, 1, 200), 1);
        assert_eq!(clamp_arg(&args, "missing", 7, 1, 60), 7);
        assert_eq!(last_n(vec!["a".into(), "b".into(), "c".into()], 2), vec!["b", "c"]);
        assert!(contains_ci("[Scout-Lantern] horse=TRUE", "horse=true"));
        // Stop ends a wait at once.
        let cancel = AtomicBool::new(true);
        assert_eq!(wait_until(&cancel, 60, || None::<()>), None);
        assert_eq!(wait_summary("the game log", Some("connectOK"), false, 0), "Did not see \"connectOK\" in the game log");
    }
}

#[cfg(test)]
mod local_http_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    /// Read a whole test request (its body is always `{}`).
    fn read_request(s: &mut TcpStream) {
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        while !got.ends_with(b"{}") {
            match s.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
    }

    #[test]
    fn only_this_computer_counts_as_local() {
        let t = local_http_target("http://127.0.0.1:8085/v1/chat/completions").unwrap();
        assert_eq!((t.host.as_str(), t.port, t.path.as_str()), ("127.0.0.1", 8085, "/v1/chat/completions"));
        assert!(local_http_target("http://localhost:11434/v1/chat/completions").is_some());
        assert!(local_http_target("https://127.0.0.1:8085/v1").is_none());
        assert!(local_http_target("http://api.example.com/v1").is_none());
        assert!(local_http_target("http://127.0.0.1.example.com:80/v1").is_none());
    }

    #[test]
    fn chunked_replies_are_decoded() {
        let body = b"7\r\n{\"a\":1}\r\n0\r\n\r\n";
        assert_eq!(decode_chunked(body).unwrap(), b"{\"a\":1}");
        assert!(http_reply_complete(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"));
        assert!(!http_reply_complete(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nok"));
        assert!(decode_chunked(b"zz\r\n").is_none());
    }

    #[test]
    fn a_normal_reply_is_read() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            read_request(&mut s);
            let body = r#"{"choices":[{"message":{"content":"ok"}}]}"#;
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", body.len(), body);
        });
        let target = local_http_target(&format!("http://127.0.0.1:{port}/v1/chat/completions")).unwrap();
        let cancel = AtomicBool::new(false);
        let v = post_local_cancellable(&target, "slm", None, &json!({}), &cancel).unwrap();
        assert_eq!(v.pointer("/choices/0/message/content").and_then(|c| c.as_str()), Some("ok"));
    }

    #[test]
    fn stop_closes_the_connection_while_the_model_is_still_writing() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (closed_tx, closed_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            read_request(&mut s);
            let mut buf = [0u8; 64];
            // Never answer; report when the client hangs up.
            let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
            let closed = matches!(s.read(&mut buf), Ok(0) | Err(_));
            let _ = closed_tx.send(closed);
        });
        let target = local_http_target(&format!("http://127.0.0.1:{port}/v1/chat/completions")).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            c2.store(true, Ordering::Relaxed);
        });
        let started = std::time::Instant::now();
        let err = post_local_cancellable(&target, "slm", None, &json!({}), &cancel).unwrap_err();
        assert_eq!(err, "Stopped.");
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(closed_rx.recv_timeout(Duration::from_secs(5)).unwrap(), "the model's server saw the connection close");
    }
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
            undone: false,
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

#[cfg(test)]
mod tool_args_tests {
    use super::*;

    #[test]
    fn arguments_must_be_a_json_object() {
        assert_eq!(parse_tool_args("read_file", r#"{"path":"a.lua"}"#).unwrap()["path"], "a.lua");
        // Surrounding whitespace and an object wrapped in a JSON string are fine.
        assert_eq!(parse_tool_args("read_file", "  {\"path\":\"a.lua\"}\n").unwrap()["path"], "a.lua");
        let wrapped = serde_json::to_string(r#"{"path":"b.lua"}"#).unwrap();
        assert_eq!(parse_tool_args("read_file", &wrapped).unwrap()["path"], "b.lua");
        // Nothing at all means no arguments.
        assert_eq!(parse_tool_args("list_directory", "").unwrap(), json!({}));
    }

    #[test]
    fn broken_arguments_are_an_error_that_quotes_the_problem() {
        let err = parse_tool_args("write_file", r#"{"path":"a.lua","content":"x"#).unwrap_err();
        assert!(err.starts_with("Could not read the arguments for write_file"), "{err}");
        assert!(err.contains("EOF") || err.contains("line"), "the parse error is quoted: {err}");
        assert!(err.contains("\"path\"") && err.contains("\"content\""), "it shows the fields: {err}");
        assert!(parse_tool_args("write_file", "[1,2]").is_err());
        assert!(parse_tool_args("write_file", "\"not json\"").is_err());
    }

    #[test]
    fn a_misnamed_field_is_an_error_not_empty_text() {
        let args = parse_tool_args("write_file", r#"{"path":"a.lua","contents":"print(1)"}"#).unwrap();
        let (out, ok, _) = arg_str("write_file", &args, "content").unwrap_err();
        assert!(!ok);
        assert!(out.contains("\\\"content\\\"") && out.contains("contents"), "{out}");
        assert!(out.contains("Required fields: path, content") || out.contains("Required fields: content, path"), "{out}");

        let args = parse_tool_args("edit_file", r#"{"path":"a.lua","target":"x","new_text":"y"}"#).unwrap();
        assert!(arg_str("edit_file", &args, "replacement").is_err(), "no replacement must never mean delete");
        // An empty replacement given on purpose is allowed.
        let args = parse_tool_args("edit_file", r#"{"path":"a.lua","target":"x","replacement":""}"#).unwrap();
        assert_eq!(arg_str("edit_file", &args, "replacement").unwrap(), "");
    }

    #[test]
    fn line_numbers_may_come_as_text() {
        let args = json!({ "start_line": "12", "end_line": 20 });
        assert_eq!(arg_usize(&args, "start_line"), Some(12));
        assert_eq!(arg_usize(&args, "end_line"), Some(20));
        assert_eq!(arg_usize(&args, "missing"), None);
    }
}

#[cfg(test)]
mod loose_edit_tests {
    use super::*;

    const FILE: &str = "RegisterNetEvent('x', function()\n    local src = source\n    print(src)\nend)\n\nprint('loaded')\n";

    #[test]
    fn different_indentation_still_matches_one_place() {
        let out = apply_edit(FILE, "local src = source\nprint(src)", "local src = source\n    print('hi', src)", "main.lua").unwrap();
        assert!(out.contains("print('hi', src)"), "{out}");
        assert!(!out.contains("    print(src)\n"), "{out}");
        assert!(out.ends_with("print('loaded')\n"), "{out}");
    }

    #[test]
    fn copied_line_numbers_are_ignored() {
        let out = apply_edit(FILE, "6: print('loaded')", "6: print('loaded')\n7: print('more')", "main.lua").unwrap();
        assert!(out.ends_with("print('loaded')\nprint('more')\n"), "{out}");
    }

    #[test]
    fn a_miss_shows_the_closest_lines_and_the_last_line() {
        let err = apply_edit(FILE, "print(source)", "x", "main.lua").unwrap_err();
        assert!(err.contains("closest lines"), "{err}");
        assert!(err.contains("print(src)"), "{err}");
        assert!(err.contains("The last line is:\n```\nprint('loaded')"), "{err}");
    }

    #[test]
    fn a_step_written_in_the_wrong_format_is_split_back_into_its_values() {
        let mut args = json!({
            "path": "resources/a.lua\n<parameter=target>\nPrice = 25\n<parameter=replacement>\nPrice = 40\n</parameter>",
            "target": "",
            "replacement": ""
        });
        assert!(split_leaked_parameters(&mut args));
        assert_eq!(args["path"], "resources/a.lua");
        assert_eq!(args["target"], "Price = 25");
        assert_eq!(args["replacement"], "Price = 40");

        // A value the model also sent properly is kept.
        let mut args = json!({ "path": "a.lua\n<parameter=content>\nshort", "content": "the real one" });
        assert!(split_leaked_parameters(&mut args));
        assert_eq!(args["content"], "the real one");

        let mut fine = json!({ "path": "a.lua", "content": "x < y" });
        assert!(!split_leaked_parameters(&mut fine));
    }

    #[test]
    fn a_path_with_characters_no_file_can_have_is_refused() {
        assert_eq!(bad_path_char("resources/[local]/a/server/main.lua"), None);
        assert_eq!(bad_path_char("C:\\server\\resources\\a.lua"), None);
        assert_eq!(bad_path_char("a.lua\n<parameter=content>").as_deref(), Some("a line break"));
        assert_eq!(bad_path_char("a<b.lua").as_deref(), Some("\"<\""));
        assert_eq!(bad_path_char("res/a:b.lua").as_deref(), Some("\":\""));
    }

    #[test]
    fn a_broken_step_from_the_model_server_is_recognised() {
        assert!(is_broken_step_error(
            "The model answered with an error (500): Failed to parse tool call arguments as JSON: [json.exception.parse_error.101] parse error at line 1"
        ));
        assert!(!is_broken_step_error("The model answered with an error (400): the request exceeds the available context size"));
        assert!(!is_broken_step_error("Could not reach the model on this PC."));
    }

    #[test]
    fn a_loose_match_in_two_places_is_not_guessed() {
        let text = "  a()\nb()\n a()\nb()\n";
        assert!(apply_edit(text, "a()\nb()", "c()", "f.lua").is_err());
    }
}

#[cfg(test)]
mod file_step_tests {
    use super::*;
    use std::collections::HashSet;
    use std::fs;

    fn server() -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("scout_file_step_{}_{}", std::process::id(), stamp));
        let saloon = root.join("resources").join("[local]").join("saloon");
        fs::create_dir_all(saloon.join("server")).unwrap();
        fs::write(saloon.join("fxmanifest.lua"), "fx_version 'cerulean'\n").unwrap();
        let body: String = (1..=40).map(|i| format!("print('line {i} of the saloon script')\n")).collect();
        fs::write(saloon.join("server").join("main.lua"), body).unwrap();
        root
    }

    fn args(path: &str, content: Option<&str>) -> String {
        match content {
            Some(c) => json!({ "path": path, "content": c }).to_string(),
            None => json!({ "path": path }).to_string(),
        }
    }

    #[test]
    fn a_dropped_category_folder_is_read_from_the_real_file() {
        let root = server();
        let r = root.to_string_lossy().to_string();
        match check_file_step("read_file", &args("resources/saloon/server/main.lua", None), Some(&r), &HashSet::new()) {
            FileStepCheck::UsePath { args, message } => {
                assert!(args.contains("[local]/saloon/server/main.lua"), "{args}");
                assert!(message.contains("does not exist"), "{message}");
            }
            _ => panic!("expected the real path"),
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn write_file_never_makes_a_stray_copy_of_a_script() {
        let root = server();
        let r = root.to_string_lossy().to_string();
        let known = HashSet::new();
        // The same file under the wrong folder.
        assert!(matches!(
            check_file_step("write_file", &args("resources/saloon/server/main.lua", Some("print(1)")), Some(&r), &known),
            FileStepCheck::Refuse(m) if m.contains("resources/[local]/saloon/server/main.lua")
        ));
        // A new file inside the script, under the wrong folder.
        assert!(matches!(
            check_file_step("write_file", &args("resources/saloon/client/new.lua", Some("print(1)")), Some(&r), &known),
            FileStepCheck::Refuse(m) if m.contains("resources/[local]/saloon/client/new.lua")
        ));
        // A new script for real is fine.
        assert!(matches!(
            check_file_step("write_file", &args("resources/[local]/camp/client/main.lua", Some("print(1)")), Some(&r), &known),
            FileStepCheck::Fine
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn write_file_does_not_wipe_a_file_it_has_not_read() {
        let root = server();
        let r = root.to_string_lossy().to_string();
        let path = "resources/[local]/saloon/server/main.lua";
        let mut known = HashSet::new();
        // Not read in this turn: refused.
        assert!(matches!(
            check_file_step("write_file", &args(path, Some("print('only this')")), Some(&r), &known),
            FileStepCheck::Refuse(m) if m.contains("has not read it")
        ));
        // Read, but the new text would drop most of the file: refused.
        known.insert(resolve_in_workspace(Some(&r), path, Access::Read).unwrap());
        assert!(matches!(
            check_file_step("write_file", &args(path, Some("print('only this')")), Some(&r), &known),
            FileStepCheck::Refuse(m) if m.contains("remove most of it")
        ));
        // Read, and written back in full with a change: fine.
        let full = fs::read_to_string(root.join("resources/[local]/saloon/server/main.lua")).unwrap() + "print('new')\n";
        assert!(matches!(check_file_step("write_file", &args(path, Some(&full)), Some(&r), &known), FileStepCheck::Fine));
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod file_view_tests {
    use super::*;

    fn numbered(n: usize) -> String {
        (1..=n).map(|i| format!("line {i}\n")).collect()
    }

    #[test]
    fn a_small_file_comes_back_whole_and_unmarked() {
        let text = numbered(5);
        assert_eq!(render_file_view(&text, None, None, 10_000), text);
    }

    #[test]
    fn a_cut_view_says_which_lines_it_shows() {
        let text = numbered(1_000);
        let view = render_file_view(&text, None, None, 2_000);
        assert!(view.len() < 2_300);
        assert!(view.starts_with("1: line 1\n"));
        let marker = view.lines().find(|l| l.starts_with("[Showing lines 1–")).expect("marker");
        assert!(marker.ends_with("of 1000. Use read_file with start_line/end_line for the rest.]"), "{marker}");
        // Cut on a line boundary: every numbered row is complete.
        for row in view.lines().filter(|l| !l.starts_with('[')) {
            let (n, rest) = row.split_once(": ").unwrap();
            assert_eq!(rest, format!("line {n}"));
        }
    }

    #[test]
    fn start_line_alone_reads_from_there() {
        let text = numbered(50);
        let view = render_file_view(&text, Some(40), None, 10_000);
        assert!(view.starts_with("40: line 40\n"), "{view}");
        assert!(view.contains("50: line 50\n"));
        assert!(view.contains("[Showing lines 40–50 of 50."));
        let view = render_file_view(&text, Some(3), Some(4), 10_000);
        assert!(view.starts_with("3: line 3\n4: line 4\n[Showing lines 3–4 of 50."), "{view}");
        assert!(render_file_view(&text, Some(80), None, 10_000).contains("has 50 lines"));
    }

    #[test]
    fn line_endings_and_a_byte_order_mark_are_mentioned_in_a_numbered_view() {
        let text = format!("\u{feff}{}", numbered(30).replace('\n', "\r\n"));
        let view = render_file_view(&text, Some(2), Some(3), 10_000);
        assert!(view.starts_with("2: line 2\n3: line 3\n"), "{view:?}");
        assert!(view.contains("Windows line endings (CRLF)"));
        assert!(view.contains("byte order mark"));
    }
}

#[cfg(test)]
mod edit_tests {
    use super::*;

    #[test]
    fn an_exact_single_match_is_replaced() {
        assert_eq!(apply_edit("a\nb\nc\n", "b\n", "B\n", "x.lua").unwrap(), "a\nB\nc\n");
    }

    #[test]
    fn a_target_that_matches_twice_is_refused_with_the_count() {
        let err = apply_edit("x = 1\nx = 1\nx = 1\n", "x = 1", "x = 2", "x.lua").unwrap_err();
        assert!(err.contains("3 times") && err.contains("x.lua"), "{err}");
    }

    #[test]
    fn multi_line_targets_match_a_crlf_file_and_keep_its_endings() {
        let file = "local a = 1\r\nlocal b = 2\r\nlocal c = 3\r\n";
        let out = apply_edit(file, "local a = 1\nlocal b = 2\n", "local a = 10\nlocal b = 20\n", "x.lua").unwrap();
        assert_eq!(out, "local a = 10\r\nlocal b = 20\r\nlocal c = 3\r\n");
    }

    #[test]
    fn a_byte_order_mark_is_kept() {
        let file = "\u{feff}if x then\r\n  y()\r\nend\r\n";
        let out = apply_edit(file, "if x then\n  y()\n", "if x then\n  z()\n", "x.lua").unwrap();
        assert_eq!(out, "\u{feff}if x then\r\n  z()\r\nend\r\n");
    }

    #[test]
    fn a_single_line_edit_in_a_crlf_file_gets_crlf_breaks() {
        let file = "a\r\nb\r\n";
        assert_eq!(apply_edit(file, "b", "b\nc", "x.lua").unwrap(), "a\r\nb\r\nc\r\n");
    }

    #[test]
    fn missing_text_says_so() {
        let err = apply_edit("a\r\nb\r\n", "nope", "x", "x.lua").unwrap_err();
        assert!(err.starts_with("Could not find the text to replace in x.lua"), "{err}");
        // Twice after normalising line endings counts as twice.
        let err = apply_edit("a\r\nb\r\nx\r\na\r\nb\r\n", "a\nb", "z", "x.lua").unwrap_err();
        assert!(err.contains("2 times"), "{err}");
    }

    #[test]
    fn an_identical_edit_is_blocked_after_the_first_time_it_applied() {
        let mut guard = RepeatGuard::default();
        let args = r#"{"path":"a.lua","target":"x","replacement":"xx"}"#;
        assert!(guard.check("edit_file", args).is_none());
        guard.applied("edit_file", args);
        let (out, ok, _) = guard.check("edit_file", args).expect("second identical edit is refused");
        assert!(!ok && out.contains("already applied"), "{out}");

        // A different change to the same file in between makes it a fresh change again.
        let other = r#"{"path":"a.lua","target":"xx","replacement":"x"}"#;
        assert!(guard.check("edit_file", other).is_none());
        guard.applied("edit_file", other);
        assert!(guard.check("edit_file", args).is_none());
    }

    #[test]
    fn a_failed_edit_may_be_retried_but_not_forever() {
        let mut guard = RepeatGuard::default();
        let args = r#"{"path":"a.lua","target":"nope","replacement":"x"}"#;
        assert!(guard.check("edit_file", args).is_none());
        assert!(guard.check("edit_file", args).is_none());
        assert!(guard.check("edit_file", args).is_some(), "the third identical try is stopped");
        let read = r#"{"path":"a.lua"}"#;
        assert!(guard.check("read_file", read).is_none());
    }

    #[test]
    fn big_tool_results_are_cut_with_a_note() {
        let out = "row\n".repeat(10_000);
        let capped = cap_tool_output(out.clone(), 1_000);
        assert!(capped.len() < 1_300);
        assert!(capped.contains("[Cut here to save room"));
        assert_eq!(cap_tool_output("short".into(), 1_000), "short");
    }
}

#[cfg(test)]
mod glob_tests {
    use super::*;

    #[test]
    fn star_stays_inside_one_name() {
        assert!(glob_match("*.lua", "main.lua"));
        assert!(!glob_match("*.lua", "client/main.lua"));
        assert!(glob_match("client/*.lua", "client/main.lua"));
        assert!(!glob_match("client/*.lua", "client/sub/main.lua"));
        assert!(!glob_match("*.lua", "main.luac"));
    }

    #[test]
    fn double_star_spans_folders() {
        assert!(glob_match("**/*.lua", "main.lua"));
        assert!(glob_match("**/*.lua", "a/b/c/main.lua"));
        assert!(glob_match("**/server/*.lua", "res/bcc-stables/server/main.lua"));
        assert!(!glob_match("**/server/*.lua", "res/bcc-stables/client/main.lua"));
        assert!(glob_match("res/**", "res/x/y.sql"));
        assert!(glob_match("res/**/y.sql", "res/y.sql"));
    }

    #[test]
    fn question_mark_is_one_character_and_case_is_ignored() {
        assert!(glob_match("v?.lua", "v1.lua"));
        assert!(!glob_match("v?.lua", "v10.lua"));
        assert!(glob_match("FXMANIFEST.LUA", "fxmanifest.lua"));
        assert!(glob_match("Client\\*.lua", "client/a.lua"));
        assert!(glob_match("./client/*.lua", "client/a.lua"));
    }
}

#[cfg(test)]
mod approval_tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn without_the_panel_a_step_that_needs_an_ok_is_refused() {
        let cancel = AtomicBool::new(false);
        let (out, ok, _) = ask_user(None, &cancel, &|_| {}, "Scout wants to reload x on your server.").unwrap();
        assert!(!ok && out.contains("OK"), "{out}");
    }

    fn ask_with(allow: bool) -> (Option<(String, bool, String)>, Vec<AgentStreamEvent>) {
        let broker = Arc::new(ApprovalBroker::new());
        let cancel = AtomicBool::new(false);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let b2 = broker.clone();
        let s2 = seen.clone();
        let on_event = move |ev: AgentStreamEvent| {
            if ev.kind == "approval" {
                let id = ev.tool.clone().unwrap();
                let b3 = b2.clone();
                std::thread::spawn(move || b3.answer(&id, allow));
            }
            s2.lock().unwrap().push(ev);
        };
        let out = ask_user(Some(&broker), &cancel, &on_event, "Scout wants to reload bcc-stables on your server.");
        let events = seen.lock().unwrap().clone();
        (out, events)
    }

    #[test]
    fn allow_lets_the_step_run_and_deny_tells_the_model() {
        let (out, events) = ask_with(true);
        assert!(out.is_none());
        assert_eq!(events[0].kind, "approval");
        assert_eq!(events[0].message, "Scout wants to reload bcc-stables on your server.");
        assert_eq!((events[1].kind.as_str(), events[1].ok), ("approval_done", Some(true)));

        let (out, _) = ask_with(false);
        let (text, ok, summary) = out.unwrap();
        assert!(!ok && text.contains("you chose Deny") && summary == "The user said no", "{text}");
    }
}
