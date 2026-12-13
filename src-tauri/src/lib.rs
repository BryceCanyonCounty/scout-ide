pub mod plugins;
mod recovery;
mod workbench;
mod language;
pub mod analyzer;
pub mod harness;
pub mod procguard;
pub mod hmr;
pub mod logging;
pub mod preview;
pub mod redlookup;
pub mod release;
pub mod secrets;
pub mod slm;
pub mod workspace;

use analyzer::{
    analyze_workspace, classify_file_context, extract_resolvable_tokens,
    formatter::format_document, lint_lua_content, Diagnostic, WorkspaceAnalysis,
};
use harness::{
    call_redlookup_mcp,
    checkpoints::{CheckpointDiff, CheckpointStore, CheckpointSummary, RevertOutcome},
    check_providers_health,
    runs::{AgentRuns, ApprovalBroker},
    compaction::{compact_chat_history, ContextBudgetInfo},
    memory::{MemoryEngine, MemoryEntry, SessionSummary},
    run_agent_turn,
    skills::{create_workspace_skill, list_skill_summaries, load_skill_by_name, ScoutSkill, SkillSummary},
    AgentMessage, AgentTurnRequest, HarnessServices, ProviderHealth,
};
use hmr::{
    find_owning_resource,
    simulator::{run_headless_lua, SimResult},
    HmrJob, HmrLogLine, HmrManager, HmrStatus,
};
use redlookup::{RedLookupEngine, RedLookupEntry, RedLookupStats, SymbolResolution};
use release::{
    audit_release, git_commit, git_diff, git_ignore_in_parent_repo, git_init, git_list_scripts,
    git_make_own, git_pull, git_push, git_set_identity, git_set_remote, git_setup_info, git_stage,
    git_status, package_checked, GitSetupInfo, GitStatusSummary, PackageZipResult,
    ReleaseAuditReport, ScriptRepoList,
};
use serde::{Deserialize, Serialize};
use slm::{SlmManager, SlmStatus};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use workspace::{
    create_new_file, create_new_folder, delete_entry, list_all_workspace_files, move_to_trash, read_dir_tree,
    read_file_data_url, read_text_file, rename_entry, replace_in_workspace, reveal_in_os_explorer,
    scaffold_redm_resource, search_in_workspace, FileNode, QuickFileEntry,
    ReplaceResult, ScaffoldResult, SearchHit,
};

pub struct AppState {
    pub redlookup: Arc<RedLookupEngine>,
    pub hmr: Arc<HmrManager>,
    pub slm: Arc<SlmManager>,
    pub memory: Arc<MemoryEngine>,
    pub checkpoints: Arc<CheckpointStore>,
    /// Every Scout run going now, each with its own Stop.
    pub agent_runs: Arc<AgentRuns>,
    /// Steps waiting for the user's Allow or Deny in the chat panel.
    pub agent_approvals: Arc<ApprovalBroker>,
}

/// A Scout progress event, tagged with the run it belongs to.
#[derive(Debug, Clone, Serialize)]
struct RunEvent {
    run_id: String,
    #[serde(flatten)]
    event: harness::AgentStreamEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileInspection {
    pub diagnostics: Vec<Diagnostic>,
    pub symbols: Vec<SymbolResolution>,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedServerPath {
    pub label: String,
    pub path: String,
    pub kind: String, // "server" | "resource"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactionResult {
    pub history: Vec<AgentMessage>,
    pub budget: ContextBudgetInfo,
}

// ---------- RedLookup Commands ----------

#[tauri::command(async)]
fn get_redlookup_stats(state: State<'_, AppState>) -> Result<RedLookupStats, String> {
    state.redlookup.stats().map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn sync_redlookup_data(
    state: State<'_, AppState>,
    data_dir: Option<String>,
) -> Result<RedLookupStats, String> {
    let custom = data_dir.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let (dir, origin) = match custom {
        // A folder the user pointed at (people who build the data themselves).
        Some(dir) => (PathBuf::from(dir), "folder"),
        // Otherwise fetch the newest published copy.
        None => {
            let dir = app_data_root().join("redlookup-data");
            redlookup::data::download_latest(&dir).map_err(|e| {
                format!("Could not download the newest RedLookup data, so the current data was kept. {e:#}")
            })?;
            (dir, "download")
        }
    };
    let stats = state
        .redlookup
        .ingest_from_data_dir(&dir)
        .map_err(|e| format!("{e:#}"))?;
    remember_data_origin(&state.redlookup, &dir, origin);
    Ok(stats)
}

/// Record which copy of the data is loaded, so a newer copy shipped with an app update is
/// picked up, and a copy the user downloaded or chose is not replaced by an older one.
fn remember_data_origin(engine: &RedLookupEngine, dir: &Path, origin: &str) {
    let _ = engine.set_meta("data_origin", origin);
    let _ = engine.set_meta(
        "data_version",
        &redlookup::data::version_of(dir).unwrap_or_default(),
    );
}

#[tauri::command(async)]
fn search_redlookup(
    state: State<'_, AppState>,
    query: String,
    kind: Option<String>,
    namespace: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<RedLookupEntry>, String> {
    state
        .redlookup
        .search(
            &query,
            kind.as_deref(),
            namespace.as_deref(),
            limit.unwrap_or(50),
        )
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn list_redlookup_namespaces(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state.redlookup.list_namespaces().map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn generate_luals_definitions(
    state: State<'_, AppState>,
    workspace_root: String,
) -> Result<String, String> {
    let out = PathBuf::from(workspace_root)
        .join(".scout")
        .join("rdr3_natives.lua");
    let count = state
        .redlookup
        .generate_luals_stubs(&out)
        .map_err(|e| format!("{e:#}"))?;
    Ok(format!(
        "Generated {} RDR3/CFX LuaLS native definitions at {}",
        count,
        out.display()
    ))
}

// ---------- Workspace & File CRUD Commands ----------

#[tauri::command(async)]
fn list_directory(path: String, depth: Option<usize>) -> Result<Vec<FileNode>, String> {
    read_dir_tree(&PathBuf::from(path), depth.unwrap_or(2)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn list_workspace_files_cmd(root_path: String, limit: Option<usize>) -> Vec<QuickFileEntry> {
    list_all_workspace_files(&PathBuf::from(root_path), limit.unwrap_or(2500))
}

#[tauri::command(async)]
fn read_inventory_source(root_path:String,path:String)->Result<String,String>{
    use std::io::Read;
    let root=Path::new(&root_path).canonicalize().map_err(|e|e.to_string())?;
    let path=Path::new(&path).canonicalize().map_err(|e|e.to_string())?;
    if !path.starts_with(&root) || !path.is_file() || !path.extension().is_some_and(|s|s.eq_ignore_ascii_case("sql")||s.eq_ignore_ascii_case("lua")){
        return Err("Choose a Lua or SQL file in the open folder.".into());
    }
    let mut text=String::new();
    std::fs::File::open(path).map_err(|e|e.to_string())?.take(2_000_001).read_to_string(&mut text).map_err(|e|e.to_string())?;
    if text.len()>2_000_000 {return Err("Inventory source exceeds 2 MB.".into())}
    Ok(text)
}

/// Size of an attachment before it is sent: how many files, how much text.
#[tauri::command(async)]
fn context_attachment_info_cmd(
    workspace_root: Option<String>,
    paths: Vec<String>,
) -> Result<harness::context_pack::ContextPackInfo, String> {
    harness::context_pack::context_pack_info(workspace_root.as_deref(), &paths)
}

#[tauri::command(async)]
fn read_file(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let path = PathBuf::from(path);
    let disk = read_text_file(&path).map_err(|e| format!("{e:#}"))?;
    Ok(state.hmr.live.during_reload(&path, disk))
}

#[tauri::command(async)]
fn read_file_as_data_url(path: String) -> Result<String, String> {
    read_file_data_url(&PathBuf::from(path)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn read_optional_file(state: State<'_, AppState>, path: String) -> Result<Option<String>, String> {
    let path = Path::new(&path);
    let text = harness::checkpoints::read_optional(path).map_err(|e| format!("{e:#}"))?;
    Ok(text.map(|disk| state.hmr.live.during_reload(path, disk)))
}

#[tauri::command(async)]
fn commit_files(
    state: State<'_, AppState>,
    edits: Vec<harness::checkpoints::FileEdit>,
    studio: bool,
    review_root: Option<String>,
    review_kind: Option<String>,
) -> Result<Vec<CheckpointSummary>, String> {
    if let Some(root) = review_root.as_deref() {
        harness::Proposal::validate(root, &edits)?;
    }
    let tool = match (studio, review_kind.as_deref()) {
        (true, _) => "studio",
        (_, Some("scout")) => "review",
        (_, Some("rename")) => "rename",
        (_, Some("plugin")) => "plugin",
        _ => "editor",
    };
    state.checkpoints.commit(edits, tool).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn create_file_cmd(path: String, content: Option<String>) -> Result<(), String> {
    create_new_file(&PathBuf::from(path), content.as_deref().unwrap_or(""))
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn create_folder_cmd(path: String) -> Result<(), String> {
    create_new_folder(&PathBuf::from(path)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn rename_path_cmd(state: State<'_, AppState>, from: String, to: String) -> Result<(), String> {
    let _permit = state.hmr.live.guard_edits([Path::new(&from), Path::new(&to)])?;
    rename_entry(&PathBuf::from(from), &PathBuf::from(to)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn delete_path_cmd(state: State<'_, AppState>, path: String, permanent: Option<bool>) -> Result<(), String> {
    let _permit = state.hmr.live.guard_edits([Path::new(&path)])?;
    let target = PathBuf::from(path);
    if permanent.unwrap_or(false) {
        delete_entry(&target).map_err(|e| format!("{e:#}"))
    } else {
        move_to_trash(&target).map_err(|e| format!("{e:#}"))
    }
}

#[tauri::command(async)]
fn reveal_in_explorer_cmd(path: String) -> Result<(), String> {
    reveal_in_os_explorer(&PathBuf::from(path)).map_err(|e| format!("{e:#}"))
}

/// Opens the folder that holds Scout IDE's log files, with the current log selected.
#[tauri::command(async)]
fn open_logs_folder_cmd() -> Result<(), String> {
    let dir = logging::logs_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the logs folder. {e}"))?;
    let file = logging::log_file();
    let target = if file.is_file() { file } else { dir };
    reveal_in_os_explorer(&target).map_err(|e| format!("{e:#}"))
}

/// Writes an error the app's page did not handle to the log (see `logging::page_error_line`).
#[tauri::command]
fn log_page_error_cmd(message: String, stack: Option<String>, context: Option<String>) {
    log::error!(target: "page", "{}", logging::page_error_line(&message, stack.as_deref(), context.as_deref()));
}

/// A folder passed on the command line when Scout IDE was started, if there is one.
#[tauri::command(async)]
fn launch_folder_cmd() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir().ok()?;
    launch_folder(&args, &cwd).map(|p| p.to_string_lossy().into_owned())
}

/// The first argument after the program name that names an existing folder. A relative path is
/// taken from `cwd`, the folder the launch came from.
fn launch_folder(args: &[String], cwd: &Path) -> Option<PathBuf> {
    args.iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|a| {
            let p = PathBuf::from(a.trim_matches('"'));
            if p.is_absolute() { p } else { cwd.join(p) }
        })
        .find(|p| p.is_dir())
}

/// Brings the main window back when Scout IDE is started a second time.
fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command(async)]
fn search_workspace_text(
    root_path: String,
    query: String,
    limit: Option<usize>,
    case_sensitive: Option<bool>,
    use_regex: Option<bool>,
    file_filter: Option<String>,
) -> Vec<SearchHit> {
    search_in_workspace(
        &PathBuf::from(root_path),
        &query,
        limit.unwrap_or(150),
        case_sensitive.unwrap_or(false),
        use_regex.unwrap_or(false),
        file_filter.as_deref(),
    )
}

// Mirrors the arguments the Search panel sends.
#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
fn replace_workspace_text_cmd(
    state: State<'_, AppState>,
    root_path: String,
    query: String,
    replacement: String,
    case_sensitive: Option<bool>,
    use_regex: Option<bool>,
    file_filter: Option<String>,
    target_file: Option<String>,
) -> Result<ReplaceResult, String> {
    replace_in_workspace(
        &PathBuf::from(root_path),
        &query,
        &replacement,
        case_sensitive.unwrap_or(false),
        use_regex.unwrap_or(false),
        file_filter.as_deref(),
        target_file.as_deref(),
        Some(&state.checkpoints),
    )
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn scaffold_resource_cmd(
    workspace_root: String,
    name: String,
    framework: String,
    template: String,
) -> Result<ScaffoldResult, String> {
    scaffold_redm_resource(&PathBuf::from(workspace_root), &name, &framework, &template)
        .map_err(|e| format!("{e:#}"))
}

// ---------- Analyzer Commands ----------

#[tauri::command(async)]
fn inspect_lua_file(
    state: State<'_, AppState>,
    file_path: String,
    content: String,
) -> Result<FileInspection, String> {
    let context = classify_file_context(&file_path);
    let diagnostics = lint_lua_content(&file_path, &content, &context, Some(&state.redlookup));
    let tokens = extract_resolvable_tokens(&content);
    let symbols = state
        .redlookup
        .resolve_batch(&tokens)
        .map_err(|e| format!("{e:#}"))?;
    Ok(FileInspection {
        diagnostics,
        symbols,
        context,
    })
}

#[tauri::command(async)]
fn format_document_cmd(
    file_path: String,
    content: String,
    indent_size: Option<usize>,
) -> String {
    format_document(&file_path, &content, indent_size.unwrap_or(4))
}

#[tauri::command(async)]
fn scan_workspace(
    state: State<'_, AppState>,
    root_path: String,
) -> Result<WorkspaceAnalysis, String> {
    Ok(analyze_workspace(
        &PathBuf::from(root_path),
        Some(&state.redlookup),
    ))
}

#[tauri::command(async)]
fn discover_local_redm_workspaces() -> Vec<DetectedServerPath> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("RedM"));
        roots.push(home.join("Development"));
        roots.push(home.join("Documents").join("RedM"));
    }
    roots.push(PathBuf::from(r"C:\RedM"));
    roots.push(PathBuf::from(r"C:\FXServer"));
    roots.push(PathBuf::from(r"D:\RedM"));
    roots.push(PathBuf::from(r"D:\FXServer"));

    let mut seen_roots = std::collections::HashSet::new();
    let mut seen_targets = std::collections::HashSet::new();
    let mut found: Vec<DetectedServerPath> = Vec::new();

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let canon_root = std::fs::canonicalize(&root).unwrap_or(root.clone());
        let root_key = canon_root.to_string_lossy().to_ascii_lowercase();
        if !seen_roots.insert(root_key) {
            continue;
        }

        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for entry in entries.flatten() {
            let child = entry.path();
            if !child.is_dir() {
                continue;
            }
            let Some(label) = child.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
                continue;
            };
            let lower_name = label.to_ascii_lowercase();
            if matches!(
                lower_name.as_str(),
                "resources" | ".git" | "node_modules" | "target" | "cfx" | "cache"
            ) {
                continue;
            }

            let mut detected: Option<(String, PathBuf, &str)> = None;
            if child.join("server.cfg").is_file() {
                detected = Some((label.clone(), child.clone(), "server"));
            } else if child.join("server-data").join("server.cfg").is_file() {
                detected = Some((label.clone(), child.join("server-data"), "server"));
            } else if child.join("txData").is_dir() {
                if let Ok(tx_entries) = std::fs::read_dir(child.join("txData")) {
                    for tx_entry in tx_entries.flatten() {
                        let tx_path = tx_entry.path();
                        if tx_path.is_dir() && tx_path.join("server.cfg").is_file() {
                            detected = Some((label.clone(), tx_path, "server"));
                            break;
                        }
                    }
                }
            } else if child.join("fxmanifest.lua").is_file() || child.join("__resource.lua").is_file() {
                detected = Some((label.clone(), child.clone(), "resource"));
            }

            if let Some((lbl, target_path, kind)) = detected {
                let target_str = target_path.to_string_lossy().to_string();
                let target_key = std::fs::canonicalize(&target_path)
                    .unwrap_or(target_path)
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if seen_targets.insert(target_key) {
                    found.push(DetectedServerPath {
                        label: lbl,
                        path: target_str,
                        kind: kind.to_string(),
                    });
                }
            }
        }
    }

    found.sort_by(|a, b| {
        let a_rank = if a.kind == "server" { 0 } else { 1 };
        let b_rank = if b.kind == "server" { 0 } else { 1 };
        a_rank
            .cmp(&b_rank)
            .then_with(|| a.label.to_ascii_lowercase().cmp(&b.label.to_ascii_lowercase()))
    });
    found.truncate(24);
    found
}

// ---------- Phase 2: 4-Tier RedM HMR Commands ----------

#[tauri::command(async)]
fn get_hmr_status(state: State<'_, AppState>) -> HmrStatus {
    state.hmr.status()
}

#[tauri::command(async)]
fn get_hmr_logs(state: State<'_, AppState>) -> Vec<HmrLogLine> {
    state.hmr.recent_logs()
}

#[tauri::command(async)]
fn clear_hmr_logs(state: State<'_, AppState>) {
    state.hmr.clear_logs();
}

#[tauri::command(async)]
fn install_scout_hmr_cmd(
    state: State<'_, AppState>,
    workspace_root: String,
) -> Result<String, String> {
    state
        .hmr
        .install_companion(&PathBuf::from(workspace_root))
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn start_fxserver_cmd(
    state: State<'_, AppState>,
    workspace_root: String,
    fxserver_bin: Option<String>,
) -> Result<String, String> {
    state
        .hmr
        .start_fxserver(&PathBuf::from(workspace_root), fxserver_bin.as_deref())
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn stop_fxserver_cmd(state: State<'_, AppState>) -> Result<String, String> {
    state.hmr.stop_fxserver().map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn launch_redm_cmd(state: State<'_, AppState>) -> Result<String, String> {
    state.hmr.launch_redm().map_err(|e| format!("{e:#}"))
}

/// Whether RedM is open, on a server, or frozen while starting.
#[tauri::command(async)]
fn redm_state_cmd() -> hmr::RedmState {
    hmr::redm_state()
}

/// Closes RedM and opens it again on the running test server.
#[tauri::command(async)]
fn restart_redm_cmd(state: State<'_, AppState>) -> Result<String, String> {
    state.hmr.restart_redm().map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn send_fxserver_cmd(state: State<'_, AppState>, command: String) -> Result<(), String> {
    state
        .hmr
        .send_fxserver_command(&command)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn trigger_hmr_for_file(
    state: State<'_, AppState>,
    file_path: String,
    // Kept so older callers still match; Live Reload never sends file contents anywhere.
    content: Option<String>,
    dependents: Option<Vec<String>>,
    server_root: Option<String>,
) -> Result<Option<HmrJob>, String> {
    let _ = content;
    Ok(state.hmr.reload_for_saved_file(
        &PathBuf::from(&file_path),
        dependents.unwrap_or_default(),
        server_root.as_deref().map(Path::new),
    ))
}

#[tauri::command(async)]
fn verify_proposal(state:State<'_,AppState>, root:String, path:String, content:String)->serde_json::Value {
    harness::post_edit_verify_lua(&path,&content,Some(&root),&state.redlookup,&|_|{})
}

#[tauri::command(async)]
fn simulate_resource_cmd(state: State<'_, AppState>, resource: String, task: hmr::scenario::Scenario) -> SimResult {
    hmr::simulator::run_scenario(&resource, task, Some(&state.redlookup))
}

#[tauri::command(async)]
fn simulate_lua_cmd(
    state: State<'_, AppState>,
    file_path: String,
    content: String,
    debug: Option<bool>,
) -> SimResult {
    let p = PathBuf::from(&file_path);
    let res_name = find_owning_resource(&p).unwrap_or_else(|| "scout_playground".into());
    let fname = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "script.lua".into());
    let run = if debug.unwrap_or(false) { hmr::simulator::debug_lua } else { run_headless_lua };
    run(&res_name, &fname, &content, Some(&state.redlookup))
}

// ---------- Phase 3: Bleeding-Edge Scout Agent Harness, Memory, Skills, Checkpoints & Qwen3.5 SLM ----------

#[tauri::command(async)]
fn check_ai_providers_cmd(mcp_url: Option<String>) -> ProviderHealth {
    check_providers_health(mcp_url.as_deref())
}

/// Save a cloud model API key in Windows Credential Manager (encrypted to this Windows account).
#[tauri::command]
fn save_api_key_cmd(provider: String, key: String) -> Result<(), String> {
    secrets::save(&provider, &key).map_err(|e| format!("{e:#}"))
}

/// Remove a saved cloud model API key.
#[tauri::command]
fn forget_api_key_cmd(provider: String) -> Result<(), String> {
    secrets::forget(&provider).map_err(|e| format!("{e:#}"))
}

/// Which providers have a saved key. The keys themselves never go back to the page.
#[tauri::command]
fn saved_api_keys_cmd() -> Vec<String> {
    secrets::saved_providers()
}

/// Ask the chosen cloud provider which models this key can use (network call).
#[tauri::command]
async fn list_cloud_models_cmd(
    provider: String,
    api_key: Option<String>,
    base_url: Option<String>,
) -> Result<Vec<harness::models::CloudModel>, String> {
    tokio::task::spawn_blocking(move || {
        let api_key = secrets::key_for(&provider, api_key);
        harness::models::list_cloud_models(&provider, api_key.as_deref(), base_url.as_deref())
    })
    .await
    .map_err(|e| format!("{e:#}"))?
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn run_scout_agent_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    mut request: AgentTurnRequest,
) -> Result<serde_json::Value, String> {
    // A cloud model with no key sent uses the key saved in Windows Credential Manager.
    if request.provider != "slm" {
        request.api_key = secrets::key_for(&request.provider, request.api_key.take());
    }
    // Only the chat panel can show Allow / Deny, and only one panel run goes at a time.
    let review = request.origin.as_deref() == Some("review-panel");
    let from_panel = review || request.origin.as_deref() == Some("panel");
    let (run_id, cancel) = state.agent_runs.start(request.run_id.as_deref(), from_panel)?;
    let services = HarnessServices {
        proposal: review.then(harness::Proposal::default),
        redlookup: state.redlookup.clone(),
        hmr: state.hmr.clone(),
        memory: state.memory.clone(),
        checkpoints: state.checkpoints.clone(),
        cancel,
        approvals: from_panel.then(|| state.agent_approvals.clone()),
    };
    let runs = state.agent_runs.clone();
    let id = run_id.clone();
    let result = tokio::task::spawn_blocking(move || {
        run_agent_turn(request, &services, &|event| {
            let _ = app.emit("scout-agent-event", RunEvent { run_id: id.clone(), event });
        }).map(|result| {
            let mut response = serde_json::json!(result);
            if let Some(set) = services.proposal {
                response["edited_files"] = serde_json::json!([]);
                if !services.cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    response["proposed"] = serde_json::json!(set.finish());
                }
            }
            response
        })
    })
    .await;
    runs.finish(&run_id);
    result.map_err(|e| format!("{e:#}"))?.map_err(|e| format!("{e:#}"))
}

/// The Stop button: stops the run named, or the chat panel's run when no id is given. The
/// run ends at its next check, keeping what it already did.
#[tauri::command]
fn stop_scout_agent_cmd(state: State<'_, AppState>, run_id: Option<String>) -> bool {
    state.agent_runs.stop(run_id.as_deref())
}

/// The user's answer to a step that needed their OK.
#[tauri::command]
fn answer_scout_approval_cmd(state: State<'_, AppState>, approval_id: String, allow: bool) -> bool {
    state.agent_approvals.answer(&approval_id, allow)
}

#[tauri::command(async)]
fn compact_agent_history_cmd(
    history: Vec<AgentMessage>,
    provider: String,
    force: Option<bool>,
) -> CompactionResult {
    let (next, budget) = compact_chat_history(&history, &provider, force.unwrap_or(true));
    CompactionResult {
        history: next,
        budget,
    }
}

// Memory IPC Commands (4-Pillar CoALA Memory)
#[tauri::command(async)]
fn list_memories_cmd(
    state: State<'_, AppState>,
    workspace_root: Option<String>,
) -> Result<Vec<MemoryEntry>, String> {
    state
        .memory
        .list_memories(workspace_root.as_deref(), 50)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn save_memory_cmd(
    state: State<'_, AppState>,
    workspace_root: Option<String>,
    category: String,
    title: String,
    content: String,
    tags: Option<String>,
) -> Result<MemoryEntry, String> {
    state
        .memory
        .save_memory(
            workspace_root.as_deref(),
            &category,
            &title,
            &content,
            tags.as_deref().unwrap_or(""),
        )
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn delete_memory_cmd(
    state: State<'_, AppState>,
    id: i64,
    workspace_root: Option<String>,
) -> Result<bool, String> {
    state
        .memory
        .delete_memory(id, workspace_root.as_deref())
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn read_scout_md_cmd(workspace_root: String) -> Option<String> {
    MemoryEngine::read_scout_md(Path::new(&workspace_root))
}

#[tauri::command(async)]
fn save_scout_md_cmd(workspace_root: String, content: String) -> Result<String, String> {
    MemoryEngine::save_scout_md(Path::new(&workspace_root), &content).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn list_episodic_sessions_cmd(state: State<'_,AppState>, workspace_root: Option<String>) -> Vec<SessionSummary> {
    state.memory.list_sessions(workspace_root.as_deref(), 20)
}

#[tauri::command(async)]
fn chat_history_preference_cmd(state: State<'_,AppState>, workspace_root:Option<String>, enabled:Option<bool>) -> Result<bool,String> {
    if let Some(value)=enabled {
        state.memory.set_history(workspace_root.as_deref(), value).map_err(|e| e.to_string())?;
    }
    state.memory.history_enabled(workspace_root.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn clear_local_chat_history_cmd(state: State<'_,AppState>, workspace_root:Option<String>) -> Result<usize,String> {
    state.memory.clear_history(workspace_root.as_deref()).map_err(|e| e.to_string())
}

// Skills IPC Commands (Progressive-Disclosure SKILL.md)
#[tauri::command(async)]
fn list_skills_cmd(workspace_root: Option<String>) -> Vec<SkillSummary> {
    list_skill_summaries(workspace_root.as_deref())
}

#[tauri::command(async)]
fn read_skill_cmd(workspace_root: Option<String>, name: String) -> Option<ScoutSkill> {
    load_skill_by_name(workspace_root.as_deref(), &name)
}

#[tauri::command(async)]
fn create_workspace_skill_cmd(
    workspace_root: String,
    name: String,
    description: String,
    body: String,
) -> Result<String, String> {
    create_workspace_skill(Path::new(&workspace_root), &name, &description, &body)
        .map_err(|e| format!("{e:#}"))
}

// Checkpoint IPC Commands (1-Click Undo / Revert)
#[tauri::command(async)]
fn list_checkpoints_cmd(state: State<'_, AppState>) -> Vec<CheckpointSummary> {
    state.checkpoints.list()
}

#[tauri::command(async)]
fn get_checkpoint_diff_cmd(
    state: State<'_, AppState>,
    checkpoint_id: String,
) -> Result<CheckpointDiff, String> {
    state
        .checkpoints
        .diff(&checkpoint_id)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn revert_checkpoint_cmd(
    state: State<'_, AppState>,
    checkpoint_id: String,
) -> Result<String, String> {
    state
        .checkpoints
        .revert(&checkpoint_id)
        .map_err(|e| format!("{e:#}"))
}

/// Undo one change and report every change that is undone with it (later changes to the
/// same file are gone too once the file is put back).
#[tauri::command(async)]
fn undo_scout_change_cmd(
    state: State<'_, AppState>,
    checkpoint_id: String,
) -> Result<RevertOutcome, String> {
    state
        .checkpoints
        .revert_with_later(&checkpoint_id)
        .map_err(|e| format!("{e:#}"))
}

/// Undo several changes at once (a whole Replace All). Returns the files put back, and
/// reports any that could not be, without stopping at the first.
#[tauri::command(async)]
fn undo_studio_cmd(state:State<'_,AppState>, root:String, checkpoint_id:String)->Result<Vec<String>,String>{
    state.checkpoints.undo_studio(Path::new(&root),&checkpoint_id).map_err(|e|format!("{e:#}"))
}

#[tauri::command(async)]
fn revert_checkpoints_cmd(
    state: State<'_, AppState>,
    checkpoint_ids: Vec<String>,
) -> harness::checkpoints::BatchUndo {
    state.checkpoints.revert_batch(&checkpoint_ids)
}

#[tauri::command(async)]
fn list_redlookup_mcp_tools_cmd(mcp_url: String) -> Result<serde_json::Value, String> {
    call_redlookup_mcp(&mcp_url, "tools/list", serde_json::json!({})).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn get_slm_status_cmd(state: State<'_, AppState>) -> SlmStatus {
    state.slm.status()
}

#[tauri::command]
fn local_model_progress_cmd(state: State<'_, AppState>) -> Option<slm::LocalProgress> {
    state.slm.progress()
}

#[tauri::command(async)]
fn cancel_local_operation_cmd(state: State<'_, AppState>, generation: u64) -> bool {
    state.slm.cancel_operation(generation)
}

#[tauri::command(async)]
fn inspect_installed_model_cmd(state: State<'_, AppState>) -> Result<SlmStatus, String> {
    state.slm.inspect_installed_model().map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn select_local_model_cmd(state: State<'_, AppState>, model_path: Option<String>) -> Result<SlmStatus, String> {
    state.slm.select_model(model_path).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn start_slm_cmd(
    state: State<'_, AppState>,
    model_path: Option<String>,
) -> Result<SlmStatus, String> {
    state
        .slm
        .start_local_slm(model_path)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn stop_slm_cmd(state: State<'_, AppState>) -> SlmStatus {
    state.slm.stop_local_slm()
}

/// What "Install" would download right now, with sizes (asks the download sites).
#[tauri::command]
async fn slm_install_plan_cmd(state: State<'_, AppState>) -> Result<slm::install::InstallPlan, String> {
    let slm = state.slm.clone();
    tokio::task::spawn_blocking(move || {
        slm::install::plan(slm.find_model_path().is_some(), slm.find_llama_server().is_some())
    })
    .await
    .map_err(|e| format!("{e:#}"))?
    .map_err(|e| format!("{e:#}"))
}

/// Download and install the missing parts of the built-in model, reporting progress on
/// the `scout-slm-install` event.
#[tauri::command]
async fn slm_install_cmd(app: AppHandle, state: State<'_, AppState>) -> Result<SlmStatus, String> {
    let slm = state.slm.clone();
    tokio::task::spawn_blocking(move || {
        slm.install_missing(&|progress| {
            let _ = app.emit("scout-slm-install", progress);
        })
    })
    .await
    .map_err(|e| format!("{e:#}"))?
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn slm_install_cancel_cmd(state: State<'_, AppState>) {
    state.slm.cancel_install();
}

#[tauri::command]
async fn slm_fim_complete_cmd(
    state: State<'_, AppState>,
    endpoint_base: String,
    model: String,
    api_key: Option<String>,
    prefix: String,
    suffix: String,
    file_path: String,
) -> Result<String, String> {
    let slm = state.slm.clone();
    tokio::task::spawn_blocking(move || {
        slm.fim_complete(
            &endpoint_base,
            &model,
            api_key.as_deref(),
            &prefix,
            &suffix,
            &file_path,
        )
    })
    .await
    .map_err(|e| format!("{e:#}"))?
    .map_err(|e| format!("{e:#}"))
}

// ---------- Phase 4: Visual Git, Escrow Validator & Release Zip Packager ----------

#[tauri::command(async)]
fn git_status_cmd(workspace_root: String) -> Result<GitStatusSummary, String> {
    git_status(Path::new(&workspace_root)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_diff_cmd(workspace_root: String, rel_path: Option<String>) -> Result<String, String> {
    git_diff(Path::new(&workspace_root), rel_path.as_deref()).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_stage_cmd(
    workspace_root: String,
    rel_path: String,
    unstage: Option<bool>,
) -> Result<String, String> {
    git_stage(Path::new(&workspace_root), &rel_path, unstage.unwrap_or(false))
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_commit_cmd(workspace_root: String, message: String) -> Result<String, String> {
    git_commit(Path::new(&workspace_root), &message).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_setup_info_cmd(workspace_root: String) -> Result<GitSetupInfo, String> {
    git_setup_info(Path::new(&workspace_root)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_make_own_cmd(workspace_root: String) -> Result<String, String> {
    git_make_own(Path::new(&workspace_root)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_list_scripts_cmd(workspace_root: String) -> Result<ScriptRepoList, String> {
    git_list_scripts(Path::new(&workspace_root)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_ignore_in_parent_repo_cmd(folder: String) -> Result<String, String> {
    git_ignore_in_parent_repo(Path::new(&folder)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_init_cmd(workspace_root: String) -> Result<String, String> {
    git_init(Path::new(&workspace_root)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_set_identity_cmd(workspace_root: String, name: String, email: String) -> Result<(), String> {
    git_set_identity(Path::new(&workspace_root), &name, &email).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn git_set_remote_cmd(workspace_root: String, url: String) -> Result<String, String> {
    git_set_remote(Path::new(&workspace_root), &url).map_err(|e| format!("{e:#}"))
}

// Push / pull talk to the network (and may wait on a sign-in window), so they run off the UI thread.
#[tauri::command]
async fn git_push_cmd(workspace_root: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        git_push(Path::new(&workspace_root)).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| format!("{e:#}"))?
}

#[tauri::command]
async fn git_pull_cmd(workspace_root: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        git_pull(Path::new(&workspace_root)).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| format!("{e:#}"))?
}

#[tauri::command(async)]
fn audit_release_cmd(target_dir: String) -> Result<ReleaseAuditReport, String> {
    audit_release(Path::new(&target_dir)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn practice_copy_cmd(target_dir:String, parent:String, expected_digest:String)->Result<String,String>{
    release::practice::create(Path::new(&target_dir),Path::new(&parent),&expected_digest).map_err(|e|format!("{e:#}"))
}

#[tauri::command(async)]
fn startup_plan_cmd(target_dir:String, expected_digest:String, apply_token:Option<String>)->Result<release::startup::StartupPlan,String>{
    release::startup::startup(Path::new(&target_dir),&expected_digest,apply_token.as_deref()).map_err(|e|format!("{e:#}"))
}

#[tauri::command(async)]
fn package_resource_zip_cmd(
    target_dir: String,
    out_zip_path: Option<String>,
    expected_digest: String,
) -> Result<PackageZipResult, String> {
    let out_p = out_zip_path.as_deref().map(Path::new);
    package_checked(Path::new(&target_dir), out_p, &expected_digest).map_err(|e| format!("{e:#}"))
}

// ---------- App Bootstrap ----------

fn app_data_root() -> PathBuf {
    // Test the packaged UI in a disposable profile without touching saved drafts or plugins.
    #[cfg(debug_assertions)]
    if let Some(root) = std::env::var_os("SCOUT_TEST_HOME").map(PathBuf::from) {
        if root.parent() == Some(std::env::temp_dir().as_path())
            && root.file_name().is_some_and(|s| s.to_string_lossy().starts_with("scout-e2e-"))
        {
            return root.join("profile");
        }
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("scout-ide")
}

/// The copy of the RedLookup data that ships inside the app.
fn bundled_redlookup_data_dir(app: &AppHandle) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("resources").join("redlookup-data"));
        candidates.push(res.join("redlookup-data"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources").join("redlookup-data"));
            candidates.push(dir.join("redlookup-data"));
        }
    }
    // Running from source (`cargo run`, `tauri dev`).
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("redlookup-data"));
    candidates.into_iter().find(|dir| redlookup::data::is_complete(dir))
}

/// Decide whether the index needs (re)building at start-up, and from where.
///
/// - Empty index: load the newest copy we have (one downloaded earlier, else the bundled one).
/// - Index built from an older bundled copy than this build ships: load the bundled one.
/// - Index built from a download or a folder the user chose: leave it alone.
fn redlookup_data_to_load(engine: &RedLookupEngine, app: &AppHandle) -> Option<(PathBuf, &'static str)> {
    let bundled = bundled_redlookup_data_dir(app);
    if !engine.has_data() {
        let downloaded = app_data_root().join("redlookup-data");
        if redlookup::data::is_complete(&downloaded) {
            return Some((downloaded, "download"));
        }
        return bundled.map(|dir| (dir, "bundled"));
    }
    let origin = engine.meta("data_origin").unwrap_or_default();
    if origin == "download" || origin == "folder" {
        return None;
    }
    let bundled = bundled?;
    let shipped = redlookup::data::version_of(&bundled).unwrap_or_default();
    if engine.meta("data_version").unwrap_or_default() == shipped {
        None
    } else {
        Some((bundled, "bundled"))
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::install_panic_hook();
    let data_root = app_data_root();
    let _ = std::fs::create_dir_all(&data_root);

    let engine = Arc::new(
        RedLookupEngine::open(data_root.join("redlookup.db"))
            .expect("Failed to initialize RedLookup SQLite FTS5 engine"),
    );

    let memory = MemoryEngine::open(data_root.join("memory.db"))
        .expect("Failed to initialize Scout 4-pillar Memory SQLite FTS5 engine");

    let hmr = Arc::new(HmrManager::new());
    let db = if cfg!(debug_assertions) { "history-dev.db" } else { "history.db" };
    let checkpoints = CheckpointStore::open(&data_root.join(db)).with_debugger(hmr.live.clone());
    let state = AppState {
        redlookup: engine.clone(),
        hmr,
        slm: Arc::new(SlmManager::new()),
        memory: Arc::new(memory),
        checkpoints: Arc::new(checkpoints),
        agent_runs: Arc::new(AgentRuns::new()),
        agent_approvals: Arc::new(ApprovalBroker::new()),
    };

    let mut context = tauri::generate_context!();
    // The single-instance lock is named after the app identifier. A development build gets its own
    // identifier so it runs beside an installed Scout IDE instead of handing off to it.
    if cfg!(debug_assertions) {
        context.config_mut().identifier.push_str(".dev");
    }

    let mut builder = tauri::Builder::default()
        .manage(workbench::Workbench::default())
        .manage(language::Language::default());
    // First, so a second launch is caught before anything else starts: it hands its arguments to
    // this instance and exits.
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            log::info!("Scout IDE was started again; showing the open window.");
            show_main_window(app);
            if let Some(folder) = launch_folder(&args, Path::new(&cwd)) {
                let _ = app.emit("scout-open-folder", folder.to_string_lossy().into_owned());
            }
        }));
    }

    builder
        .plugin(logging::plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .manage(state)
        .manage(Arc::new(plugins::Plugins::new(data_root.join("plugins"))))
        .manage(preview::PreviewState::default())
        // The Interface preview's own address, so the user's page is not held to the main
        // window's Content Security Policy (see preview.rs).
        .register_uri_scheme_protocol(preview::SCHEME, |ctx, request| {
            let state = ctx.app_handle().state::<preview::PreviewState>();
            preview::handle_request(&state, &request)
        })
        .setup(move |app| {
            log::info!(
                "Scout IDE {} started on {} {}",
                app.package_info().version,
                std::env::consts::OS,
                std::env::consts::ARCH
            );
            // App updates: signed installers from the project's GitHub releases.
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            // Build the RedLookup index in the background so the window opens at once.
            {
                let eng = engine.clone();
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let Some((data_dir, origin)) = redlookup_data_to_load(&eng, &handle) else { return };
                    if let Ok(stats) = eng.ingest_from_data_dir(&data_dir) {
                        remember_data_origin(&eng, &data_dir, origin);
                        let _ = handle.emit("scout-redlookup-ready", stats);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            save_api_key_cmd,
            forget_api_key_cmd,
            saved_api_keys_cmd,
            get_redlookup_stats,
            sync_redlookup_data,
            search_redlookup,
            list_redlookup_namespaces,
            generate_luals_definitions,
            list_directory,
            list_workspace_files_cmd,
            read_inventory_source,
            context_attachment_info_cmd,
            read_file,
            read_file_as_data_url,
            read_optional_file,
            language::lua_symbols,
            workbench::watch_workspace,
            workbench::terminal_input,
            workbench::open_terminal,
            recovery::load_recovery,
            recovery::save_recovery,
            commit_files,
            create_file_cmd,
            create_folder_cmd,
            rename_path_cmd,
            delete_path_cmd,
            reveal_in_explorer_cmd,
            open_logs_folder_cmd,
            log_page_error_cmd,
            launch_folder_cmd,
            search_workspace_text,
            replace_workspace_text_cmd,
            scaffold_resource_cmd,
            inspect_lua_file,
            format_document_cmd,
            scan_workspace,
            discover_local_redm_workspaces,
            get_hmr_status,
            get_hmr_logs,
            clear_hmr_logs,
            plugins::plugin_inspect,
            plugins::plugin_install,
            plugins::plugin_list,
            plugins::plugin_change,
            plugins::plugin_run,
            hmr::live::debug_live_status,
            hmr::live::debug_live_attach,
            hmr::live::debug_live_control,
            install_scout_hmr_cmd,
            start_fxserver_cmd,
            stop_fxserver_cmd,
            launch_redm_cmd,
            redm_state_cmd,
            restart_redm_cmd,
            send_fxserver_cmd,
            trigger_hmr_for_file,
            verify_proposal,
            simulate_lua_cmd,
            simulate_resource_cmd,
            check_ai_providers_cmd,
            run_scout_agent_cmd,
            stop_scout_agent_cmd,
            list_cloud_models_cmd,
            compact_agent_history_cmd,
            list_memories_cmd,
            save_memory_cmd,
            delete_memory_cmd,
            read_scout_md_cmd,
            save_scout_md_cmd,
            list_episodic_sessions_cmd,
            chat_history_preference_cmd,
            clear_local_chat_history_cmd,
            list_skills_cmd,
            read_skill_cmd,
            create_workspace_skill_cmd,
            list_checkpoints_cmd,
            get_checkpoint_diff_cmd,
            revert_checkpoint_cmd,
            undo_scout_change_cmd,
            answer_scout_approval_cmd,
            revert_checkpoints_cmd,
            undo_studio_cmd,
            list_redlookup_mcp_tools_cmd,
            get_slm_status_cmd,
            local_model_progress_cmd,
            cancel_local_operation_cmd,
            inspect_installed_model_cmd,
            select_local_model_cmd,
            start_slm_cmd,
            stop_slm_cmd,
            slm_install_plan_cmd,
            slm_install_cmd,
            slm_install_cancel_cmd,
            slm_fim_complete_cmd,
            git_status_cmd,
            git_diff_cmd,
            git_stage_cmd,
            git_commit_cmd,
            git_setup_info_cmd,
            git_make_own_cmd,
            git_list_scripts_cmd,
            git_ignore_in_parent_repo_cmd,
            git_init_cmd,
            git_set_identity_cmd,
            git_set_remote_cmd,
            git_push_cmd,
            git_pull_cmd,
            audit_release_cmd,
            startup_plan_cmd,
            practice_copy_cmd,
            package_resource_zip_cmd,
            preview::set_interface_preview_cmd,
        ])
        .build(context)
        .expect("error while running Scout IDE")
        .run(|app, event| {
            // Tauri ends the process without dropping app state, so the built-in model and a
            // server started from the IDE have to be stopped here or they are left running.
            if let tauri::RunEvent::Exit = event {
                log::info!("Scout IDE is closing.");
                if let Some(state) = app.try_state::<AppState>() {
                    state.agent_runs.stop_all();
                    state.slm.stop_local_slm();
                    let _ = state.hmr.stop_fxserver();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_folder_picks_the_first_existing_folder() {
        let base = std::env::temp_dir().join(format!("scout-ide-launch-test-{}", std::process::id()));
        let folder = base.join("my_script");
        std::fs::create_dir_all(&folder).unwrap();
        let file = base.join("fxmanifest.lua");
        std::fs::write(&file, "").unwrap();
        let args = |rest: &[&str]| {
            std::iter::once("scout-ide.exe").chain(rest.iter().copied()).map(String::from).collect::<Vec<_>>()
        };

        // No arguments, only flags, or only a file: nothing to open.
        assert_eq!(launch_folder(&args(&[]), &base), None);
        assert_eq!(launch_folder(&args(&["--flag"]), &base), None);
        assert_eq!(launch_folder(&args(&[file.to_str().unwrap()]), &base), None);
        // The program path itself is never taken as the folder.
        assert_eq!(launch_folder(&[base.to_string_lossy().into_owned()], &base), None);
        // An absolute folder, and a relative one taken from the launch folder.
        assert_eq!(launch_folder(&args(&[folder.to_str().unwrap()]), Path::new("C:\\")), Some(folder.clone()));
        assert_eq!(launch_folder(&args(&["--flag", "my_script"]), &base), Some(base.join("my_script")));

        let _ = std::fs::remove_dir_all(&base);
    }
}
