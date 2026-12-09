pub mod analyzer;
pub mod harness;
pub mod hmr;
pub mod redlookup;
pub mod release;
pub mod slm;
pub mod workspace;

use analyzer::{
    analyze_workspace, classify_file_context, extract_resolvable_tokens,
    formatter::format_document, lint_lua_content, Diagnostic, WorkspaceAnalysis,
};
use harness::{
    call_redlookup_mcp,
    checkpoints::{CheckpointDiff, CheckpointStore, CheckpointSummary},
    check_providers_health,
    compaction::{compact_chat_history, ContextBudgetInfo},
    memory::{MemoryEngine, MemoryEntry, SessionSummary},
    run_agent_turn,
    skills::{create_workspace_skill, list_skill_summaries, load_skill_by_name, ScoutSkill, SkillSummary},
    AgentMessage, AgentTurnRequest, AgentTurnResponse, HarnessServices, ProviderHealth,
};
use hmr::{
    find_owning_resource,
    simulator::{run_headless_lua, SimResult},
    HmrJob, HmrLogLine, HmrManager, HmrStatus,
};
use redlookup::{RedLookupEngine, RedLookupEntry, RedLookupStats, SymbolResolution};
use release::{
    audit_release, git_commit, git_diff, git_init, git_pull, git_push, git_set_identity,
    git_set_remote, git_setup_info, git_stage, git_status, package_resource_zip, GitSetupInfo,
    GitStatusSummary, PackageZipResult, ReleaseAuditReport,
};
use serde::{Deserialize, Serialize};
use slm::{SlmManager, SlmStatus};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use workspace::{
    create_new_file, create_new_folder, delete_entry, list_all_workspace_files, read_dir_tree,
    read_file_data_url, read_text_file, rename_entry, replace_in_workspace, reveal_in_os_explorer,
    scaffold_redm_resource, search_in_workspace, write_text_file, FileNode, QuickFileEntry,
    ReplaceResult, ScaffoldResult, SearchHit,
};

pub struct AppState {
    pub redlookup: Arc<RedLookupEngine>,
    pub hmr: Arc<HmrManager>,
    pub slm: Arc<SlmManager>,
    pub memory: Arc<MemoryEngine>,
    pub checkpoints: Arc<CheckpointStore>,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactionResult {
    pub history: Vec<AgentMessage>,
    pub budget: ContextBudgetInfo,
}

// ---------- RedLookup Commands ----------

#[tauri::command]
fn get_redlookup_stats(state: State<'_, AppState>) -> Result<RedLookupStats, String> {
    state.redlookup.stats().map_err(|e| e.to_string())
}

#[tauri::command]
fn sync_redlookup_data(
    state: State<'_, AppState>,
    data_dir: String,
) -> Result<RedLookupStats, String> {
    state
        .redlookup
        .ingest_from_data_dir(&PathBuf::from(data_dir))
        .map_err(|e| e.to_string())
}

#[tauri::command]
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
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_redlookup_namespaces(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state.redlookup.list_namespaces().map_err(|e| e.to_string())
}

#[tauri::command]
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
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "Generated {} RDR3/CFX LuaLS native definitions at {}",
        count,
        out.display()
    ))
}

// ---------- Workspace & File CRUD Commands ----------

#[tauri::command]
fn list_directory(path: String, depth: Option<usize>) -> Result<Vec<FileNode>, String> {
    read_dir_tree(&PathBuf::from(path), depth.unwrap_or(2)).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_workspace_files_cmd(root_path: String, limit: Option<usize>) -> Vec<QuickFileEntry> {
    list_all_workspace_files(&PathBuf::from(root_path), limit.unwrap_or(2500))
}

#[tauri::command]
fn read_file(path: String) -> Result<String, String> {
    read_text_file(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_file_as_data_url(path: String) -> Result<String, String> {
    read_file_data_url(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_file(path: String, content: String) -> Result<(), String> {
    write_text_file(&PathBuf::from(path), &content).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_file_cmd(path: String, content: Option<String>) -> Result<(), String> {
    create_new_file(&PathBuf::from(path), content.as_deref().unwrap_or(""))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_folder_cmd(path: String) -> Result<(), String> {
    create_new_folder(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn rename_path_cmd(from: String, to: String) -> Result<(), String> {
    rename_entry(&PathBuf::from(from), &PathBuf::from(to)).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_path_cmd(path: String) -> Result<(), String> {
    delete_entry(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_in_explorer_cmd(path: String) -> Result<(), String> {
    reveal_in_os_explorer(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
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

#[tauri::command]
fn replace_workspace_text_cmd(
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
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn scaffold_resource_cmd(
    workspace_root: String,
    name: String,
    framework: String,
    template: String,
) -> Result<ScaffoldResult, String> {
    scaffold_redm_resource(&PathBuf::from(workspace_root), &name, &framework, &template)
        .map_err(|e| e.to_string())
}

// ---------- Analyzer Commands ----------

#[tauri::command]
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
        .map_err(|e| e.to_string())?;
    Ok(FileInspection {
        diagnostics,
        symbols,
        context,
    })
}

#[tauri::command]
fn format_document_cmd(
    file_path: String,
    content: String,
    indent_size: Option<usize>,
) -> String {
    format_document(&file_path, &content, indent_size.unwrap_or(4))
}

#[tauri::command]
fn scan_workspace(
    state: State<'_, AppState>,
    root_path: String,
) -> Result<WorkspaceAnalysis, String> {
    Ok(analyze_workspace(
        &PathBuf::from(root_path),
        Some(&state.redlookup),
    ))
}

#[tauri::command]
fn discover_local_redm_workspaces() -> Vec<DetectedServerPath> {
    let mut found = Vec::new();
    if let Some(home) = dirs::home_dir() {
        let candidates = [
            ("FeatherServer", home.join("RedM").join("FeatherServer")),
            ("VorpServer", home.join("RedM").join("VorpServer")),
            ("feather-menu", home.join("Development").join("feather-menu")),
            ("bcc-craft", home.join("RedM").join("bcc-craft")),
            ("bcc-camp", home.join("Development").join("bcc-camp")),
            ("bcc-law", home.join("Development").join("bcc-law")),
        ];
        for (label, path) in candidates {
            if path.is_dir() {
                found.push(DetectedServerPath {
                    label: label.to_string(),
                    path: path.to_string_lossy().to_string(),
                });
            }
        }
    }
    found
}

// ---------- Phase 2: 4-Tier RedM HMR Commands ----------

#[tauri::command]
fn get_hmr_status(state: State<'_, AppState>) -> HmrStatus {
    state.hmr.status()
}

#[tauri::command]
fn get_hmr_logs(state: State<'_, AppState>) -> Vec<HmrLogLine> {
    state.hmr.recent_logs()
}

#[tauri::command]
fn clear_hmr_logs(state: State<'_, AppState>) {
    state.hmr.clear_logs();
}

#[tauri::command]
fn install_scout_hmr_cmd(
    state: State<'_, AppState>,
    workspace_root: String,
) -> Result<String, String> {
    state
        .hmr
        .install_companion(&PathBuf::from(workspace_root))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn start_fxserver_cmd(
    state: State<'_, AppState>,
    workspace_root: String,
    fxserver_bin: Option<String>,
) -> Result<String, String> {
    state
        .hmr
        .start_fxserver(&PathBuf::from(workspace_root), fxserver_bin.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn stop_fxserver_cmd(state: State<'_, AppState>) -> Result<String, String> {
    state.hmr.stop_fxserver().map_err(|e| e.to_string())
}

#[tauri::command]
fn send_fxserver_cmd(state: State<'_, AppState>, command: String) -> Result<(), String> {
    state
        .hmr
        .send_fxserver_command(&command)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn trigger_hmr_for_file(
    state: State<'_, AppState>,
    file_path: String,
    content: String,
    dependents: Option<Vec<String>>,
) -> Result<Option<HmrJob>, String> {
    let p = PathBuf::from(&file_path);
    let Some(res_name) = find_owning_resource(&p) else {
        return Ok(None);
    };
    let lower = p
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    if lower == "config.lua" && state.hmr.status().companion_connected {
        let job = state.hmr.queue_hot_patch(res_name, lower, content);
        return Ok(Some(job));
    }

    let job = state
        .hmr
        .queue_reload(res_name, dependents.unwrap_or_default());
    Ok(Some(job))
}

#[tauri::command]
fn simulate_lua_cmd(
    state: State<'_, AppState>,
    file_path: String,
    content: String,
) -> SimResult {
    let p = PathBuf::from(&file_path);
    let res_name = find_owning_resource(&p).unwrap_or_else(|| "scout_playground".into());
    let fname = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "script.lua".into());
    run_headless_lua(&res_name, &fname, &content, Some(&state.redlookup))
}

// ---------- Phase 3: Bleeding-Edge Scout Agent Harness, Memory, Skills, Checkpoints & Qwen3.5 SLM ----------

#[tauri::command]
fn check_ai_providers_cmd(mcp_url: Option<String>) -> ProviderHealth {
    check_providers_health(mcp_url.as_deref())
}

/// Ask the chosen cloud provider which models this key can use (network call).
#[tauri::command]
async fn list_cloud_models_cmd(
    provider: String,
    api_key: Option<String>,
    base_url: Option<String>,
) -> Result<Vec<harness::models::CloudModel>, String> {
    tokio::task::spawn_blocking(move || {
        harness::models::list_cloud_models(&provider, api_key.as_deref(), base_url.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_scout_agent_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    request: AgentTurnRequest,
) -> Result<AgentTurnResponse, String> {
    let services = HarnessServices {
        redlookup: state.redlookup.clone(),
        hmr: state.hmr.clone(),
        memory: state.memory.clone(),
        checkpoints: state.checkpoints.clone(),
    };
    tokio::task::spawn_blocking(move || {
        run_agent_turn(request, &services, &|ev| {
            let _ = app.emit("scout-agent-event", ev);
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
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
#[tauri::command]
fn list_memories_cmd(
    state: State<'_, AppState>,
    workspace_root: Option<String>,
) -> Result<Vec<MemoryEntry>, String> {
    state
        .memory
        .list_memories(workspace_root.as_deref(), 50)
        .map_err(|e| e.to_string())
}

#[tauri::command]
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
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_memory_cmd(
    state: State<'_, AppState>,
    id: i64,
    workspace_root: Option<String>,
) -> Result<bool, String> {
    state
        .memory
        .delete_memory(id, workspace_root.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn read_scout_md_cmd(workspace_root: String) -> Option<String> {
    MemoryEngine::read_scout_md(Path::new(&workspace_root))
}

#[tauri::command]
fn save_scout_md_cmd(workspace_root: String, content: String) -> Result<String, String> {
    MemoryEngine::save_scout_md(Path::new(&workspace_root), &content).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_episodic_sessions_cmd(workspace_root: Option<String>) -> Vec<SessionSummary> {
    MemoryEngine::list_sessions(workspace_root.as_deref(), 20)
}

// Skills IPC Commands (Progressive-Disclosure SKILL.md)
#[tauri::command]
fn list_skills_cmd(workspace_root: Option<String>) -> Vec<SkillSummary> {
    list_skill_summaries(workspace_root.as_deref())
}

#[tauri::command]
fn read_skill_cmd(workspace_root: Option<String>, name: String) -> Option<ScoutSkill> {
    load_skill_by_name(workspace_root.as_deref(), &name)
}

#[tauri::command]
fn create_workspace_skill_cmd(
    workspace_root: String,
    name: String,
    description: String,
    body: String,
) -> Result<String, String> {
    create_workspace_skill(Path::new(&workspace_root), &name, &description, &body)
        .map_err(|e| e.to_string())
}

// Checkpoint IPC Commands (1-Click Undo / Revert)
#[tauri::command]
fn list_checkpoints_cmd(state: State<'_, AppState>) -> Vec<CheckpointSummary> {
    state.checkpoints.list()
}

#[tauri::command]
fn get_checkpoint_diff_cmd(
    state: State<'_, AppState>,
    checkpoint_id: String,
) -> Result<CheckpointDiff, String> {
    state
        .checkpoints
        .diff(&checkpoint_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn revert_checkpoint_cmd(
    state: State<'_, AppState>,
    checkpoint_id: String,
) -> Result<String, String> {
    state
        .checkpoints
        .revert(&checkpoint_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_redlookup_mcp_tools_cmd(mcp_url: String) -> Result<serde_json::Value, String> {
    call_redlookup_mcp(&mcp_url, "tools/list", serde_json::json!({})).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_slm_status_cmd(state: State<'_, AppState>) -> SlmStatus {
    state.slm.status()
}

#[tauri::command]
fn start_slm_cmd(
    state: State<'_, AppState>,
    model_path: Option<String>,
) -> Result<SlmStatus, String> {
    state
        .slm
        .start_local_slm(model_path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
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
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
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
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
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
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

// ---------- Phase 4: Visual Git, Escrow Validator & Release Zip Packager ----------

#[tauri::command]
fn git_status_cmd(workspace_root: String) -> Result<GitStatusSummary, String> {
    git_status(Path::new(&workspace_root)).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_diff_cmd(workspace_root: String, rel_path: Option<String>) -> Result<String, String> {
    git_diff(Path::new(&workspace_root), rel_path.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_stage_cmd(
    workspace_root: String,
    rel_path: String,
    unstage: Option<bool>,
) -> Result<String, String> {
    git_stage(Path::new(&workspace_root), &rel_path, unstage.unwrap_or(false))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn git_commit_cmd(workspace_root: String, message: String) -> Result<String, String> {
    git_commit(Path::new(&workspace_root), &message).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_setup_info_cmd(workspace_root: String) -> Result<GitSetupInfo, String> {
    git_setup_info(Path::new(&workspace_root)).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_init_cmd(workspace_root: String) -> Result<String, String> {
    git_init(Path::new(&workspace_root)).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_set_identity_cmd(workspace_root: String, name: String, email: String) -> Result<(), String> {
    git_set_identity(Path::new(&workspace_root), &name, &email).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_set_remote_cmd(workspace_root: String, url: String) -> Result<String, String> {
    git_set_remote(Path::new(&workspace_root), &url).map_err(|e| e.to_string())
}

// Push / pull talk to the network (and may wait on a sign-in window), so they run off the UI thread.
#[tauri::command]
async fn git_push_cmd(workspace_root: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        git_push(Path::new(&workspace_root)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn git_pull_cmd(workspace_root: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        git_pull(Path::new(&workspace_root)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn audit_release_cmd(target_dir: String) -> Result<ReleaseAuditReport, String> {
    audit_release(Path::new(&target_dir)).map_err(|e| e.to_string())
}

#[tauri::command]
fn package_resource_zip_cmd(
    target_dir: String,
    out_zip_path: Option<String>,
) -> Result<PackageZipResult, String> {
    let out_p = out_zip_path.as_deref().map(Path::new);
    package_resource_zip(Path::new(&target_dir), out_p).map_err(|e| e.to_string())
}

// ---------- App Bootstrap ----------

fn app_data_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("scout-ide")
}

fn find_local_redlookup_data_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [dir.join("data"), dir.join("redlookup-data")] {
                if candidate.is_dir() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let p = home
            .join("Development")
            .join("redlookup")
            .join("public")
            .join("data");
        if p.is_dir() {
            return Some(p);
        }
    }
    let rel = PathBuf::from("..").join("redlookup").join("public").join("data");
    if rel.is_dir() {
        return Some(rel);
    }
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_root = app_data_root();
    let _ = std::fs::create_dir_all(&data_root);

    let engine = Arc::new(
        RedLookupEngine::open(data_root.join("redlookup.db"))
            .expect("Failed to initialize RedLookup SQLite FTS5 engine"),
    );

    let needs_initial_ingest = engine.stats().map(|s| s.total).unwrap_or(0) == 0;
    let initial_data_dir = if needs_initial_ingest {
        find_local_redlookup_data_dir()
    } else {
        None
    };

    let memory = MemoryEngine::open(data_root.join("memory.db"))
        .expect("Failed to initialize Scout 4-pillar Memory SQLite FTS5 engine");

    let state = AppState {
        redlookup: engine.clone(),
        hmr: Arc::new(HmrManager::new()),
        slm: Arc::new(SlmManager::new()),
        memory: Arc::new(memory),
        checkpoints: Arc::new(CheckpointStore::new()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .manage(state)
        .setup(move |app| {
            // App updates: signed installers from the project's GitHub releases.
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            // Non-blocking first-run RedLookup indexing so the native window opens in <200ms!
            if let Some(data_dir) = initial_data_dir {
                let eng = engine.clone();
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    if let Ok(stats) = eng.ingest_from_data_dir(&data_dir) {
                        let _ = handle.emit("scout-redlookup-ready", stats);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_redlookup_stats,
            sync_redlookup_data,
            search_redlookup,
            list_redlookup_namespaces,
            generate_luals_definitions,
            list_directory,
            list_workspace_files_cmd,
            read_file,
            read_file_as_data_url,
            save_file,
            create_file_cmd,
            create_folder_cmd,
            rename_path_cmd,
            delete_path_cmd,
            reveal_in_explorer_cmd,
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
            install_scout_hmr_cmd,
            start_fxserver_cmd,
            stop_fxserver_cmd,
            send_fxserver_cmd,
            trigger_hmr_for_file,
            simulate_lua_cmd,
            check_ai_providers_cmd,
            run_scout_agent_cmd,
            list_cloud_models_cmd,
            compact_agent_history_cmd,
            list_memories_cmd,
            save_memory_cmd,
            delete_memory_cmd,
            read_scout_md_cmd,
            save_scout_md_cmd,
            list_episodic_sessions_cmd,
            list_skills_cmd,
            read_skill_cmd,
            create_workspace_skill_cmd,
            list_checkpoints_cmd,
            get_checkpoint_diff_cmd,
            revert_checkpoint_cmd,
            list_redlookup_mcp_tools_cmd,
            get_slm_status_cmd,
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
            git_init_cmd,
            git_set_identity_cmd,
            git_set_remote_cmd,
            git_push_cmd,
            git_pull_cmd,
            audit_release_cmd,
            package_resource_zip_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Scout IDE");
}
