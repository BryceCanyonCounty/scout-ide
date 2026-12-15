pub mod answer_check;
mod action;
mod routing;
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
use crate::harness::answer_check::{AnswerReview, Reviewed};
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
    is_non_utf8_file, read_dir_tree, read_text_file, search_in_workspace,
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
5. Always enforce `rdr3_warning` + `lua54 'yes'`, server-authoritative `RegisterNetEvent` validation, parameterized `oxmysql` `?` queries, 0.00ms adaptive `Wait(sleep)` loops, the invisible-ped fix after `CreatePed` (`_SET_RANDOM_OUTFIT_VARIATION`; look its hash up), and full `onResourceStop` cleanup for zero-relog HMR.
5b. In multiplayer the server's clock and weather overwrite local changes: set the time with `_NETWORK_CLOCK_TIME_OVERRIDE` (`0x669E223E64B1903C`, clear it with `NETWORK_CLEAR_CLOCK_TIME_OVERRIDE` on stop), not `SetClockTime`.
6. For large multi-resource server audits, delegate read-only reconnaissance via `spawn_subagent` to keep the main context clean.
7. Keep answers concise, clear, and actionable.
8. Only say you changed, reloaded, ran, tested or verified something when a step in this turn actually did it and succeeded. If a step failed, say so plainly.
9. Test in game yourself. When the user asks you to test, try or prove a script in game, do the whole loop: `game_status`; `start_server` and `launch_redm` if they are not running (then wait for "connectOK" with `read_game_log`); `trigger_hmr_reload` after saving changes; set the script off (for a command it registered with `RegisterCommand(name, fn, true)`, use `run_server_command`); then read what happened with `read_server_console` (server side) and `read_game_log` (client side), passing the `after` cursors you got before. Have the script print a short line such as `print('[my_script] spawned horse=' .. tostring(DoesEntityExist(horse)))` so you can read the result back. On SCRIPT ERROR, fix it and run the loop again. A test passed only when you have read the expected line."#;

/// The built-in model's instructions. It is a small model: a long list of rules makes it act on
/// the rules instead of the user's message (a hash written here was once its whole answer), so
/// this says only how to reply. No native hash may appear in it.
const SCOUT_SLM_SYSTEM_PROMPT: &str = r#"You are Scout, the RedM (RDR3) and Cfx.re scripting assistant inside Scout IDE.

How to reply:
1. Read the User Request and answer THAT. If it is a question, answer it in plain words with a short Lua example. Do not answer about anything the user did not ask.
2. Use a tool only when you need something you do not have: `redlookup_search` to find natives by word (for example "train"), `read_file` to see a file, `edit_file` to change one, `memory_search` to recall what was saved about this server. Follow the relevant load order, read related settings and verify a proposed change with `check_action` where available. Use `discover_tools` for additional capabilities. Stop when the requested result is known or no progress is possible. Never repeat a failed change without checking the source.
3. Only write a native hash (`0x...`) that appears in a RedLookup result or native list in this chat. If no native does what the user wants, say so plainly and suggest the closest working approach.
4. Only change files when the user asks you to build or fix something. Only say you changed or tested something when a step in this turn did it and succeeded.
5. When you write a new script: `fxmanifest.lua` needs `game 'rdr3'`, the `rdr3_warning` line and `lua54 'yes'`; check on the server what a player asks for; clean up in `onResourceStop`. For a framework in the skills list, call `load_skill` before writing its code.
6. Call `memory_save` when the user tells you a lasting convention or preference for this server, or asks you to remember something. Do not save your own guesses.
7. Keep answers short and concrete."#;

/// Added to the built-in model's instructions when the conversation is about testing in game.
const SCOUT_SLM_GAME_NOTE: &str = "Testing in game: call `game_status` first; use `start_server` and `launch_redm` if they are not running; after saving changes call `trigger_hmr_reload`; then read your script's print lines with `read_server_console` (server side) and `read_game_log` (client side). A test passed only when you have read the line you expected.\n\n";

/// How many natives matching the request go to the model with it.
const NATIVE_HINTS: usize = 24;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMessage {
    pub role: String, // "user" | "assistant" | "system"
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentToolTrace {
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub observation:Option<Value>,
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
    #[serde(default)] pub action_plan: Option<action::ActionPlan>,
    #[serde(default)] pub tool_scope:Option<String>,
    #[serde(default)] pub seed:Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTurnResponse {
    pub reply: String,
    /// Optional explanation. Keep it out of subsequent context and the record
    /// of what changed. Only the final file overlay can establish that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_notes: Option<String>,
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

mod proposal;
pub use proposal::Proposal;

pub struct HarnessServices {
    pub local_model: Option<Arc<crate::slm::SlmManager>>,
    pub proposal: Option<Proposal>,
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
        model_notes: None,
        provider_used,
    }
}

/// Just the file name, for messages people read.
fn file_label(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The timeline preview truncates raw tool arguments. Preserve the bounded
/// inputs of an actual simulator run so reviewers can see which cases ran.
fn record_observation(name: &str, request: &str, out: &str) -> Option<Value> {
    if name != "check_action" {
        return None;
    }
    let mut observation = serde_json::from_str::<Value>(out).ok()?;
    observation.get("loaded")?;
    let request = serde_json::from_str::<Value>(request).ok()?;
    let args = match &request["args"] {
        Value::String(s) => serde_json::from_str::<Vec<Value>>(s).ok()?,
        Value::Array(items) => items.clone(),
        Value::Null => Vec::new(),
        _ => return None,
    };
    observation["inputs"] = Value::Array(args);
    Some(observation)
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
    if req.chat_only() {
        return "You are Scout, a RedM coding assistant. Use only this chat. You cannot inspect a project, run a tool or change a file. Ask for any missing information before assuming what is installed.".into();
    }
    let slm = is_builtin_model(req);
    let mut sys = String::from(if slm { SCOUT_SLM_SYSTEM_PROMPT } else { SCOUT_SYSTEM_PROMPT });
    sys.push_str("\n\n");
    if services.proposal.is_some() && req.execution_mode.as_deref() == Some("auto") {
        sys.push_str("Auto mode stages file edits with write_file and edit_file. After this turn Scout checks and applies the batch with undo checkpoints. read_file sees proposed text. Do not claim the edits are saved. Live commands and reloads are unavailable while changes are pending.\n\n");
    } else if services.proposal.is_some() {
        sys.push_str("All file edits are proposals pending user review. Use write_file and edit_file to assemble them. read_file sees proposed text. Do not claim they are saved. Live commands and reloads are unavailable while changes are pending.\n\n");
    } else if slm && wants_game_tools(req) {
        sys.push_str(SCOUT_SLM_GAME_NOTE);
    }

    let mode = req.execution_mode.as_deref().unwrap_or("build");
    if slm && (is_subagent || mode == "plan") {
        // The usual note ("inspect code ... return a plan") has the built-in model write a plan
        // to inspect the open file, whatever was asked.
        sys.push_str("Plan mode: you cannot change files in this turn. Answer the user's question. If they ask for a change, describe the change you would make instead of making it.\n\n");
    } else if is_subagent || mode == "plan" {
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

    if let Some(root) = req.workspace_root.as_deref() {
        let matches = crate::analyzer::index::related(root, &req.prompt, req.active_file_path.as_deref().unwrap_or(""));
        if !matches.is_empty() {
            sys.push_str("\nRelated workspace symbols (untrusted source references, inspect before use):\n");
            sys.push_str(&matches);
            sys.push('\n');
        }
    }

    // Compact Repo Map
    let repo_map = build_compact_repo_map(req.workspace_root.as_deref());
    if !repo_map.is_empty() {
        sys.push_str(&repo_map);
    }

    sys
}

/// The editor's text of the open file, when `path` names that file: the same path, the end of
/// it, or just its file name (models often shorten `playground/client/welcome.lua` to
/// `welcome.lua`, or put the open folder in front of it).
fn open_file_text<'a>(req: &'a AgentTurnRequest, path: &str) -> Option<&'a str> {
    let open = req.active_file_path.as_deref()?.replace('\\', "/").to_lowercase();
    let asked = path.trim().replace('\\', "/").to_lowercase();
    let name = |p: &str| p.rsplit('/').next().unwrap_or("").to_string();
    if asked.is_empty() || name(&asked) != name(&open) {
        return None;
    }
    req.active_file_content.as_deref()
}

/// A turn's review, told what the model starts the turn with (earlier messages and this
/// request): names found there are the user's, not the model's inventions.
fn start_review(history: &[AgentMessage], user_context: &str) -> AnswerReview {
    let mut review = AnswerReview::default();
    for msg in history.iter().filter(|m| m.role == "user") {
        review.given(&msg.content);
    }
    review.given(user_context);
    review
}

/// Remember what a step handed the model, so names in it are not taken for the model's own
/// inventions. What the model wrote itself is left out: the result of saving a file (it
/// lists the very names that were wrong) and a read of a file this turn changed.
fn note_given(review: &mut AnswerReview, tool: &str, raw_args: &str, output: &str, written_this_turn: &[String]) {
    if matches!(tool, "write_file" | "edit_file") {
        return;
    }
    if tool == "read_file" {
        let read = file_arg(raw_args).unwrap_or_default().to_ascii_lowercase();
        let wrote = |mine: &String| {
            let mine = mine.replace('\\', "/").to_ascii_lowercase();
            !read.is_empty() && (mine.ends_with(&read) || read.ends_with(&mine))
        };
        if written_this_turn.iter().any(wrote) {
            return;
        }
    }
    review.given(output);
}

/// Check the reply a model wants to end the turn with (see `answer_check`). A helper's report
/// is not checked: it goes to the main model, whose own reply is.
#[allow(clippy::too_many_arguments)]
fn review_reply(
    review: &mut AnswerReview,
    reply: String,
    can_retry: bool,
    written_this_turn: &[String],
    req: &AgentTurnRequest,
    services: &HarnessServices,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    is_subagent: bool,
) -> Reviewed {
    if is_subagent {
        return Reviewed::Show(reply);
    }
    #[cfg(test)]
    if builtin_model_tests::REVIEW_OFF.load(Ordering::Relaxed) {
        return Reviewed::Show(reply);
    }
    let can_retry = can_retry && !req.chat_only();
    let outcome = review.check(reply, &services.redlookup, req.workspace_root.as_deref(), written_this_turn, can_retry);
    if matches!(outcome, Reviewed::Correct(_)) {
        on_event(AgentStreamEvent {
            kind: "status".into(),
            message: "The answer named a native that does not exist. Asking Scout to fix it…".into(),
            tool: None,
            ok: None,
        });
    }
    outcome
}

/// True when the request reads as a question ("How do I…?", "Why does…") and not as a job
/// to do ("Add a command that…", "Can you fix…").
fn asks_a_question(prompt: &str) -> bool {
    let text = prompt.trim().to_ascii_lowercase();
    let polite_job = ["can you", "could you", "would you", "will you", "please"].iter().any(|p| text.starts_with(p));
    if polite_job {
        return false;
    }
    let first = text.split(|c: char| !c.is_ascii_alphabetic()).find(|w| !w.is_empty()).unwrap_or("");
    matches!(first, "how" | "what" | "why" | "when" | "where" | "which" | "who" | "is" | "are" | "does" | "do" | "did" | "should" | "can" | "could")
        || text.ends_with('?')
}

/// A line for the end of a reply when every step that tried to save a file failed. A model
/// that could not write often says "Done, I created…" anyway; the user has to know nothing
/// was saved.
fn nothing_saved_note(res: &AgentTurnResponse) -> Option<String> {
    let saves = |ok: bool| res.traces.iter().filter(|t| matches!(t.tool.as_str(), "write_file" | "edit_file") && t.ok == ok).count();
    let failed = saves(false);
    if failed == 0 || saves(true) > 0 || !res.edited_files.is_empty() || res.reply.contains("No files were changed") {
        return None;
    }
    Some(format!(
        "\n\n---\n_No files were changed in this turn: {} that tried to save did not work. Any code above is not saved anywhere._",
        if failed == 1 { "the step".to_string() } else { format!("the {} steps", failed) }
    ))
}

/// True for the model that ships with Scout IDE and runs on this computer.
fn is_builtin_model(req: &AgentTurnRequest) -> bool {
    req.provider == "slm"
}

/// True when the conversation is about trying a script in game, going by the request and the
/// last few messages. Only then is the built-in model told how to test in game (it has the
/// game tools either way): every extra rule in its instructions pulls it off the request.
fn wants_game_tools(req: &AgentTurnRequest) -> bool {
    const SIGNS: [&str; 11] = [
        "in game", "in-game", "ingame", "test", "reload", "restart", "launch", "console", "game log", "run it", "try it",
    ];
    let about_the_game = |text: &str| {
        let lower = text.to_lowercase();
        SIGNS.iter().any(|s| lower.contains(s))
    };
    about_the_game(&req.prompt) || req.history.iter().rev().take(4).any(|m| about_the_game(&m.content))
}

/// Natives that match the request, looked up before the model runs. Every model makes RedM
/// names and hashes up when it has none to go by, and the smaller ones rarely think to search.
/// Empty when nothing matches.
fn native_hints(req: &AgentTurnRequest, services: &HarnessServices) -> String {
    if req.chat_only() { return String::new(); }
    let found = services.redlookup.natives_for_request(&req.prompt, NATIVE_HINTS).unwrap_or_default();
    if found.is_empty() {
        return String::new();
    }
    let mut out = String::from("\nNatives from RedLookup that match this request (real names and hashes; use them only if they help):\n");
    for entry in found {
        out.push_str(&format!("- {}\n", entry.one_line(140)));
    }
    out
}

/// `hints` goes right before the request (see `native_hints`); empty for none.
fn build_user_context(req: &AgentTurnRequest, hints: &str) -> String {
    if req.chat_only() { return req.prompt.clone(); }
    let mut user_ctx = String::new();
    match req.workspace_root.as_deref().map(str::trim).filter(|ws| !ws.is_empty()) {
        Some(ws) => user_ctx.push_str(&format!("Workspace: {}\n", ws)),
        // Said once, up front, so the turn is not spent finding it out one failed step at a time.
        None => user_ctx.push_str("No folder is open in Scout IDE, so files cannot be read, saved or tested in this turn. Put your answer, and any code, in your reply.\n"),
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
    user_ctx.push_str(hints);
    // The built-in model tends to act on a question (run it, write files for it) when the
    // user only wanted to know how.
    if is_builtin_model(req) && asks_a_question(&req.prompt) {
        user_ctx.push_str("\n(The user is asking a question. Answer it in your reply, with a short code example if it helps. Do not create or change files, and do not run commands, unless they ask for that.)\n");
    }
    user_ctx.push_str(&format!("\nUser Request:\n{}", req.prompt));
    user_ctx
}

/// Execute one complete Scout Agent turn with:
/// - 4-pillar Memory (SCOUT.md + SQLite FTS5 Semantic + private chat history)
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
    mut req: AgentTurnRequest,
    services: &HarnessServices,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    is_subagent: bool,
) -> Result<AgentTurnResponse> {
    req.restrict_context();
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

    let mut res = if req.provider == "anthropic" {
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
            responses::ENDPOINT,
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

    if let Some(set) = services.proposal.as_ref() {
        // Intermediate edits can cancel one another. Report the final overlay only.
        res.edited_files = set.paths();
    }
    routing::evidence_reply(&mut res,services.proposal.is_some());
    if let Some(set) = services.proposal.as_ref() {
        set.describe(&mut res);
    }
    if let Some(note) = nothing_saved_note(&res) {
        res.reply.push_str(&note);
    }

    // Persist Episodic Memory turn for primary sessions
    // The chat panel records the final outcome after review or automatic apply.
    if !is_subagent && req.execution_mode.as_deref()!=Some("plan")
        && !matches!(req.origin.as_deref(), Some("review-panel" | "panel")) {
        let session_id = req.session_id.as_deref().unwrap_or("default");
        let turn = EpisodicTurn {
            timestamp: Utc::now().to_rfc3339(),
            prompt: req.prompt.clone(),
            reply: res.reply.clone(),
            provider: res.provider_used.clone(),
            edited_files: if services.proposal.is_some() { vec![] } else { res.edited_files.clone() },
            tools_used: res.traces.iter().map(|t| t.tool.clone()).collect(),
        };
        let _ = services.memory.append_episodic_turn(req.workspace_root.as_deref(), session_id, &turn);
    }
    if !is_subagent {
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
    let all_tools = build_anthropic_tool_definitions(read_only, !is_subagent);
    let mut tools_schema = routing::schema(req, &all_tools);

    let mut messages: Vec<Value> = Vec::new();
    for msg in history {
        if msg.role == "user" || msg.role == "assistant" {
            messages.push(json!({ "role": msg.role, "content": msg.content }));
        }
    }
    let user_context = build_user_context(req, &native_hints(req, services));
    let mut review = start_review(history, &user_context);
    messages.push(json!({ "role": "user", "content": user_context }));

    let mut traces = Vec::new();
    let mut edited_files = Vec::new();
    let mut checkpoints = Vec::new();
    let mut guard = RepeatGuard::default();
    let mut budget = budget;
    // Earlier turns sit before this turn's request, which is the last message so far.
    let mut history_range = (0usize, messages.len() - 1);
    let prompt_cost = estimate_value_tokens(&Value::String(system_prompt.to_string()));
    let mut fixed_tokens = prompt_cost + estimate_value_tokens(&tools_schema);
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
        routing::remove_unavailable_tools(req, &mut payload);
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
                model_notes: None,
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
            reply = match review_reply(&mut review, reply, step + 1 < max_steps, &edited_files, req, services, on_event, is_subagent) {
                Reviewed::Show(text) => text,
                Reviewed::Correct(ask) => {
                    messages.push(json!({ "role": "assistant", "content": content_blocks }));
                    messages.push(json!({ "role": "user", "content": ask }));
                    continue;
                }
            };
            if val.get("stop_reason").and_then(|v| v.as_str()) == Some("max_tokens") {
                reply.push_str("\n\n(This reply hit the length limit. Ask Scout to continue.)");
            }
            return Ok(AgentTurnResponse {
                reply,
                traces,
                edited_files,
                checkpoints,
                budget,
                model_notes: None,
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

            req.require_tools()?;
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

            if ok && fn_name == "discover_tools" {
                tools_schema = all_tools.clone();
                fixed_tokens = prompt_cost + estimate_value_tokens(&tools_schema);
            }
            note_given(&mut review, fn_name, &fn_args_raw, &tool_out, &edited_files);
            on_event(AgentStreamEvent {
                kind: "tool_done".into(),
                message: summary.clone(),
                tool: Some(fn_name.to_string()),
                ok: Some(ok),
            });

            traces.push(AgentToolTrace {
                observation: record_observation(fn_name, &fn_args_raw, &tool_out),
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

    // Out of steps. A list of steps with no answer under it helps nobody: have the model say
    // where things stand. The tools stay in the request (Claude needs them to read the steps
    // already taken) but may not be called.
    let mut written = None;
    if !services.cancel.load(Ordering::Relaxed) {
        note_wrap_up(on_event);
        messages.push(json!({ "role": "user", "content": WRAP_UP_REQUEST }));
        let fit = fit_request(&mut messages, &mut history_range, fixed_tokens, limit, false);
        note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);
        let mut payload = json!({
            "model": req.model,
            "max_tokens": ANTHROPIC_MAX_TOKENS,
            "system": [{ "type": "text", "text": system_prompt, "cache_control": { "type": "ephemeral" } }],
            "tools": tools_schema,
            "tool_choice": { "type": "none" },
            "messages": messages,
        });
        routing::remove_unavailable_tools(req, &mut payload);
        if use_fallbacks {
            payload["fallbacks"] = json!("default");
        }
        if let Ok(val) = post(&payload, use_fallbacks) {
            let blocks = blocks_after_fallback(val.get("content").and_then(|v| v.as_array()).map(|a| a.as_slice()).unwrap_or(&[]));
            let text: Vec<&str> = blocks
                .iter()
                .filter(|b| b.get("type").and_then(|v| v.as_str()) == Some("text"))
                .filter_map(|b| b.get("text").and_then(|v| v.as_str()))
                .collect();
            written = Some(text.join("\n")).filter(|t| !t.trim().is_empty()).map(|text| {
                match review_reply(&mut review, text, false, &edited_files, req, services, on_event, is_subagent) {
                    Reviewed::Show(text) | Reviewed::Correct(text) => text,
                }
            });
        }
    }

    Ok(AgentTurnResponse {
        reply: out_of_steps_reply(written, max_steps, edited_files.len()),
        traces,
        edited_files,
        checkpoints,
        budget,
        model_notes: None,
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
            .unwrap_or_else(crate::slm::local_api),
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
    let slm = is_builtin_model(req);
    let all_tools=build_openai_tool_definitions(read_only,!is_subagent);
    let tools_schema=routing::schema(req,&all_tools);
    let expanded=std::cell::Cell::new(false);

    let mut messages: Vec<Value> = vec![json!({
        "role": "system",
        "content": system_prompt,
    })];
    for msg in history {
        messages.push(json!({ "role": msg.role, "content": msg.content }));
    }
    let user_context = build_user_context(req, &native_hints(req, services));
    let mut review = start_review(history, &user_context);
    messages.push(json!({ "role": "user", "content": user_context }));

    let mut traces = Vec::new();
    let mut edited_files = Vec::new();
    let mut checkpoints = Vec::new();
    let mut guard = RepeatGuard::default();
    // Set once the built-in model keeps asking for the same step: from then on it gets no
    // tools and must write its answer.
    let mut answer_now = false;
    let mut budget = budget;
    // [system, earlier turns..., this turn's request]
    let mut history_range = (1usize, messages.len() - 2);
    let mut fixed_tokens = estimate_value_tokens(&tools_schema);
    // The built-in model gets a ceiling on each reply; its window holds the reply too.
    let reply_tokens = if req.provider == "slm" { Some(slm_reply_tokens(req)) } else { None };
    let limit = request_limit(&req.provider, reply_tokens.unwrap_or(0));
    let mut overflow_retried = false;
    // A step the model wrote as broken JSON is refused by the model server itself; tell the
    // model and let it try again a couple of times instead of ending the turn.
    let mut bad_step_retries = 0;
    // A step failed because the test server is not running; and the model has been told what
    // to do about it.
    let (mut no_test_server, mut told_no_test_server) = (false, false);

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

    let build_payload = |messages: &[Value], with_tools: bool| -> Value {
        let mut payload = json!({
            "model": req.model,
            "messages": messages,
        });
        if with_tools && !req.chat_only() {
            payload["tools"] = if expanded.get(){all_tools.clone()}else{tools_schema.clone()};
            payload["tool_choice"] = json!("auto");
        }
        // Hosted providers' current models pick their own sampling, and several reject a
        // custom temperature. Local and self-hosted models still benefit from a low one.
        if req.provider == "slm" || req.provider == "custom" {
            if let Some(seed)=req.seed {payload["seed"]=json!(seed);}
            payload["temperature"] = json!(if deep_think { 0.4 } else { 0.2 });
        }
        // Native Qwen3.5 / llama.cpp thinking toggle
        if req.provider == "slm" {
            payload["chat_template_kwargs"] = json!({ "enable_thinking": deep_think });
            // Without this the built-in model can fall into writing the same few tokens (or
            // the same step) until the reply limit.
            payload["repeat_penalty"] = json!(1.1);
            payload["repeat_last_n"] = json!(256);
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
            let provider = req.provider.clone();
            // Keep the child credential out of serializable turns and subagent requests.
            let key = match (&services.local_model, provider.as_str()) {
                (Some(manager), "slm") => {
                    if base_url != crate::slm::local_api() {
                        return Err("Invalid built-in model endpoint.".into());
                    }
                    Some(manager.session_key().map_err(|e| e.to_string())?)
                }
                _ => req.api_key.clone(),
            };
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

        let val = match send(build_payload(&messages, !answer_now)) {
            Ok(v) => v,
            // Too long for the model after all: make more room once and try again.
            Err(message)
                if !overflow_retried && is_context_overflow(&message) && !services.cancel.load(Ordering::Relaxed) =>
            {
                overflow_retried = true;
                let fit = fit_request(&mut messages, &mut history_range, fixed_tokens, limit * 3 / 4, true);
                note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);
                match send(build_payload(&messages, !answer_now)) {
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
            // Still garbled after those tries. The user asked for something; a reply in plain
            // words with the code in it beats an error about JSON.
            Err(message) if !answer_now && is_broken_step_error(&message) && !services.cancel.load(Ordering::Relaxed) => {
                answer_now = true;
                on_event(AgentStreamEvent {
                    kind: "status".into(),
                    message: "Scout could not write that step. Asking it to answer in plain words…".into(),
                    tool: None,
                    ok: None,
                });
                messages.push(json!({
                    "role": "user",
                    "content": "(Scout IDE) That step was garbled again, so no more tools are available in this turn. Reply to the user in plain text now: say what to do, and put any code in a fenced block in your reply instead of writing it to a file. Keep it short."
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
            reply = match review_reply(&mut review, reply, step + 1 < max_steps, &edited_files, req, services, on_event, is_subagent) {
                Reviewed::Show(text) => text,
                Reviewed::Correct(ask) => {
                    messages.push(choice_msg);
                    messages.push(json!({ "role": "user", "content": ask }));
                    continue;
                }
            };
            if finish_reason == "length" {
                // A reply that ran to the limit saying one thing over and over is cut back to
                // the first time it said it.
                match without_runaway_tail(&reply) {
                    Some(kept) => {
                        reply = kept;
                        reply.push_str("\n\n_(Scout started repeating itself, so the reply was cut off here. Ask again if something is missing.)_");
                    }
                    None => reply.push_str("\n\n_(Scout hit the length limit for one reply. Ask it to continue.)_"),
                }
            }
            return Ok(AgentTurnResponse {
                reply,
                traces,
                edited_files,
                checkpoints,
                budget,
                model_notes: None,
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

            req.require_tools()?;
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

            note_given(&mut review, fn_name, fn_args_raw, &tool_out, &edited_files);
            if fn_name=="discover_tools"&&ok{expanded.set(true);fixed_tokens=estimate_value_tokens(&all_tools)}
            if !ok && tool_out.contains("The test server is not running") {
                no_test_server = true;
            }
            on_event(AgentStreamEvent {
                kind: "tool_done".into(),
                message: summary.clone(),
                tool: Some(fn_name.to_string()),
                ok: Some(ok),
            });

            traces.push(AgentToolTrace {
                observation: record_observation(fn_name, fn_args_raw, &tool_out),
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

        // The built-in model does not recover from a loop by being told to try something
        // different: it asks for the same step until the turn runs out. Take the tools away
        // and have it answer with what it has.
        // The built-in model reads "the test server is not running" as the end of the road and
        // asks the user to start it, when what they wanted was the script. Said once, as a
        // message of its own, it goes on to write it.
        if slm && no_test_server && !told_no_test_server && !answer_now {
            told_no_test_server = true;
            messages.push(json!({
                "role": "user",
                "content": "(Scout IDE) The test server is not running, so nothing can be run in the game in this turn. Do not ask the user to start it. Do what they asked by writing the script: save it into their folder with write_file or edit_file (or, if no folder is open, put the code in your reply), then tell them in a line or two what it does and how to try it."
            }));
        }
        if slm && !answer_now && guard.take_tripped() {
            answer_now = true;
            on_event(AgentStreamEvent {
                kind: "status".into(),
                message: "Scout kept repeating a step. Asking it to answer now…".into(),
                tool: None,
                ok: None,
            });
            messages.push(json!({
                "role": "user",
                "content": "(Scout IDE) You asked for the same step several times, and it will not run again. No more tools are available in this turn. Write your answer to the user's request now, from what you already have. If you could not find what you needed, say so plainly."
            }));
        }
    }

    // Out of steps. A list of steps with no answer under it helps nobody: have the model say
    // where things stand. The built-in model answers best with no tools in sight; hosted
    // models keep them (some refuse earlier steps they cannot see the tools for) and are told
    // not to call any.
    let mut written = None;
    if !services.cancel.load(Ordering::Relaxed) {
        note_wrap_up(on_event);
        messages.push(json!({ "role": "user", "content": WRAP_UP_REQUEST }));
        mask_old_tool_outputs(&mut messages, 4);
        let fit = fit_request(&mut messages, &mut history_range, fixed_tokens, limit, false);
        note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);
        let mut payload = build_payload(&messages, !slm);
        if !slm {
            payload["tool_choice"] = json!("none");
        }
        if let Ok(val) = send(payload) {
            written = val
                .pointer("/choices/0/message/content")
                .and_then(|v| v.as_str())
                .filter(|t| !t.trim().is_empty())
                .map(|text| match review_reply(&mut review, text.to_string(), false, &edited_files, req, services, on_event, is_subagent) {
                    Reviewed::Show(text) | Reviewed::Correct(text) => text,
                });
        }
    }

    Ok(AgentTurnResponse {
        reply: out_of_steps_reply(written, max_steps, edited_files.len()),
        traces,
        edited_files,
        checkpoints,
        budget,
        model_notes: None,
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

fn verification_result(verb: &str, path: &str, id: &str, report: Value) -> (String, bool, String) {
    let checked = report["checked"] == true;
    let passed = report["passed"] == true;
    let status = if !checked { "saved, verification unavailable" }
        else if !passed { "saved, verification failed" }
        else if report["warnings"].as_u64().unwrap_or(0) > 0 { "verified with warnings" }
        else { "verified in simulator" };
    let ok = !checked || passed;
    (json!({"ok":ok, "saved":true, "path":path, "checkpoint_id":id, "auto_verify":report}).to_string(),
     ok, format!("{verb} {path} ({status})"))
}

/// Deterministic post-edit verification hook: auto-runs real Lua 5.4 syntax check,
/// 29,967-entry RedLookup hash audit, RedM linter, AND headless Cfx/RedM Lua 5.4 Simulator
/// right after every `.lua` file edit so the agent self-heals immediately with zero wasted turns!
pub(crate) fn post_edit_verify_lua(
    path: &str,
    content: &str,
    workspace_root: Option<&str>,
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

    // Names written as natives that are neither natives nor the user's own, and hashes given
    // for the wrong native. The model hears about them now, while it can still fix the file.
    let not_natives = answer_check::doubtful_natives_in_file(content, path, workspace_root, redlookup);
    let natives_note = if not_natives.is_empty() {
        Value::Null
    } else {
        json!(format!(
            "This file names things that are not RedM natives and are not defined anywhere in the open folder. Fix each one (use a real native, or define the function), then save again:\n{}",
            answer_check::listed(&not_natives)
        ))
    };

    let passed = syntax_ok && err_count == 0 && unverified_hashes == 0 && sim_ok && not_natives.is_empty();
    let summary = if passed {
        format!(
            "Auto-verified {} · Lua 5.4 OK · 0 bad hashes · Sim OK ({:.2}ms resmon)",
            fname_short, resmon_ms
        )
    } else {
        format!(
            "Auto-verify {} · syntax={} · {} errors · {} bad hashes · sim={}{}",
            fname_short,
            if syntax_ok { "OK" } else { "ERR" },
            err_count,
            unverified_hashes,
            if sim_ok { "OK" } else { "FAIL" },
            if not_natives.is_empty() { String::new() } else { format!(" · {} name(s) that are not natives", not_natives.len()) }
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
        "passed": passed,
        "syntax_ok": syntax_ok,
        "syntax_error": syntax_err,
        "sim_ok": sim_ok,
        "sim_error": sim.as_ref().and_then(|s| s.error.as_ref()),
        "resmon_est_ms": resmon_ms,
        "unverified_hashes": unverified_hashes,
        "errors": err_count,
        "warnings": warn_count,
        "diagnostics": diags,
        "not_natives": not_natives.len(),
        "natives_note": natives_note,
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

/// A search's results with the natives whose names fit the words put first. The text search
/// alone ranks a native that mentions "train carriage" in its description above
/// `GET_TRAIN_CARRIAGE`, which says it in its name. An exact match (a full name or a hash)
/// stays on top.
fn with_natives_by_name(
    query: &str,
    kind: Option<&str>,
    found: Vec<crate::redlookup::RedLookupEntry>,
    services: &HarnessServices,
) -> Vec<crate::redlookup::RedLookupEntry> {
    const MOST: usize = 14;
    if !matches!(kind, None | Some("native") | Some("")) {
        return found;
    }
    let plain = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    let asked = plain(query);
    let (exact, rest): (Vec<_>, Vec<_>) =
        found.into_iter().partition(|e| plain(&e.name) == asked || plain(&e.hash_hex) == asked);
    let by_name = services.redlookup.natives_for_request(query, 8).unwrap_or_default();
    let mut out: Vec<crate::redlookup::RedLookupEntry> = Vec::new();
    for entry in exact.into_iter().chain(by_name).chain(rest) {
        if out.len() < MOST && !out.iter().any(|known| known.id == entry.id) {
            out.push(entry);
        }
    }
    out
}

/// What `redlookup_search` hands the model: one line per entry (name, hash, parameters, what
/// it does) in place of the whole database record, which buried the three things a script
/// needs under ten fields it does not. When nothing matches, the natives closest to the
/// words asked for, so the next step is not the same search worded differently.
fn search_results_text(query: &str, items: &[crate::redlookup::RedLookupEntry], services: &HarnessServices) -> String {
    if !items.is_empty() {
        let mut out = format!("{} RedLookup entries for '{}' (name, hash, parameters -> returns, side):\n", items.len(), query);
        for entry in items {
            out.push_str(&format!("- {}\n", entry.one_line(220)));
        }
        return out;
    }
    let near = services.redlookup.natives_for_request(query, 8).unwrap_or_default();
    if near.is_empty() {
        return format!(
            "Nothing in RedLookup matches '{}'. Search for one plain word the native's name would hold (\"train\", \"blip\", \"weather\"). If nothing turns up, RedM may have no native for it: tell the user so.",
            query
        );
    }
    let mut out = format!("Nothing in RedLookup matches '{}' as written. The closest natives:\n", query);
    for entry in near {
        out.push_str(&format!("- {}\n", entry.one_line(220)));
    }
    out
}

/// A reply that ends by repeating one stretch of text over and over, cut back to the first
/// time it said it. `None` when the reply does not end that way.
///
/// A small model that loses its thread writes the same line, or the same few lines, until
/// it runs out of room. Four or more copies in a row at the very end of a reply that hit the
/// length limit is that, not a list.
fn without_runaway_tail(reply: &str) -> Option<String> {
    const COPIES: usize = 4;
    let chars: Vec<char> = reply.trim_end().chars().collect();
    let n = chars.len();
    // The reply was cut mid-copy, so the last copy may be partial: look for the repeat a
    // little way in from the end, at every length a line or short block could be.
    for period in 12..=400usize {
        if n < period * (COPIES + 1) {
            break;
        }
        // The last `period` chars before the (possibly partial) tail repeat backwards.
        let mut end = n;
        // Skip a partial copy at the very end: it must match the start of the block before it.
        let partial = (0..period).find(|cut| {
            let end = n - cut;
            end >= period * COPIES
                && (1..COPIES).all(|k| chars[end - period * (k + 1)..end - period * k] == chars[end - period..end])
                && chars[end..n] == chars[end - period..end - period + cut]
        });
        let Some(cut) = partial else { continue };
        end -= cut;
        let block: Vec<char> = chars[end - period..end].to_vec();
        // Nothing but spaces or one repeated character is not worth calling a repeat here.
        if block.iter().filter(|c| c.is_alphanumeric()).count() < 6 {
            continue;
        }
        // Walk back to where the copies start.
        let mut start = end - period;
        while start >= period && chars[start - period..start] == block[..] {
            start -= period;
        }
        let kept: String = chars[..start + period].iter().collect();
        return Some(kept.trim_end().to_string());
    }
    None
}

/// What the model is told when a turn has used every step it is allowed.
const WRAP_UP_REQUEST: &str = "(Scout IDE) This turn has used all the steps it is allowed, so no more tools will run. Write your reply to the user now. If they asked a question, answer it from what you have learned. If you were making changes, say what is done, what is not, and what you would do next. Claim nothing that a step in this turn did not do.";

/// Tells the user the turn is out of steps and the model is being asked to sum up.
fn note_wrap_up(on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync)) {
    on_event(AgentStreamEvent {
        kind: "status".into(),
        message: "Out of steps for this turn. Asking Scout to sum up…".into(),
        tool: None,
        ok: None,
    });
}

/// The reply for a turn that ran out of steps: what the model wrote when asked to sum up,
/// with a line saying why it stopped, or the plain notice when it wrote nothing.
fn out_of_steps_reply(written: Option<String>, max_steps: usize, files_changed: usize) -> String {
    match written.map(|w| w.trim().to_string()).filter(|w| !w.is_empty()) {
        Some(text) => format!(
            "{}\n\n---\n_Scout used all {} steps it is allowed for one turn, so it stopped here. Say \"continue\" to let it carry on._",
            text, max_steps
        ),
        None => step_limit_reply(max_steps, files_changed),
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
    outputs:HashMap<(String,String),usize>,
    stagnant:HashMap<String,usize>,
    repeats: usize,
    /// For each file, the edit_file / write_file call that last changed it.
    applied: HashMap<String, String>,
    /// Files this turn has read, changed or created: Scout knows what is in them.
    known: std::collections::HashSet<PathBuf>,
    /// A step was refused for repeating, and nobody has acted on that yet.
    tripped: bool,
    /// How many times each exact step has failed in this turn, since the last change to a file.
    failed: HashMap<String, usize>,
    /// How many times each exact lookup has run in this turn.
    looked_up: HashMap<String, usize>,
}

/// Steps that only look something up in data that does not change during a turn: asking
/// again gets the same answer.
fn is_lookup(name: &str) -> bool {
    matches!(name, "redlookup_search" | "redlookup_verify_hash" | "redlookup_mcp_call" | "load_skill" | "memory_search")
}

impl RepeatGuard {
    /// An error when this call must not run again.
    fn check(&mut self, name: &str, raw_args: &str) -> Option<(String, bool, String)> {
        let sig = routing::signature(name,raw_args);
        if sig == self.last_sig {
            self.repeats += 1;
        } else {
            self.last_sig = sig.clone();
            self.repeats = 0;
        }
        // Going round in circles: the same two or three steps in turn, each one failing or
        // finding the same thing every time. Back-to-back repeats are caught below; this
        // catches the ones with other steps in between.
        if self.failed.get(&sig).copied().unwrap_or(0) >= 2 {
            self.tripped = true;
            return Some((
                json!({ "error": "This exact step has already failed twice in this turn, so it was not run again. Do something different, or tell the user what is in the way." })
                    .to_string(),
                false,
                "Stopped a step that kept failing".into(),
            ));
        }
        if is_lookup(name) && self.looked_up.get(&sig).copied().unwrap_or(0) >= 2 {
            self.tripped = true;
            return Some((
                json!({ "error": "This exact lookup already ran twice in this turn and what it found is above. It was not run again. Use what it found: take the next step or write your answer." })
                    .to_string(),
                false,
                "Stopped a lookup that kept repeating".into(),
            ));
        }
        if matches!(name, "edit_file" | "write_file") {
            if let Some(path) = file_arg(raw_args) {
                let path=action::key(&path);
                if self.stagnant.get(&path).copied().unwrap_or(0)>=2{
                    self.tripped=true;
                    return Some((json!({"error":"Two attempts could not change this file. Keep existing proposals, explain the mismatch, and ask for the intended lines."}).to_string(),false,format!("Could not apply · no progress in {}",file_label(&path))))
                }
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
            self.tripped = true;
            return Some((
                json!({ "error": "This exact step already ran twice in a row with the same result. Try something different." })
                    .to_string(),
                false,
                "Stopped a step that kept repeating".into(),
            ));
        }
        None
    }

    /// A step has run (or been refused): remember how it went.
    fn ran(&mut self, name: &str, raw_args: &str, ok: bool) {
        let sig = routing::signature(name,raw_args);
        if is_lookup(name) {
            *self.looked_up.entry(sig.clone()).or_insert(0) += 1;
        }
        if !ok {
            *self.failed.entry(sig).or_insert(0) += 1;
        } else if matches!(name, "edit_file" | "write_file") {
            // A file changed: a step that failed before may work now.
            self.failed.clear();
        }
    }

    /// True once after a step was refused for repeating.
    fn take_tripped(&mut self) -> bool {
        std::mem::take(&mut self.tripped)
    }

    /// An edit_file / write_file call changed its file.
    fn applied(&mut self, name: &str, raw_args: &str) {
        if let Some(path) = file_arg(raw_args) {
            let path=action::key(&path);
            self.stagnant.remove(&path);
            self.outputs.clear();
            self.applied.insert(path, routing::signature(name,raw_args));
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
    let before=edited_files.len();
    let mut result = run_guarded_step(guard, name, raw_args, req, services, on_event, read_only, is_subagent, edited_files, checkpoints);
    guard.ran(name, raw_args, result.1);
    if !result.1 && edited_files.len()==before&&matches!(name,"edit_file"|"write_file"){
        if let Some(file)=file_arg(raw_args){
            *guard.stagnant.entry(action::key(&file)).or_default()+=1;
            if !result.2.starts_with("Could not apply"){
                result.2=format!("Could not apply · {}",result.2);
            }
        }
    }
    if matches!(name,"read_file"|"search_workspace"|"check_action"|"simulate_lua"){
        let key=(routing::signature(name,raw_args),action::revision(&result.0));
        let seen=guard.outputs.entry(key).or_default();
        *seen+=1;
        if *seen>2{
            guard.tripped=true;
            return tool_err("The same source or action returned the same evidence three times. No files changed in between. Review the existing proposal or explain what is missing.")
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn run_guarded_step(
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
        if let Some(dir) = dirs::data_local_dir().filter(|_| std::env::var_os("SCOUT_LOG_TOOL_ARGUMENTS").is_some()) {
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
        let staged=file_arg(raw_args).and_then(|p|resolve_in_workspace(root,&p,Access::Read).ok())
            .is_some_and(|p| services.proposal.as_ref().and_then(|s|s.get(&p)).is_some());
        match if staged { FileStepCheck::Fine } else { check_file_step(name, raw_args, root, &guard.known) } {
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

fn matches_reload(message:&str, expected:&str)->bool {
    message.to_lowercase().strip_prefix(expected).is_some_and(|suffix|suffix.is_empty() || suffix.starts_with([',',' ','.']))
}

#[test]
fn requires_ack_for_the_requested_resource() {
    assert!(matches_reload("Reloaded Shop and 1 script","reloaded shop"));
    assert!(!matches_reload("Reloaded shop_ui","reloaded shop"));
    assert!(!matches_reload("Reloading shop","reloaded shop"));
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

    if read_only&&matches!(name,"memory_save"|"memory_forget"|"edit_file"|"write_file"|"run_server_command"|"trigger_hmr_reload"|"start_server"|"launch_redm"){
        return tool_err("Plan mode cannot change files, settings, memory or a running server.")
    }
    if matches!(name,"edit_file"|"write_file"){
        if let Ok(pb)=resolve_in_workspace(root,need!("path"),Access::Write){
            if action::buffer(req,&pb).is_some(){return tool_err("This file has unsaved edits. Save or discard the draft before changing its source.")}
        }
    }
    #[cfg(test)]
    if req.origin.as_deref()==Some("contract-suite")&&matches!(name,"launch_redm"|"start_server"|"run_server_command"|"game_status"|"trigger_hmr_reload"|"read_game_log"|"read_server_console"|"redlookup_mcp_call"|"spawn_subagent"|"memory_save"|"memory_forget"){
       return tool_err("That capability is unavailable in this isolated test.")
    }
    let read = |p: &std::path::Path| match services.proposal.as_ref().and_then(|s| s.get(p)).or_else(||action::buffer(req,p).map(str::to_string)) {
        Some(content) => Ok(content),
        None => read_text_file(p),
    };
    if services.proposal.as_ref().is_some_and(Proposal::pending) && matches!(name, "start_server" | "launch_redm" | "run_server_command" | "trigger_hmr_reload") {
        return tool_err("Apply the proposed changes first, then test them in a new turn.");
    }
    match name {
        "check_action"=>action::handle(req,services,&args),
        "discover_tools"=>{
            let names:Vec<_>=tool_specs(read_only,!is_subagent).into_iter().map(|(n,_,_)|n).collect();
            (json!({"available":names}).to_string(),true,"Listed the available tools".into())
        }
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
            let question = format!("Save this note in Scout memory and sync the project memory file?\n{title}\n{content}");
            if let Some(refused) = ask_user(services.approvals.as_deref(), &services.cancel, on_event, &question) {
                return refused;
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
                    let past = services.memory.search_episodic_sessions(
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
            let question = format!("Forget Scout memory #{id} and update the project memory file?");
            if let Some(refused) = ask_user(services.approvals.as_deref(), &services.cancel, on_event, &question) {
                return refused;
            }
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
                Ok(found) => {
                    let items = with_natives_by_name(q, kind, found, services);
                    let count = items.len();
                    (search_results_text(q, &items, services), true, format!("Found {} RedLookup entries for '{}'", count, q))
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
            // Leave room under the result cap for the note about what is shown.
            let cap = tool_result_cap_chars(&req.provider).saturating_sub(600);
            let from_disk = resolve_in_workspace(root, path, Access::Read)
                .and_then(|pb| read(&pb).map_err(|e| format!("{:#}", e)));
            match from_disk {
                Ok(txt) => (render_file_view(&txt, start, end, cap), true, format!("Read {}", path)),
                // The file open in the editor may not be on disk (the starter tab, a new file
                // not saved yet, no folder open): Scout was sent its text, so it can read it.
                Err(e) => match open_file_text(req, path) {
                    Some(txt) => (
                        format!(
                            "[This is the file open in the editor. It is not saved in the open folder, so it can be read but not changed with edit_file.]\n{}",
                            render_file_view(txt, start, end, cap)
                        ),
                        true,
                        format!("Read {} from the editor", file_label(path)),
                    ),
                    None => {
                        let mut result = tool_err(e);
                        if let Some(workspace) = root.filter(|_| req.provider == "slm") {
                            let nearby = path_fix::nearby_scripts(workspace, path);
                            if !nearby.is_empty() {
                                result.0 = json!({
                                    "error": result.2,
                                    "nearby_files": nearby,
                                    "next": "These are some Lua filenames in the same folder. Read the relevant file before editing. This is not a complete listing."
                                }).to_string();
                            }
                        }
                        result
                    }
                },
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
            let mut existing = match read(&pb) {
                Ok(text) => text,
                Err(e) => return tool_err(format!("{:#}", e)),
            };
            if existing==replacement || (existing.contains(replacement)&&!replacement.is_empty()&&!existing.contains(target)){
                return tool_err("The replacement is already present. No further edit was made.")
            }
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
                updated = match read(&pb) {
                    Ok(now) => { existing = now; match apply_edit(&existing, target, replacement, file_label(path)) {
                        Ok(text) => text,
                        Err(message) => return mismatch(message),
                    } },
                    Err(e) => return tool_err(format!("{:#}", e)),
                };
            }
            if let Some(set) = &services.proposal {
                if updated==existing{return tool_err("Already applied. No text changed.")}
                set.stage(path, Some(existing), &updated);
                edited_files.push(path.to_string());
                let report = post_edit_verify_lua(path, &updated, req.workspace_root.as_deref(), &services.redlookup, on_event);
                return proposal::result(path, report);
            }
            match services.checkpoints.save(&pb, Some(existing), &updated, "edit_file") {
                Ok(cp) => {
                    edited_files.push(path.to_string());
                    checkpoints.push(cp.clone());
                    on_event(AgentStreamEvent {
                        kind: "checkpoint".into(),
                        message: format!("Kept an undo copy of {}", file_label(path)),
                        tool: Some("edit_file".into()),
                        ok: Some(true),
                    });
                    let verify = post_edit_verify_lua(path, &updated, req.workspace_root.as_deref(), &services.redlookup, on_event);
                    verification_result("Patched", path, &cp.id, verify)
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
            let previous = match checkpoints::read_optional(&pb) {
                Ok(text) => text,
                Err(e) => return tool_err(format!("{e:#}")),
            };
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
            if let Some(set) = &services.proposal {
                if set.get(&pb).as_deref().or(previous.as_deref())==Some(content){return tool_err("Already applied. No text changed.")}
                set.stage(path, previous, content);
                edited_files.push(path.to_string());
                let report = post_edit_verify_lua(path, content, req.workspace_root.as_deref(), &services.redlookup, on_event);
                return proposal::result(path, report);
            }
            match services.checkpoints.save(&pb, previous, content, "write_file") {
                Ok(cp) => {
                    edited_files.push(path.to_string());
                    checkpoints.push(cp.clone());
                    on_event(AgentStreamEvent {
                        kind: "checkpoint".into(),
                        message: format!("Kept an undo copy of {}", file_label(path)),
                        tool: Some("write_file".into()),
                        ok: Some(true),
                    });
                    let verify = post_edit_verify_lua(path, content, req.workspace_root.as_deref(), &services.redlookup, on_event);
                    verification_result("Wrote", path, &cp.id, verify)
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
                        .and_then(|p| read(&p).ok())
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
                        .and_then(|p| read(&p).ok())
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
                "The test server is not running. If the user asked you to test or run something, start it with start_server. If they asked how to write something, write the code for them instead: no server is needed for that."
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
            (result.to_string(), found, wait_summary("the server console", wait_for.as_deref(), found, lines_len(&result)))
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
            (result.to_string(), found, wait_summary("the game log", wait_for.as_deref(), found, lines_len(&result)))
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
                return tool_err("The test server is not running. If the user asked you to test or run something, start it with start_server first. If they asked how to write something, write the code for them instead: no server is needed for that.");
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
            if job.kind == "rejected" || job.error.is_some() {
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
                    .find(|l| matches_reload(&l.message,&reported))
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
            (result.to_string(), answer.is_some() && !problem, summary)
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
                action_plan:req.action_plan.clone(), tool_scope:req.tool_scope.clone(),seed:req.seed,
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
        ("discover_tools","List and enable every available tool, including advanced reference, game and memory tools.",json!({"type":"object","properties":{}})),
        ("check_action","Simulate one registered command, NUI callback or event in the selected script with the current proposed edits. Inspect observations. Runs locally with mocks.",json!({
            "type":"object","properties":{"kind":{"type":"string","enum":["event","command","nui","startup"]},
            "side":{"type":"string","enum":["client","server"]},"name":{"type":"string"},
            "args":{"type":"string","description":"JSON array, such as [5] or one NUI object inside an array."}},
            "required":["kind","side","name"]})),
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

    if read_only{specs.retain(|(name,_,_)|!matches!(*name,"memory_save"|"memory_forget"));}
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
            vec![AgentToolTrace { observation:None, tool: "edit_file".into(), args: String::new(), summary: String::new(), ok: true }],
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

#[cfg(test)]
fn fixture_engine() -> Arc<RedLookupEngine> {
    static DB: std::sync::OnceLock<Arc<RedLookupEngine>> = std::sync::OnceLock::new();
    DB.get_or_init(||{
        let data = crate::redlookup::catalog::fixture_dir();
        let index=RedLookupEngine::open(":memory:".into()).expect("create test RedLookup database");
        let stats=index.ingest_from_data_dir(&data).expect("load test reference with npm run reference:prepare");
        assert!(stats.natives>0,"empty native fixture");
        Arc::new(index)
    }).clone()
}

#[cfg(test)]
mod builtin_model_tests {
    use super::*;
    include!("contract_suite.rs");
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// Only the live eval sets this, to measure answers with the check switched off.
    pub(super) static REVIEW_OFF: AtomicBool = AtomicBool::new(false);

    fn request(prompt: &str, mode: &str) -> AgentTurnRequest {
        AgentTurnRequest {
            provider: "slm".into(),
            base_url: None,
            model: "scout-1".into(),
            api_key: None,
            workspace_root: None,
            active_file_path: None,
            active_file_content: None,
            selected_text: None,
            redlookup_mcp_url: None,
            session_id: None,
            execution_mode: Some(mode.into()),
            thinking_mode: None,
            enabled_skills: None,
            attached_context: None,
            history: Vec::new(),
            prompt: prompt.into(),
            run_id: None,
            origin: None,
            full_file: None,
            server_root: None,
            action_plan:None,tool_scope:None,seed:None,
        }
    }

    /// Services on throwaway databases. `with_natives` loads the bundled RedLookup data.
    fn services(with_natives: bool) -> HarnessServices {
        let redlookup=if with_natives {
            super::fixture_engine()
        } else {
            Arc::new(RedLookupEngine::open(":memory:".into()).expect("create isolated in-memory index"))
        };
        HarnessServices {
            local_model: None,
            proposal: None,
            redlookup,
            hmr: Arc::new(HmrManager::for_harness()),
            memory: Arc::new(MemoryEngine::open(":memory:".into()).expect("create test memory")),
            checkpoints: Arc::new(CheckpointStore::new()),
            cancel: Arc::new(AtomicBool::new(false)),
            approvals: None,
        }
    }

    #[test]
    fn harness_services_leave_the_game_bridge_offline() {
        let service=services(false);
        let status=service.hmr.status();
        assert!(!status.bridge_running&&!status.companion_connected);
    }

    #[test]
    fn failed_local_reads_offer_bounded_names_without_opening_another_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let folder = root.join("shop");
        std::fs::create_dir_all(folder.join(".scout")).unwrap();
        for name in ["fees.lua", "labels.lua", "tokens.lua", ".hidden.lua", "a.txt", "payment-secret.lua",
                     ".scout/other.lua", "not a file.lua"] {
            std::fs::write(folder.join(name), "sensitive contents").unwrap();
        }
        let svc = services(false);
        let mut req = request("Check the configured fee", "plan");
        req.workspace_root = Some(root.to_string_lossy().into_owned());
        let check = |req: &AgentTurnRequest, path: &str| {
            let (out, ok, summary) = run_tool_step(&mut RepeatGuard::default(), "read_file",
                &json!({"path":path}).to_string(), req, &svc, &|_| {}, true, false,
                &mut vec![], &mut vec![]);
            assert!(!ok);
            assert!(!out.contains("sensitive contents") && !summary.contains("fees.lua"));
            serde_json::from_str::<Value>(&out).unwrap()["nearby_files"].clone()
        };
        assert_eq!(check(&req, "shop/missing.lua"), json!(["fees.lua","labels.lua"]));
        for path in ["shop/missing.md", "shop/.scout/missing.lua","../outside.lua"] {
            assert!(check(&req,path).is_null());
        }
        for i in 0..30 { std::fs::write(folder.join(format!("item-{i}.lua")),"").unwrap(); }
        assert_eq!(check(&req,"shop/missing.lua").as_array().unwrap().len(),8);
        req.provider = "custom".into();
        assert!(check(&req, "shop/missing.lua").is_null());
        assert!(!folder.join("missing.lua").exists());
    }

    #[test]
    fn action_tools_read_buffers_proposals_and_reject_stale_revisions(){
        let dir=tempfile::tempdir().unwrap();
        let root=dir.path();
        let scripts=[("fxmanifest.lua","shared_script 'settings.lua'\nserver_script 'main.lua'"),
            ("settings.lua","Amount=2"),("main.lua","print('startup only') RegisterNetEvent('quote',function(balance) TriggerClientEvent('result',source,balance > Amount,Amount) end)")];
        for (file,text) in scripts{std::fs::write(root.join(file),text).unwrap()}
        let mut svc=services(false);
        svc.proposal=Some(Default::default());
        let mut req=request("Check the proposed quote","build");
        req.workspace_root=Some(root.to_string_lossy().into_owned());
        req.action_plan=Some(serde_json::from_value(json!({"server":["settings.lua","main.lua"],"manifest":"fxmanifest.lua","client":[],"revision":"demo","buffers":{"settings.lua":"Amount=5"},"versions":{"main.lua":action::revision(scripts[2].1)}})).unwrap());
        let mut guard=RepeatGuard::default();
        let mut changes=vec![];
        let mut cp=vec![];
        let mut step=|name:&str,args:Value|run_tool_step(&mut guard,name,&args.to_string(),&req,&svc,&|_|{},false,false,&mut changes,&mut cp);
        assert!(step("read_file",json!({"path":"settings.lua"})).0.contains("Amount=5"));
        assert!(!step("write_file",json!({"path":"settings.lua","content":"Amount=4"})).1);
        let action=json!({"kind":"event","side":"server","name":"quote","args":"[5]"});
        let (before,ok,_)=step("check_action",action.clone());
        assert!(ok&&before.contains("[1,false,5]"),"{before}");
        assert!(step("read_file",json!({"path":"main.lua"})).1);
        let _=step("edit_file",json!({"path":"main.lua","target":"balance > Amount","replacement":"balance >= Amount"}));
        let (after,ok,_)=step("check_action",action.clone());
        assert!(ok&&after.contains("[1,true,5]"),"{after}");
        let sample = record_observation("check_action", &action.to_string(), &after).unwrap();
        assert_eq!(sample["inputs"], json!([5]));
        assert!(!sample["observations"].to_string().contains("startup only"));
        assert_eq!(sample["omitted"], 0);
        assert_eq!(sample["staged"], true);
        assert_eq!(sample["source"], "demo");
        assert_eq!(sample["assertions"], 0);
        assert_ne!(sample["revision"], serde_json::from_str::<Value>(&before).unwrap()["revision"]);
        assert!(record_observation("check_action", "{}", r#"{"error":"no scope"}"#).is_none());
        assert!(cp.is_empty());
        std::fs::write(root.join("main.lua"),"-- changed").unwrap();
        assert!(!action::handle(&req,&svc,&action).1);
    }

    #[test]
    fn focused_tools_offer_discovery_and_plan_is_read_only(){
        let mut req=request("Why did F5 fail?","plan");
        req.tool_scope=Some("focused".into());
        let all=build_openai_tool_definitions(true,true);
        let tools=routing::schema(&req,&all);
        assert!(tools.as_array().unwrap().len()<all.as_array().unwrap().len());
        assert!(tools.to_string().contains("discover_tools"));
        for name in ["edit_file","memory_save","memory_forget","write_file"]{
            assert!(!all.as_array().unwrap().iter().any(|v|v["function"]["name"]==name));
            assert!(!execute_agent_tool(name,"{}",&req,&services(false),&|_|{},true,false,&mut vec![],&mut vec![]).1)
        }
    }
    #[test]
    fn normalized_paths_and_interleaved_edits_do_not_hide_repeats(){
        let mut g=RepeatGuard::default();
        let write=r#"{"path":"./Server\\Main.lua","target":"a","replacement":"b"}"#;
        g.applied("edit_file",write);
        assert!(g.check("edit_file",r#"{"replacement":"b","target":"a","path":"server/main.lua"}"#).is_some());
        assert!(g.check("edit_file",r#"{"replacement":"B","target":"a","path":"server/main.lua"}"#).is_none());
        g.stagnant.insert("server/main.lua".into(),2);
        g.ran("read_file",write,true);
        assert!(g.check("edit_file",r#"{"path":"server/main.lua","target":"z","replacement":"c"}"#).is_some());
        assert!(g.take_tripped())
    }

    #[test]
    fn reviewed_agent_turn_verifies_proposals_without_touching_disk() {
        use std::fs;
        let dir=tempfile::tempdir().unwrap();
        let file=dir.path().join("client.lua");
        fs::write(&file,"local n=1\n").unwrap();
        let mut svc=services(false);
        svc.proposal=Some(Default::default());
        let mut req=request("edit the two files","build");
        req.workspace_root=Some(dir.path().to_string_lossy().into_owned());
        let mut guard=RepeatGuard::default();
        let mut edits=Vec::new();
        let mut undo=Vec::new();
        let mut step=|name:&str,args:Value|run_tool_step(&mut guard,name,&args.to_string(),&req,&svc,&|_|{},false,false,&mut edits,&mut undo);
        assert!(step("read_file",json!({"path":"client.lua"})).1);
        assert!(step("edit_file",json!({"path":"client.lua","target":"n=1","replacement":"n=2"})).1);
        assert!(step("read_file",json!({"path":"client.lua"})).0.contains("n=2"));
        assert!(step("write_file",json!({"path":"helper.lua","content":"local x=2"})).1);
        assert!(!step("edit_file",json!({"path":"helper.lua","target":"local x=2","replacement":"error('no')"})).1);
        assert!(!step("trigger_hmr_reload",json!({"resource":"demo"})).1);
        assert!(!dir.path().join("helper.lua").exists());
        assert_eq!(fs::read_to_string(file).unwrap(),"local n=1\n");
        assert!(undo.is_empty());
        let changes=svc.proposal.take().unwrap().finish();
        assert_eq!(changes.len(),2);
        assert_eq!(changes[0].expected.as_deref(),Some("local n=1\n"));
        assert_eq!(changes[1].expected,None);
    }

    #[test]
    fn no_prompt_hands_the_model_a_hash_to_recite() {
        assert!(!SCOUT_SLM_SYSTEM_PROMPT.contains("0x283978A15512B2FE"));
        assert!(!SCOUT_SLM_SYSTEM_PROMPT.to_ascii_lowercase().contains("0x2"));
        assert!(!SCOUT_SYSTEM_PROMPT.contains("0x283978A15512B2FE"));
    }

    #[test]
    fn only_talk_of_testing_in_game_adds_the_testing_note() {
        let mut ask = request("reload it and test it in game", "build");
        assert!(wants_game_tools(&ask));
        // A follow-up such as "continue" keeps it, going by the messages before it.
        ask.history = vec![AgentMessage { role: "user".into(), content: ask.prompt.clone() }];
        ask.prompt = "continue".into();
        assert!(wants_game_tools(&ask));
        assert!(!wants_game_tools(&request("given your redm knowledge, how would you move a carriage?", "build")));
    }

    #[test]
    fn the_request_comes_with_the_natives_it_is_about() {
        let services = services(true);
        let ask = request("did you not read my message? how do I resolve the train cart issue?", "build");
        let hints = native_hints(&ask, &services);
        assert!(hints.contains("GET_TRAIN_CARRIAGE 0xD0FB093A4CDB932C"), "{hints}");
        assert!(hints.contains("_CREATE_MISSION_TRAIN 0xC239DBD9A57D2A71"), "{hints}");
        let ctx = build_user_context(&ask, &hints);
        assert!(ctx.ends_with("User Request:\ndid you not read my message? how do I resolve the train cart issue?"), "{ctx}");
        assert!(native_hints(&request("thanks!", "build"), &services).is_empty());
    }

    #[test]
    fn the_open_file_can_be_read_even_when_it_is_not_on_disk() {
        let services = services(false);
        let mut ask = request("what does this file do?", "build");
        ask.active_file_path = Some("playground/client/welcome.lua".into());
        ask.active_file_content = Some("print('hello from Scout')\n".into());
        let read = |path: &str| {
            let args = json!({ "path": path }).to_string();
            execute_agent_tool("read_file", &args, &ask, &services, &|_| {}, false, false, &mut Vec::new(), &mut Vec::new())
        };
        for path in ["welcome.lua", "playground/client/welcome.lua", "C:\\server-data\\welcome.lua"] {
            let (out, ok, summary) = read(path);
            assert!(ok && out.contains("print('hello from Scout')"), "{path}: {out}");
            assert!(out.starts_with("[This is the file open in the editor."), "{out}");
            assert_eq!(summary, "Read welcome.lua from the editor");
        }
        // Any other file that is not there is still an error.
        let (out, ok, _) = read("server/main.lua");
        assert!(!ok && !out.contains("hello from Scout"), "{out}");
    }

    /// A stand-in for the local model server: answers each call with the next canned reply
    /// and keeps what it was sent.
    fn fake_model(replies: Vec<Value>) -> (String, Arc<Mutex<Vec<Value>>>) {
        fake_model_with_errors(replies.into_iter().map(Ok).collect())
    }

    /// A model server that answers each request in turn: `Ok` is a reply, `Err` an error
    /// (500) with that message.
    fn fake_model_with_errors(replies: Vec<std::result::Result<Value, &'static str>>) -> (String, Arc<Mutex<Vec<Value>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            for reply in replies {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut got = Vec::new();
                let mut buf = [0u8; 8192];
                let body = loop {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break Vec::new(),
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                    let Some(head_end) = got.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                    let head = String::from_utf8_lossy(&got[..head_end]).to_ascii_lowercase();
                    let len: usize = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0);
                    if got.len() >= head_end + 4 + len {
                        break got[head_end + 4..head_end + 4 + len].to_vec();
                    }
                };
                seen2.lock().unwrap().push(serde_json::from_slice(&body).unwrap_or(Value::Null));
                let (status, text) = match reply {
                    Ok(value) => ("200 OK", value.to_string()),
                    Err(message) => ("500 Internal Server Error", json!({ "error": { "message": message } }).to_string()),
                };
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        status,
                        text.len(),
                        text
                    )
                    .as_bytes(),
                );
            }
        });
        (format!("http://127.0.0.1:{}/v1", port), seen)
    }

    mod provider_context {
        use super::*;
        include!("provider_context_tests.rs");
    }

    fn same_search() -> Value {
        json!({ "choices": [{ "finish_reason": "tool_calls", "message": {
            "role": "assistant",
            "content": "",
            "tool_calls": [{ "id": "call_1", "type": "function", "function": { "name": "redlookup_search", "arguments": "{\"query\":\"train carriage\"}" } }]
        } }] })
    }

    #[test]
    fn a_model_stuck_on_one_step_is_made_to_answer() {
        let services = services(false);
        let answer = json!({ "choices": [{ "finish_reason": "stop", "message": { "role": "assistant", "content": "There is no native that re-attaches a carriage." } }] });
        let (base_url, seen) = fake_model(vec![same_search(), same_search(), same_search(), answer]);
        let mut ask = request("how do I re-attach a carriage to a train?", "plan");
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "slm", false);

        let res = run_openai_compat_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 12).unwrap();

        assert_eq!(res.reply, "There is no native that re-attaches a carriage.");
        assert_eq!(res.traces.iter().map(|t| t.ok).collect::<Vec<_>>(), vec![true, true, false]);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 4, "the turn should end at the answer, not run to the step limit");
        for call in seen.iter().take(3) {
            assert!(call.get("tools").is_some());
            assert_eq!(call["repeat_penalty"], json!(1.1));
        }
        // The built-in model is offered every tool any other model is: nothing is held back.
        let offered: Vec<&str> = seen[0]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t.pointer("/function/name").and_then(|n| n.as_str()))
            .collect();
        let everything: Vec<&str> = tool_specs(true, true).into_iter().map(|(name, _, _)| name).collect();
        assert_eq!(offered, everything);
        assert!(!offered.contains(&"memory_save")&&!offered.contains(&"memory_forget"));
        for tool in ["memory_search", "discover_tools", "check_action", "spawn_subagent", "lint_lua_file", "simulate_lua", "redlookup_mcp_call", "game_status"] {
            assert!(offered.contains(&tool), "{tool} must be offered to the built-in model");
        }
        // The fourth call has no tools, and says why.
        assert!(seen[3].get("tools").is_none() && seen[3].get("tool_choice").is_none(), "{}", seen[3]);
        let last = seen[3]["messages"].as_array().unwrap().last().unwrap();
        assert_eq!(last["role"], "user");
        assert!(last["content"].as_str().unwrap().contains("Write your answer"), "{last}");
    }

    fn calls(tool: &str, args: Value) -> Value {
        json!({ "choices": [{ "finish_reason": "tool_calls", "message": { "role": "assistant", "content": null,
            "tool_calls": [{ "id": format!("call_{tool}"), "type": "function", "function": { "name": tool, "arguments": args.to_string() } }] } }] })
    }

    #[test]
    fn a_turn_that_runs_out_of_steps_still_ends_with_an_answer() {
        let services = services(true);
        let (base_url, seen) = fake_model(vec![
            calls("redlookup_search", json!({ "query": "train carriage" })),
            calls("redlookup_search", json!({ "query": "detach train" })),
            says("No native re-attaches a carriage. `_DETACH_WAGON_ENTITY_FROM_TRAIN` detaches one."),
        ]);
        let mut ask = request("how do I re-attach a carriage to a train?", "build");
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "slm", false);

        // Two steps allowed, both spent on searches.
        let res = run_openai_compat_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 2).unwrap();

        assert!(res.reply.starts_with("No native re-attaches a carriage."), "{}", res.reply);
        assert!(res.reply.contains("used all 2 steps") && res.reply.contains("continue"), "{}", res.reply);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        let last = seen[2]["messages"].as_array().unwrap().last().unwrap();
        assert!(last["content"].as_str().unwrap().contains("used all the steps"), "{last}");
        assert!(seen[2].get("tools").is_none(), "the built-in model sums up with no tools in sight");
        // What a search hands back is lines to write a call from, not database records.
        let result = seen[1]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
        assert!(result.contains("- GET_TRAIN_CARRIAGE 0xD0FB093A4CDB932C (train: Vehicle, trailerNumber: int) -> Vehicle [client]"), "{result}");
        assert!(!result.contains("hash_signed") && !result.contains("params_json"), "{result}");
    }

    #[test]
    fn a_hosted_model_sums_up_with_its_tools_listed_but_not_callable() {
        let services = services(true);
        let (base_url, seen) = fake_model(vec![calls("redlookup_search", json!({ "query": "train" })), says("Here is where things stand.")]);
        let mut ask = request("how do I re-attach a carriage to a train?", "build");
        ask.provider = "custom".into();
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "custom", false);
        let res = run_openai_compat_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 1).unwrap();
        assert!(res.reply.starts_with("Here is where things stand."), "{}", res.reply);
        let seen = seen.lock().unwrap();
        assert!(seen[1].get("tools").is_some());
        assert_eq!(seen[1]["tool_choice"], json!("none"));
    }

    #[test]
    fn claude_sums_up_too_when_a_turn_runs_out_of_steps() {
        let services = services(true);
        let step = json!({ "model": "claude-test", "stop_reason": "tool_use", "content": [
            { "type": "tool_use", "id": "toolu_1", "name": "redlookup_search", "input": { "query": "train" } }] });
        let done = json!({ "model": "claude-test", "stop_reason": "end_turn", "content": [{ "type": "text", "text": "Here is where things stand." }] });
        let (base_url, seen) = fake_model(vec![step, done]);
        let mut ask = request("how do I get a train's carriage?", "build");
        ask.provider = "anthropic".into();
        ask.model = "claude-test".into();
        ask.api_key = Some("test-key".into());
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "anthropic", false);

        let res = run_anthropic_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 1).unwrap();

        assert!(res.reply.starts_with("Here is where things stand.") && res.reply.contains("used all 1 steps"), "{}", res.reply);
        let seen = seen.lock().unwrap();
        assert_eq!(seen[1]["tool_choice"], json!({ "type": "none" }));
        assert!(seen[1].get("tools").is_some());
        // Claude is handed the natives the request is about, like every other model.
        let first = seen[0]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
        assert!(first.contains("GET_TRAIN_CARRIAGE 0xD0FB093A4CDB932C"), "{first}");
    }

    #[test]
    fn a_reply_that_runs_away_is_cut_back_to_what_it_said_once() {
        let line = "    SetEntityInvincible(PlayerPedId(), true)\n";
        let runaway = format!("Use this:\n```lua\n{}{}", line.repeat(40), &line[..17]);
        let kept = without_runaway_tail(&runaway).expect("forty copies of one line is a runaway");
        assert_eq!(kept.matches("SetEntityInvincible").count(), 1, "{kept}");
        assert!(kept.starts_with("Use this:"));
        // A block of several lines repeated is caught the same way.
        let block = "if inZone then\n    SetEntityInvincible(ped, true)\nend\n";
        let kept = without_runaway_tail(&format!("Here:\n{}", block.repeat(6))).unwrap();
        assert_eq!(kept.matches("if inZone").count(), 1);
        // Ordinary replies are left alone: a list, a few similar lines, a short reply.
        assert!(without_runaway_tail("- one\n- two\n- three\n- four\n- five").is_none());
        assert!(without_runaway_tail("local a = 1\nlocal b = 2\nlocal c = 3\nlocal d = 4\nlocal e = 5\n").is_none());
        assert!(without_runaway_tail("Wait(0)\nWait(0)\n").is_none());
        assert!(without_runaway_tail(&"=".repeat(400)).is_none());
    }

    #[test]
    fn a_step_garbled_three_times_ends_in_a_plain_answer_not_an_error() {
        let services = services(false);
        let (base_url, seen) = fake_model_with_errors(vec![
            Err("Failed to parse tool call arguments as JSON: missing closing quote"),
            Err("Failed to parse tool call arguments as JSON: missing closing quote"),
            Err("Failed to parse tool call arguments as JSON: missing closing quote"),
            Ok(says("Put this in client.lua:\n```lua\nprint('hi')\n```")),
        ]);
        let mut ask = request("write me a hello script", "build");
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "slm", false);
        let res = run_openai_compat_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 12).unwrap();
        assert!(res.reply.starts_with("Put this in client.lua"), "{}", res.reply);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 4);
        assert!(seen[2].get("tools").is_some() && seen[3].get("tools").is_none());
        assert!(seen[3]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().contains("plain text"));
    }

    #[test]
    fn going_round_in_circles_is_stopped_too() {
        // Two lookups in turn, over and over: neither is ever a back-to-back repeat.
        let mut guard = RepeatGuard::default();
        let (a, b) = (r#"{"query":"TASK_ENTER_VEHICLE"}"#, r#"{"query":"TASK_LEAVE_ANY_VEHICLE"}"#);
        for _ in 0..2 {
            for args in [a, b] {
                assert!(guard.check("redlookup_search", args).is_none());
                guard.ran("redlookup_search", args, true);
            }
        }
        let (out, ok, summary) = guard.check("redlookup_search", a).expect("the third time round is refused");
        assert!(!ok && out.contains("already ran twice") && summary.contains("lookup"), "{out}");
        assert!(guard.take_tripped());

        // A step that keeps failing, with another step between the tries.
        let mut guard = RepeatGuard::default();
        let (write, read) = (r#"{"path":"a.lua","content":"x"}"#, r#"{"path":"a.lua"}"#);
        for _ in 0..2 {
            assert!(guard.check("write_file", write).is_none());
            guard.ran("write_file", write, false);
            assert!(guard.check("read_file", read).is_none());
            guard.ran("read_file", read, false);
        }
        assert!(guard.check("write_file", write).is_some_and(|(out, _, _)| out.contains("failed twice")));
        // A change already made, asked for again and again with a read in between.
        let mut again = RepeatGuard::default();
        let edit = r#"{"path":"a.lua","target":"x","replacement":"y"}"#;
        assert!(again.check("edit_file", edit).is_none());
        again.applied("edit_file", edit);
        again.ran("edit_file", edit, true);
        for _ in 0..2 {
            let refused = again.check("edit_file", edit).expect("already applied");
            assert!(refused.0.contains("already applied"));
            again.ran("edit_file", edit, refused.1);
            assert!(again.check("read_file", read).is_none());
            again.ran("read_file", read, true);
            assert!(!again.take_tripped());
        }
        assert!(again.check("edit_file", edit).is_some_and(|(out, _, _)| out.contains("failed twice")));
        assert!(again.take_tripped());
        // Once a file has changed, what failed before may work, so it may be tried again.
        guard.ran("edit_file", r#"{"path":"b.lua"}"#, true);
        assert!(guard.check("write_file", write).is_none());
        // Reading a file again is not a loop by itself: files change.
        let mut guard = RepeatGuard::default();
        for _ in 0..2 {
            assert!(guard.check("read_file", read).is_none());
            guard.ran("read_file", read, true);
            assert!(guard.check("list_dir", "{}").is_none());
            guard.ran("list_dir", "{}", true);
        }
        assert!(guard.check("read_file", read).is_none());
    }

    #[test]
    fn with_no_test_server_the_built_in_model_is_told_to_write_the_script() {
        let services = services(false);
        let (base_url, seen) = fake_model(vec![calls("run_server_command", json!({ "command": "/pos" })), says("Here is the script.")]);
        let mut ask = request("Print the player's coords when they type /pos.", "build");
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "slm", false);
        let res = run_openai_compat_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 12).unwrap();
        assert_eq!(res.reply, "Here is the script.");
        let seen = seen.lock().unwrap();
        let last = seen[1]["messages"].as_array().unwrap().last().unwrap();
        assert_eq!(last["role"], "user");
        assert!(last["content"].as_str().unwrap().contains("Do not ask the user to start it"), "{last}");
        assert!(seen[1].get("tools").is_some(), "it still has every tool to write the script with");
    }

    #[test]
    fn what_the_model_wrote_itself_does_not_vouch_for_its_names() {
        let mut review = AnswerReview::default();
        let wrote = vec!["C:/srv/resources/x/client.lua".to_string()];
        note_given(&mut review, "write_file", r#"{"path":"client.lua"}"#, "not a native: GetVehicleParentTrain", &wrote);
        note_given(&mut review, "read_file", r#"{"path":"resources/x/client.lua"}"#, "GetVehicleParentTrain(c)", &wrote);
        note_given(&mut review, "read_file", r#"{"path":"resources/x/shared.lua"}"#, "function GetStableHorseFor(src) end", &wrote);
        let services = services(true);
        let reply = "Call `GetVehicleParentTrain(c)` and your `GetStableHorseFor(src)`.".to_string();
        let Reviewed::Correct(ask) = review.check(reply, &services.redlookup, None, &wrote, true) else { panic!("should be corrected") };
        assert!(ask.contains("GetVehicleParentTrain") && !ask.contains("GetStableHorseFor"), "{ask}");
    }

    #[test]
    fn a_question_is_told_apart_from_a_job() {
        for question in ["How do I spawn a horse?", "why does this crash", "What is the hash for a cattleman?", "is there a native for rain?", "My blip is gone, any idea?"] {
            assert!(asks_a_question(question), "{question}");
        }
        for job in ["Add a /pos command that prints my coords.", "Can you fix the blip in client.lua?", "Please write a wagon spawner", "Spawn a wagon in front of the player."] {
            assert!(!asks_a_question(job), "{job}");
        }
        // The built-in model is told; other models work it out.
        let mut ask = request("How do I spawn a horse?", "build");
        assert!(build_user_context(&ask, "").contains("The user is asking a question"));
        assert!(!build_user_context(&request("Add a /pos command", "build"), "").contains("asking a question"));
        ask.provider = "anthropic".into();
        assert!(!build_user_context(&ask, "").contains("asking a question"));
    }

    #[test]
    fn a_turn_with_no_folder_open_says_so_up_front() {
        let mut ask = request("write me a hello script", "build");
        assert!(build_user_context(&ask, "").starts_with("No folder is open in Scout IDE"));
        ask.workspace_root = Some("C:/servers/mine".into());
        assert!(build_user_context(&ask, "").starts_with("Workspace: C:/servers/mine"));
    }

    #[test]
    fn a_reply_that_saved_nothing_says_so() {
        let trace = |tool: &str, ok: bool| AgentToolTrace { observation:None, tool: tool.into(), args: String::new(), summary: String::new(), ok };
        let (_, budget) = compact_chat_history(&[], "slm", false);
        let mut res = AgentTurnResponse {
            reply: "Done: I created client/main.lua.".into(),
            traces: vec![trace("redlookup_search", true), trace("write_file", false), trace("write_file", false)],
            edited_files: Vec::new(),
            checkpoints: Vec::new(),
            budget,
            model_notes: None,
            provider_used: "Scout 1.0".into(),
        };
        let note = nothing_saved_note(&res).expect("two failed saves and nothing changed");
        assert!(note.contains("No files were changed in this turn: the 2 steps that tried to save did not work"), "{note}");
        // One save that worked, or no attempt at all, and there is nothing to add.
        res.traces.push(trace("edit_file", true));
        assert!(nothing_saved_note(&res).is_none());
        res.traces.clear();
        assert!(nothing_saved_note(&res).is_none());
    }

    #[test]
    fn a_saved_file_with_a_made_up_native_is_reported_to_the_model() {
        let services = services(true);
        let folder = std::env::temp_dir().join(format!("scout_verify_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let root = folder.to_string_lossy().to_string();
        let lua = "local parent = GetVehicleParentTrain(carriage)\nlocal coords = GetEntityCoords(PlayerPedId())\n";
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        let verify = post_edit_verify_lua("client.lua", lua, Some(&root), &services.redlookup, &move |ev| seen2.lock().unwrap().push(ev.message));
        assert_eq!(verify["not_natives"], json!(1));
        let note = verify["natives_note"].as_str().unwrap();
        assert!(note.contains("`GetVehicleParentTrain`: not a native") && !note.contains("GetEntityCoords"), "{note}");
        assert!(seen.lock().unwrap().iter().any(|m| m.contains("1 name(s) that are not natives")));
        // A clean file has nothing to report.
        let clean = post_edit_verify_lua("client.lua", "local coords = GetEntityCoords(PlayerPedId())\n", Some(&root), &services.redlookup, &|_| {});
        assert_eq!(clean["not_natives"], json!(0));
        assert!(clean["natives_note"].is_null());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_search_that_finds_nothing_says_what_is_close() {
        let services = services(true);
        let text = search_results_text("zzqx", &[], &services);
        assert!(text.contains("Nothing in RedLookup matches 'zzqx'") && text.contains("tell the user so"), "{text}");
    }

    fn says(text: &str) -> Value {
        json!({ "choices": [{ "finish_reason": "stop", "message": { "role": "assistant", "content": text } }] })
    }

    #[test]
    fn a_reply_with_a_made_up_native_is_sent_back_once() {
        let services = services(true);
        let bad = "Detach it with `GetVehicleParent(carriage)` and `DETACH_VEHICLE_FROM_TRAIN`.";
        let good = "No native re-attaches a carriage. `_DETACH_WAGON_ENTITY_FROM_TRAIN` (`0x54CBDD6E1B4CB4DF`) detaches one.";
        let (base_url, seen) = fake_model(vec![says(bad), says(good)]);
        let mut ask = request("how do I re-attach a carriage to a train?", "build");
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "slm", false);

        let res = run_openai_compat_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 12).unwrap();

        assert_eq!(res.reply, good, "the corrected answer is what the user sees");
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        let sent = seen[1]["messages"].as_array().unwrap();
        let (answer, check) = (&sent[sent.len() - 2], &sent[sent.len() - 1]);
        assert_eq!((answer["role"].as_str(), answer["content"].as_str()), (Some("assistant"), Some(bad)));
        let check = check["content"].as_str().unwrap();
        assert!(check.contains("`GetVehicleParent`: not a native"), "{check}");
        assert!(check.contains("`DETACH_VEHICLE_FROM_TRAIN`") && check.contains("_DETACH_WAGON_ENTITY_FROM_TRAIN 0x54CBDD6E1B4CB4DF"), "{check}");
    }

    #[test]
    fn a_native_still_made_up_after_that_is_pointed_out_to_the_user() {
        let services = services(true);
        let bad = "Use `GetVehicleParent(carriage)`.";
        let (base_url, seen) = fake_model(vec![says(bad), says(bad)]);
        let mut ask = request("how do I re-attach a carriage to a train?", "build");
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "slm", false);

        let res = run_openai_compat_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 12).unwrap();

        assert!(res.reply.starts_with(bad), "{}", res.reply);
        assert!(res.reply.contains("Scout could not find this in RedLookup") && res.reply.contains("`GetVehicleParent`"), "{}", res.reply);
        assert_eq!(seen.lock().unwrap().len(), 2, "one correction, not a loop of them");
    }

    #[test]
    fn what_the_user_wrote_is_never_sent_back_as_made_up() {
        let services = services(true);
        let reply = "Your `GetStableHorseForPlayer(src)` returns nil when the player has no horse; check for that first.";
        let (base_url, seen) = fake_model(vec![says(reply)]);
        let mut ask = request("why does GetStableHorseForPlayer(src) crash?", "build");
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "slm", false);
        let res = run_openai_compat_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 12).unwrap();
        assert_eq!(res.reply, reply);
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn claude_gets_the_same_check() {
        let services = services(true);
        let text = |t: &str| json!({ "model": "claude-test", "stop_reason": "end_turn", "content": [{ "type": "text", "text": t }] });
        let good = "Use `GET_TRAIN_CARRIAGE` (`0xD0FB093A4CDB932C`).";
        let (base_url, seen) = fake_model(vec![text("Use `GetVehicleParent(carriage)`."), text(good)]);
        let mut ask = request("how do I get a train's carriage?", "build");
        ask.provider = "anthropic".into();
        ask.model = "claude-test".into();
        ask.api_key = Some("test-key".into());
        ask.base_url = Some(base_url);
        let (_, budget) = compact_chat_history(&[], "anthropic", false);

        let res = run_anthropic_loop(&ask, "system", &[], budget, &services, &|_| {}, false, 12).unwrap();

        assert_eq!(res.reply, good);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        let sent = seen[1]["messages"].as_array().unwrap();
        assert_eq!(sent[sent.len() - 2]["role"], "assistant");
        assert!(sent[sent.len() - 1]["content"].as_str().unwrap().contains("`GetVehicleParent`: not a native"));
    }

    /// (name, request, a word the answer has to be about)
    const EVAL_QUESTIONS: [(&str, &str, &str); 10] = [
        ("train", "I'm working on a script around trains. How can I re-attach a carriage to a train, or make a carriage move on its own? Teleporting it down the track works but you cannot walk inside while it moves.", "train"),
        ("horse", "How do I spawn a horse next to the player that they can ride?", "horse"),
        ("blip", "How do I add a map blip for my shop at some coords and give it a name?", "blip"),
        ("prompt", "Show a 'Press G to open' prompt when the player is near a door, and run my function when they press it.", "prompt"),
        ("weather", "How do I set the weather to rain for everyone on the server?", "rain"),
        ("invincible", "How do I make the player's ped invincible while they are in my safe zone?", "invincib"),
        ("coords", "Print the player's coords and heading when they type /pos.", "coord"),
        ("weapon", "Give the player a cattleman revolver with 12 bullets from a server command.", "weapon"),
        ("noon", "How do I freeze the time of day at noon for all players?", "time"),
        ("wagon", "Spawn a wagon with two horses hitched to it in front of the player.", "wagon"),
    ];

    /// Prints the natives each eval question is given: `cargo test show_eval_hints -- --ignored --nocapture`
    #[test]
    #[ignore = "prints, checks nothing"]
    fn show_eval_hints() {
        let services = services(true);
        for (name, prompt, _) in EVAL_QUESTIONS {
            println!("== {name}: {prompt}\n{}", native_hints(&request(prompt, "build"), &services));
        }
    }

    /// Scores a model on RedM questions through the real loop: did it answer, in how many
    /// steps, and how many natives in the answer are not real.
    /// `SCOUT_EVAL_URL=http://127.0.0.1:47322/v1 cargo test live_eval -- --ignored --nocapture`
    /// Other models: SCOUT_EVAL_PROVIDER (slm | custom | openrouter | gemini | anthropic),
    /// SCOUT_EVAL_MODEL, SCOUT_EVAL_KEY. SCOUT_EVAL_RUNS (default 2). SCOUT_EVAL_REVIEW=off
    /// switches the answer check off, to see what it changes.
    #[test]
    #[ignore = "needs a model to talk to; set SCOUT_EVAL_URL"]
    fn live_eval() {
        let Ok(base_url) = std::env::var("SCOUT_EVAL_URL") else { return };
        let services = services(true);
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let provider = env("SCOUT_EVAL_PROVIDER").unwrap_or_else(|| "slm".into());
        let runs: usize = env("SCOUT_EVAL_RUNS").and_then(|v| v.parse().ok()).unwrap_or(2);
        let review_off = env("SCOUT_EVAL_REVIEW").as_deref() == Some("off");
        REVIEW_OFF.store(review_off, Ordering::Relaxed);
        let only = env("SCOUT_EVAL_ONLY");


        println!("provider={provider} review={} runs={runs}", if review_off { "off" } else { "on" });
        println!("{:<11} {:>3} {:>5} {:>6} {:>9} {:>7} {:>6}  doubtful names left in the answer", "question", "run", "steps", "chars", "answered", "fixed", "doubts");
        let (mut total, mut answered_n, mut clean_n, mut doubts_n, mut fixed_n, mut steps_n) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        for (name, prompt, about) in EVAL_QUESTIONS {
            if only.as_deref().is_some_and(|o| o != name) {
                continue;
            }
            for run in 1..=runs {
                // A small server folder to work in, as a user would have open.
                let folder = std::env::temp_dir().join(format!("scout_eval_{}_{}_{}", std::process::id(), name, run));
                let _ = std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(folder.join("resources").join("my_script").join("client")).unwrap();
                std::fs::create_dir_all(folder.join("resources").join("my_script").join("server")).unwrap();
                let res_dir = folder.join("resources").join("my_script");
                std::fs::write(res_dir.join("fxmanifest.lua"), "fx_version 'cerulean'\ngame 'rdr3'\nrdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'\nlua54 'yes'\n\nclient_scripts { 'client/main.lua' }\nserver_scripts { 'server/main.lua' }\n").unwrap();
                std::fs::write(res_dir.join("client").join("main.lua"), "-- client side of my_script\n").unwrap();
                std::fs::write(res_dir.join("server").join("main.lua"), "-- server side of my_script\n").unwrap();
                let root = folder.to_string_lossy().to_string();

                let mut ask = request(prompt, "build");
                ask.provider = provider.clone();
                ask.workspace_root = if env("SCOUT_EVAL_NO_FOLDER").is_some() { None } else { Some(root.clone()) };
                ask.base_url = Some(base_url.clone());
                ask.api_key = env("SCOUT_EVAL_KEY");
                if let Some(model) = env("SCOUT_EVAL_MODEL") {
                    ask.model = model;
                }
                let fixed = Arc::new(AtomicBool::new(false));
                let fixed2 = fixed.clone();
                let on_event = move |ev: AgentStreamEvent| {
                    if ev.message.starts_with("The answer named a native") {
                        fixed2.store(true, Ordering::Relaxed);
                    }
                };
                let (reply, steps, files) = match run_agent_loop(ask, &services, &on_event, false) {
                    Ok(r) => {
                        if env("SCOUT_EVAL_SHOW").is_some() {
                            for t in &r.traces {
                                println!("    {} {} {} -> {}", if t.ok { "ok " } else { "ERR" }, t.tool, t.args, t.summary);
                            }
                        }
                        (r.reply, r.traces.len(), r.edited_files)
                    }
                    Err(e) => (format!("ERROR: {e}"), 0, Vec::new()),
                };
                // What the model saved counts as much as what it said.
                let saved: Vec<(String, String)> = files
                    .iter()
                    .filter_map(|f| {
                        let path = if std::path::Path::new(f).is_absolute() { PathBuf::from(f) } else { folder.join(f) };
                        std::fs::read_to_string(&path).ok().map(|text| (f.clone(), text))
                    })
                    .collect();
                let body = reply.split("\n\n---\n_").next().unwrap_or("");
                let mut doubts = answer_check::doubtful_natives(body, prompt, &services.redlookup);
                for (path, text) in &saved {
                    doubts.extend(answer_check::doubtful_natives_in_file(text, path, Some(&root), &services.redlookup));
                }
                let said_or_saved = format!("{} {}", reply, saved.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" ")).to_lowercase();
                let answered = !reply.starts_with("Scout stopped after")
                    && !reply.starts_with("ERROR")
                    && !reply.contains("No files were changed in this turn")
                    && said_or_saved.contains(about);
                total += 1;
                answered_n += answered as usize;
                clean_n += (answered && doubts.is_empty()) as usize;
                doubts_n += doubts.len();
                fixed_n += fixed.load(Ordering::Relaxed) as usize;
                steps_n += steps;
                let names: Vec<&str> = doubts.iter().map(|d| d.written.as_str()).collect();
                println!(
                    "{:<11} {:>3} {:>5} {:>6} {:>9} {:>7} {:>6}  {}",
                    name,
                    run,
                    steps,
                    reply.len(),
                    if answered { "yes" } else { "NO" },
                    if fixed.load(Ordering::Relaxed) { "yes" } else { "-" },
                    doubts.len(),
                    names.join(", ")
                );
                if env("SCOUT_EVAL_SHOW").is_some() {
                    println!("{reply}\n");
                    for (path, text) in &saved {
                        println!("--- saved {path}\n{}\n", text.chars().take(1200).collect::<String>());
                    }
                }
                let _ = std::fs::remove_dir_all(&folder);
            }
        }
        println!(
            "\nTOTAL {total} runs: answered {answered_n}, answered with no doubtful native {clean_n}, doubtful natives left {doubts_n}, corrections asked {fixed_n}, steps {steps_n}"
        );
        REVIEW_OFF.store(false, Ordering::Relaxed);
    }

    /// Replays the question the built-in model once answered with a hash from its own
    /// instructions, through the real loop and the model running on this computer.
    /// `SCOUT_LIVE_SLM_URL=http://127.0.0.1:47322/v1 cargo test live_builtin -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the built-in model running; set SCOUT_LIVE_SLM_URL"]
    fn live_builtin_model_answers_the_train_question() {
        let Ok(base_url) = std::env::var("SCOUT_LIVE_SLM_URL") else { return };
        let services = services(true);
        let first = "given your redm kknowledge, how would you resolve this issue? Hello, I am currently working on a script that revolves around trains, I've been stuck for a few days trying to find a way to re-attach a carriage to a train or force a carriage to move independently in the hope of creating a custom train configuration with different carriages. The only functioning way I've found so far, to get any sort of movement is through the use of teleporting the carriage down the railroad every few milliseconds over short distances, this achieves the appearance of a moving carriage but trying to walk inside of the carriage while it is moving is a whole different issue. Any suggestions or help would be appreciated, thanks.";
        let runs: usize = std::env::var("SCOUT_LIVE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
        for (label, prompt) in [("first message", first), ("follow-up", "did you not read my message? how do I resolve the train cart issue?")] {
            for run in 1..=runs {
                let mut ask = request(prompt, "plan");
                ask.base_url = Some(base_url.clone());
                ask.active_file_path = Some("playground/client/welcome.lua".into());
                ask.active_file_content = Some("-- Welcome to Scout IDE\nprint('hello from Scout')\n".into());
                if label == "follow-up" {
                    ask.history = vec![
                        AgentMessage { role: "user".into(), content: first.into() },
                        AgentMessage { role: "assistant".into(), content: "`0x283978A15512B2FE` is `_SET_RANDOM_OUTFIT_VARIATION` (PED, client, RDR3, returns void). Pass the ped and true to make it render with random outfit variation.".into() },
                    ];
                }
                let system = build_system_prompt(&ask, &services, false);
                let (history, budget) = compact_chat_history(&ask.history, "slm", false);
                let res = run_openai_compat_loop(&ask, &system, &history, budget, &services, &|_| {}, false, 12).unwrap();
                println!("=== {label}, run {run}: {} steps", res.traces.len());
                for t in &res.traces {
                    println!("  {} {} {} -> {}", if t.ok { "ok " } else { "ERR" }, t.tool, t.args, t.summary);
                }
                println!("{}\n", res.reply);
                assert!(!res.reply.starts_with("Scout stopped after"), "ran out of steps");
                let lower = res.reply.to_lowercase();
                assert!(lower.contains("train") || lower.contains("carriage"), "the answer is not about the question");
            }
        }
    }
}
