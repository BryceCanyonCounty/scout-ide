import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import { open as openInBrowser } from '@tauri-apps/plugin-shell';

/** Friendly error raised whenever a desktop-only command is used outside the Scout IDE desktop app. */
export class DesktopOnlyError extends Error {
  constructor(cmd: string) {
    super(`This action needs the Scout IDE desktop app (${cmd}).`);
    this.name = 'DesktopOnlyError';
  }
}

function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    return Promise.reject(new DesktopOnlyError(cmd));
  }
  return tauriInvoke<T>(cmd, args);
}

/** Human-friendly message for any thrown value (never shows raw TypeErrors to users). */
export function friendlyError(err: unknown): string {
  if (err instanceof DesktopOnlyError) return err.message;
  const msg = err instanceof Error ? err.message : String(err);
  if (/reading 'invoke'|__TAURI|ipc/i.test(msg)) return 'This action needs the Scout IDE desktop app.';
  return msg.replace(/^Error:\s*/, '');
}

export interface RedLookupEntry {
  id: number;
  kind: 'object' | 'ped' | 'vehicle' | 'blip' | 'control' | 'native';
  name: string;
  camel_name?: string | null;
  namespace?: string | null;
  hash_hex: string;
  hash_signed?: number | null;
  hash_unsigned?: number | null;
  key_hint?: string | null;
  apiset?: string | null;
  build?: string | null;
  image?: string | null;
  description?: string | null;
  params_json?: string | null;
  return_type?: string | null;
  examples_json?: string | null;
  extra_json?: string | null;
}

export interface RedLookupStats {
  total: number;
  objects: number;
  peds: number;
  natives: number;
  controls: number;
  blips: number;
  vehicles: number;
  db_path: string;
  source_dir?: string | null;
  origin?: string | null;
  updated?: string | null;
  retained_controls?: number;
}

export interface Diagnostic {
  code: string;
  severity: 'error' | 'warning' | 'info';
  category: string;
  message: string;
  suggestion?: string | null;
  file_path: string;
  line: number;
  col: number;
  end_col: number;
}

export interface SymbolResolution {
  token: string;
  entry?: RedLookupEntry | null;
}

export interface FileInspection {
  diagnostics: Diagnostic[];
  symbols: SymbolResolution[];
  context: string;
}

export interface EventNode {
  name: string;
  kind: string;
  resource: string;
  file_path: string;
  line: number;
  context: string;
}

export interface ResourceInfo {
  name: string;
  path: string;
  category?: string | null;
  game?: string | null;
  has_rdr3_warning: boolean;
  lua54: boolean;
  has_nui: boolean;
  has_stream: boolean;
  dependencies: string[];
  file_count: number;
}

export interface FrameworkBadge {
  id: string;
  label: string;
  version_hint?: string | null;
  resources: string[];
}

export interface WorkspaceSymbol {
  name: string; kind: string; file_path: string; resource: string; line: number; owner: string; detail: string;
}
export interface WorkspaceAnalysis {
  symbols?: WorkspaceSymbol[];
  root_path: string;
  workspace_kind?: 'server' | 'resource' | 'folder';
  parent_server_root?: string | null;
  frameworks: FrameworkBadge[];
  resources: ResourceInfo[];
  events: EventNode[];
  diagnostics: Diagnostic[];
  total_files: number;
}

export interface FileNode {
  name: string;
  path: string;
  is_dir: boolean;
  context?: string | null;
  children?: FileNode[] | null;
}

export interface QuickFileEntry {
  name: string;
  path: string;
  rel_path: string;
  context: string;
}

export interface DetectedServerPath {
  label: string;
  path: string;
  kind: 'server' | 'resource';
}

export interface SearchHit {
  file_path: string;
  file_name: string;
  line: number;
  col: number;
  preview: string;
  context: string;
}

export interface ReplaceResult {
  files_changed: number;
  replacements: number;
  changed_paths: string[];
  /** Files that matched but could not be changed, with the reason. */
  failed: { path: string; reason: string }[];
  /** Pass these to `revertCheckpoints` to undo the whole replace. */
  checkpoint_ids: string[];
}

export interface ScaffoldResult {
  resource_dir: string;
  entry_file: string;
  created_files: string[];
  /** The server.cfg that `ensure <name>` was added to, so the script starts with the server. */
  added_to_server_cfg?: string | null;
}

/**
 * What happened to a Live Reload request:
 * - delivered: handed to the running server (it reloads within about a second);
 * - queued: no server is connected yet; it reloads if one connects within a minute;
 * - failed: it could not be sent (`error` says why, starting with "Could not");
 * - dropped: too many reloads were already waiting, so this one was not kept.
 */
export type HmrReloadOutcome = 'delivered' | 'queued' | 'failed' | 'dropped';

export interface HmrJob {
  id: number;
  /** "reload_resource", or "rejected" when the reload was refused before anything was sent. */
  kind: string;
  resource: string;
  file?: string | null;
  dependents: string[];
  /** Plain-language reason when the reload was refused, failed or dropped. */
  error?: string | null;
  outcome: HmrReloadOutcome;
}

/** Where RedM is. `frozen_for_secs` is set when it stopped loading before joining a server. */
export interface RedmState {
  open: boolean;
  joined: boolean;
  frozen_for_secs: number | null;
  /** It was on a server and lost it (the server stopped, restarted or dropped the player). */
  left_server: boolean;
}

export interface HmrLogLine {
  seq?: number;
  timestamp: string;
  source: string;
  level: string;
  message: string;
}

export interface HmrStatus {
  bridge_port: number;
  bridge_running: boolean;
  companion_connected: boolean;
  fxserver_running: boolean;
  fxserver_pid?: number | null;
  queued_jobs: number;
  last_poll_age_secs?: number | null;
  /** A server is reaching Live Reload with an old copy (no or wrong token): run the install again. */
  companion_needs_update?: boolean;
}

export interface SimLog {
  level: string;
  message: string;
}

export interface SimNativeCall {
  hash: string;
  resolved_name?: string | null;
  verified: boolean;
  args: string;
}

export interface SimEventCall {
  direction: string;
  name: string;
  args: string;
}

export interface SimTimelineEvent {
  at_us: number;
  kind: string;
  label: string;
  detail: string;
  duration_us: number;
}

export interface SimResmonProfile {
  estimated_ms: number;
  rating: string;
  thread_count: number;
  wait_zero_ticks: number;
  min_wait_ms: number;
  avg_wait_ms: number;
  native_calls: number;
  event_calls: number;
  sql_calls: number;
  advice: string[];
}

export interface SimResult {
  scope?:import('@/core/studio/simulation').RunScope
  evidence?:import('@/core/studio/simulation').SimEvidence
  ok: boolean;
  duration_ms: number;
  logs: SimLog[];
  events: SimEventCall[];
  natives: SimNativeCall[];
  sql_queries: string[];
  timeline: SimTimelineEvent[];
  resmon: SimResmonProfile;
  error?: string | null;
}

export interface AgentMessage {
  role: 'user' | 'assistant' | 'system';
  content: string;
}

export interface AgentToolTrace {
  observation?: {
    side: string
    kind?: string
    name?: string
    inputs?: unknown[]
    loaded: string[] | null
    observations: import('@/core/studio/simulation').Observation[] | null
    omitted?: number
    revision: string
    source: string
    staged: boolean
    executed?: boolean
    error?: string | null
  }
  tool: string;
  args: string;
  summary: string;
  ok: boolean;
}

export interface AgentStreamEvent {
  /**
   * `approval`: a step needs the user's OK; `message` says what, `tool` is the question's id
   * (answer it with `answerScoutApproval`). `approval_done`: that question is closed.
   */
  kind:
    | 'status'
    | 'tool_start'
    | 'tool_done'
    | 'verify'
    | 'checkpoint'
    | 'compacted'
    | 'done'
    | 'approval'
    | 'approval_done';
  message: string;
  tool?: string | null;
  ok?: boolean | null;
  /** The run this event belongs to (the `run_id` sent with the request). */
  run_id?: string;
}

export interface CheckpointSummary {
  id: string;
  path: string;
  existed: boolean;
  timestamp: string;
  tool: string;
  /** Already put back, by undoing this change or an earlier change to the same file. */
  undone?: boolean;
}

/** What one undo did: the file put back, and every change now undone with it. */
export interface RevertOutcome {
  path: string;
  undone_ids: string[];
}

export interface CheckpointDiff {
  id: string;
  path: string;
  existed: boolean;
  before_content: string;
  after_content: string;
  timestamp: string;
  tool: string;
}

export interface ContextBudgetInfo {
  estimated_tokens: number;
  max_tokens: number;
  usage_pct: number;
  compacted: boolean;
}

export interface MemoryEntry {
  id: number;
  workspace_key: string;
  category: string;
  title: string;
  content: string;
  tags: string;
  updated_at: string;
  hit_count: number;
}

export interface SessionSummary {
  id: string;
  updated_at: string;
  turns: number;
  preview: string;
}

export interface SkillSummary {
  name: string;
  description: string;
  triggers: string[];
  source: 'builtin' | 'workspace' | string;
  path?: string | null;
}

export interface ScoutSkill extends SkillSummary {
  body: string;
}

export interface AttachedContext {
  /** files / folder / resource travel as `paths` and are packed when the message is sent. */
  kind: 'files' | 'folder' | 'resource' | 'native' | 'diagnostics' | 'map';
  label: string;
  content: string;
  /** Paths relative to the open folder ("." is the folder itself). */
  paths?: string[] | null;
}

export interface ContextAttachmentInfo {
  files: number;
  text_files: number;
  text_bytes: number;
  capped: boolean;
}

export interface AgentTurnRequest {
  action_plan?: {versions:Record<string,string>;client:string[];server:string[];revision:string;buffers:Record<string,string>;manifest:string}
  tool_scope?: 'all'|'focused'|'chat'
  seed?:number
  provider: string;
  base_url?: string | null;
  model: string;
  api_key?: string | null;
  workspace_root?: string | null;
  /** The server Scout starts when it tests in game. */
  server_root?: string | null;
  active_file_path?: string | null;
  active_file_content?: string | null;
  selected_text?: string | null;
  redlookup_mcp_url?: string | null;
  session_id?: string | null;
  execution_mode?: 'build' | 'plan';
  thinking_mode?: 'fast' | 'deep';
  enabled_skills?: string[] | null;
  attached_context?: AttachedContext[] | null;
  history: AgentMessage[];
  prompt: string;
  /** Picked by the caller: Stop names it, and progress events carry it. */
  run_id?: string | null;
  /** 'panel' for the chat panel (one run at a time, can ask the user for OKs). */
  origin?: 'review-panel' | 'panel' | 'inline' | 'release' | null;
  /** Send the whole open file, uncut (inline edit of a whole file). */
  full_file?: boolean | null;
}

export interface GitFileChange {
  path: string;
  code: string;
  staged: boolean;
  unstaged: boolean;
  untracked: boolean;
}

export interface GitCommitItem {
  hash: string;
  subject: string;
  author: string;
  relative_date: string;
}

export interface GitStatusSummary {
  is_git_repo: boolean;
  branch: string;
  files: GitFileChange[];
  commits: GitCommitItem[];
}

/** What the "Connect to GitHub" checklist needs: what is done, and what is still missing. */
export interface GitSetupInfo {
  git_installed: boolean;
  git_version: string;
  is_git_repo: boolean;
  branch: string;
  user_name: string;
  user_email: string;
  remote_url: string;
  has_commits: boolean;
  has_upstream: boolean;
  ahead: number;
  behind: number;
  /** Parsed from the repository address; empty when there is none or it has no owner/repo. */
  remote_host: string;
  remote_owner: string;
  remote_repo: string;
  /** The address names a real repository (owner and repo present). */
  remote_usable: boolean;
  /** The repository belongs to someone else (a known framework/Cfx org, or none of the recent commits are the user's). */
  remote_looks_foreign: boolean;
  /** How many of the last 200 commits were made with the configured email. */
  own_commit_count: number;
  /** The open folder is the top of its repository, not a subfolder of another one. */
  workspace_is_repo_root: boolean;
  /** Top folder of the repository around the open folder's parent (the server around a script), if any. */
  enclosing_repo: string;
  enclosing_repo_ignores: boolean;
  /** "owner/repo" kept as `upstream` after Make It Your Own. */
  kept_upstream: string;
}

/** One script (resource) in the open folder and whether it has its own repository. */
export interface ScriptRepoInfo {
  name: string;
  path: string;
  rel_path: string;
  is_workspace_root: boolean;
  has_own_repo: boolean;
  remote_owner: string;
  remote_repo: string;
  /** The open folder's repository still tracks this script although it has its own history. */
  parent_tracks: boolean;
}

export interface ScriptRepoList {
  workspace_is_repo: boolean;
  scripts: ScriptRepoInfo[];
}

const MINE_KEY = 'scout.git.markedMine:';

/** The user said this folder's repository really is theirs, so the "copy of someone else's" warning stays hidden. */
export function isRemoteMarkedMine(workspaceRoot: string, remoteUrl: string): boolean {
  try {
    return Boolean(remoteUrl) && localStorage.getItem(MINE_KEY + workspaceRoot) === remoteUrl;
  } catch {
    return false;
  }
}

export function markRemoteMine(workspaceRoot: string, remoteUrl: string): void {
  try {
    localStorage.setItem(MINE_KEY + workspaceRoot, remoteUrl);
  } catch {
    /* storage unavailable: the warning just comes back next time */
  }
}

/** Git setup state in plain terms, shared by the Ship screen and Settings. */
export function gitRemoteState(info: GitSetupInfo | null, workspaceRoot: string | null) {
  const hasRemote = Boolean(info?.remote_url);
  const foreign = Boolean(
    info?.remote_looks_foreign && hasRemote && !(workspaceRoot && isRemoteMarkedMine(workspaceRoot, info.remote_url))
  );
  const shortName = info?.remote_owner && info.remote_repo ? `${info.remote_owner}/${info.remote_repo}` : '';
  const foreignName =
    shortName || (info?.remote_host ? `someone else's repository on ${info.remote_host}` : "someone else's repository");
  return {
    /** Connected to a real repository that is the user's own: Push and Pull can work. */
    connected: Boolean(hasRemote && info?.remote_usable && !foreign),
    foreign,
    /** An address is saved but it has no owner/repo, so it can't be used. */
    unusable: Boolean(hasRemote && !info?.remote_usable),
    shortName,
    foreignName,
  };
}

export interface ReleaseAuditIssue {
  severity: 'error' | 'warning' | 'info' | string;
  category: string;
  message: string;
  file_path: string;
  line: number;
}

export interface StartupPlan {
  config_path: string
  action: 'add' | 'remove'
  token: string
  lines: string[]
  includes_other_files: boolean
  absent_dependencies: string[]
}
export interface ReleaseAuditReport {
  included: string[]
  excluded: string[]
  version: string
  digest: string
  dependencies: string[]
  migrations: string[]
  target_dir: string;
  resource_name: string;
  score: number;
  file_count: number;
  has_fxmanifest: boolean;
  has_rdr3_warning: boolean;
  has_lua54: boolean;
  has_escrow_ignore: boolean;
  issues: ReleaseAuditIssue[];
}

export interface PackageZipResult {
  digest:string
  archive_sha256:string
  zip_path: string;
  files_included: number;
  size_bytes: number;
}

export interface AgentTurnResponse {
  proposed?: FileEdit[];
  model_notes?: string;
  reply: string;
  traces: AgentToolTrace[];
  edited_files: string[];
  checkpoints: CheckpointSummary[];
  budget: ContextBudgetInfo;
  provider_used: string;
}

export interface CompactionResult {
  history: AgentMessage[];
  budget: ContextBudgetInfo;
}

export interface ProviderHealth {
  redlookup_mcp_online: boolean;
}

/** One file the built-in model install would download. */
export interface SlmDownload {
  name: string;
  url: string;
  size: number;
  sha256: string;
}

/** What pressing Install would fetch right now. A part already on this PC is null. */
export type ModelInstallAction = 'missing' | 'studio_v5' | 'previous';

export interface SlmInstallPlan {
  runtime: SlmDownload | null;
  model: SlmDownload | null;
  /** False while the model is not published for download, so it has to be added by hand. */
  model_downloadable: boolean;
}

export interface SlmInstallProgress {
  part: 'runtime' | 'model';
  phase: 'downloading' | 'verifying' | 'unpacking' | 'done';
  received: number;
  total: number;
}

/** One model a cloud provider offers to the user's key. */
export interface CloudModel {
  /** Exact string sent as `model`. */
  id: string;
  /** Human name when the provider gives one, otherwise the id. */
  label: string;
  /** Context window in tokens, when the provider reports it. */
  context?: number | null;
}

export interface LocalModelProgress {
  generation: number;
  launching: boolean;
  done: number;
  total: number;
}

export interface SlmStatus {
  running: boolean;
  loading?: boolean;
  custom?: boolean;
  release?: {
    studio_active: boolean;
    studio_cached: boolean;
    can_revert: boolean;
    issue: string | null;
  };
  model_sha256?: string | null;
  model_bytes?: number | null;
  model_alias?: string;
  port: number;
  endpoint: string;
  model_path?: string | null;
  model_tier: string;
  model_present: boolean;
  llama_server_present: boolean;
  needs_vc_runtime?: boolean;
  rdr2_running: boolean;
  execution_mode: string;
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

const DEMO_ENTRIES: RedLookupEntry[] = [
  {
    id: 1,
    kind: 'native',
    name: 'UI_PROMPT_REGISTER_BEGIN',
    camel_name: 'UiPromptRegisterBegin',
    namespace: 'HUD',
    hash_hex: '0x04F97DE45A519419',
    apiset: 'client',
    build: '1207',
    description:
      'Registers a new contextual RDR3 UI Prompt handle. Always pair with UiPromptRegisterEnd and clean up on onResourceStop.',
    params_json: '[]',
    return_type: 'Prompt',
  },
  {
    id: 2,
    kind: 'control',
    name: 'INPUT_INTERACT_OPTION1',
    namespace: 'CONTROLS',
    hash_hex: '0x760A9C6F',
    hash_signed: 1980406895,
    hash_unsigned: 1980406895,
    key_hint: 'G',
    apiset: 'client',
    description: 'OnFoot, InteractionLockOn',
  },
  {
    id: 3,
    kind: 'control',
    name: 'INPUT_OPEN_SATCHEL_MENU',
    namespace: 'CONTROLS',
    hash_hex: '0x4CC0E2FE',
    hash_signed: 1287709438,
    hash_unsigned: 1287709438,
    key_hint: 'B',
    apiset: 'client',
    description: 'OnFoot, OnMount, InVehicle',
  },
  {
    id: 4,
    kind: 'ped',
    name: 'a_c_horse_arabian_white',
    hash_hex: '0xC8DA3400',
    hash_signed: -925223936,
    hash_unsigned: 3369743360,
  },
  {
    id: 5,
    kind: 'blip',
    name: 'blip_saloon',
    hash_hex: '0x7003A3FC',
    hash_signed: 1879260108,
    hash_unsigned: 1879260108,
  },
];

let DEMO_MEMORIES: MemoryEntry[] = [
  {
    id: 1,
    workspace_key: 'demo',
    category: 'pitfall',
    title: 'Invisible RedM Ped Fix',
    content: 'Always call Citizen.InvokeNative(0x283978A15512B2FE, ped, true) right after CreatePed.',
    tags: 'ped,rdr3,native',
    updated_at: new Date().toISOString(),
    hit_count: 3,
  },
  {
    id: 2,
    workspace_key: 'demo',
    category: 'framework',
    title: 'VORP Modern Core Export',
    content: 'Use exports.vorp_core:GetCore() instead of legacy TriggerEvent("getCore").',
    tags: 'vorp,lua54',
    updated_at: new Date().toISOString(),
    hit_count: 2,
  },
];

export interface FileEdit { path: string; expected: string | null; content: string }
export interface BatchUndo { restored: string[]; failed: [string, string][] }
export const backend = {
  async getRedLookupStats(): Promise<RedLookupStats> {
    if (!isTauriRuntime()) {
      return {
        total: DEMO_ENTRIES.length,
        objects: 0,
        peds: 1,
        natives: 1,
        controls: 2,
        blips: 1,
        vehicles: 0,
        db_path: 'browser-preview-mode',
        source_dir: null,
      };
    }
    return invoke<RedLookupStats>('get_redlookup_stats');
  },

  /** Reload the RedLookup data. With no folder, the newest copy is downloaded from redlookup.com. */
  async syncRedLookupData(dataDir?: string): Promise<RedLookupStats> {
    return invoke<RedLookupStats>('sync_redlookup_data', { dataDir: dataDir?.trim() || null });
  },

  async searchRedLookup(
    query: string,
    kind?: string,
    namespace?: string,
    limit = 60
  ): Promise<RedLookupEntry[]> {
    if (!isTauriRuntime()) {
      const q = query.trim().toLowerCase();
      return DEMO_ENTRIES.filter((e) => {
        if (kind && kind !== 'all' && e.kind !== kind) return false;
        if (!q) return true;
        return (
          e.name.toLowerCase().includes(q) ||
          (e.camel_name?.toLowerCase().includes(q) ?? false) ||
          e.hash_hex.toLowerCase().includes(q) ||
          (e.key_hint?.toLowerCase().includes(q) ?? false)
        );
      });
    }
    return invoke<RedLookupEntry[]>('search_redlookup', {
      query,
      kind: kind && kind !== 'all' ? kind : null,
      namespace: namespace && namespace !== 'all' ? namespace : null,
      limit,
    });
  },

  async generateLuaLsDefs(workspaceRoot: string): Promise<string> {
    if (!isTauriRuntime()) return 'LuaLS stub generation runs in desktop mode.';
    return invoke<string>('generate_luals_definitions', { workspaceRoot });
  },

  async pickFolderDialog(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const picked = await open({
      directory: true,
      multiple: false,
      title: 'Open RedM Server or Resource Folder',
    });
    return typeof picked === 'string' ? picked : null;
  },

  /** Ask where to save a new file. Resolves with the chosen path, or null when cancelled. */
  async pickSavePath(suggestedName: string, startFolder?: string | null): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const sep = startFolder && startFolder.includes('\\') ? '\\' : '/';
    const picked = await save({
      title: 'Save As',
      defaultPath: startFolder ? `${startFolder.replace(/[\\/]+$/, '')}${sep}${suggestedName}` : suggestedName,
    });
    return typeof picked === 'string' ? picked : null;
  },

  async discoverLocalWorkspaces(): Promise<DetectedServerPath[]> {
    if (!isTauriRuntime()) return [];
    return invoke<DetectedServerPath[]>('discover_local_redm_workspaces');
  },

  async listDirectory(path: string, depth = 2): Promise<FileNode[]> {
    if (!isTauriRuntime()) return [];
    return invoke<FileNode[]>('list_directory', { path, depth });
  },

  /** How big an attachment is before it is sent. Null outside the desktop app. */
  async contextAttachmentInfo(workspaceRoot: string | null, paths: string[]): Promise<ContextAttachmentInfo | null> {
    if (!isTauriRuntime()) return null;
    return invoke<ContextAttachmentInfo>('context_attachment_info_cmd', { workspaceRoot, paths });
  },

  async readInventorySource(rootPath:string,path:string){
    if(!isTauriRuntime())throw new Error('Open a server folder in Scout desktop.')
    return invoke<string>('read_inventory_source',{rootPath,path})
  },

  async listWorkspaceFiles(rootPath: string, limit = 2500): Promise<QuickFileEntry[]> {
    if (!isTauriRuntime()) return [];
    return invoke<QuickFileEntry[]>('list_workspace_files_cmd', { rootPath, limit });
  },

  async readFile(path: string): Promise<string> {
    if (!isTauriRuntime()) return '';
    return invoke<string>('read_file', { path });
  },

  async readFileAsDataUrl(path: string): Promise<string> {
    if (!isTauriRuntime()) return '';
    return invoke<string>('read_file_as_data_url', { path });
  },

  async readOptional(path: string): Promise<string | null> {
    return isTauriRuntime() ? invoke<string | null>('read_optional_file', { path }) : null;
  },

  async commitFiles(edits: FileEdit[], studio = false, reviewRoot?: string, reviewKind?:'scout'|'rename'|'plugin'): Promise<CheckpointSummary[]> {
    return isTauriRuntime() ? invoke('commit_files', { edits, studio, reviewRoot, reviewKind }) : [];
  },

  async saveFile(path: string, content: string, expected: string | null): Promise<void> {
    await backend.commitFiles([{ path, content, expected }]);
  },

  async createFile(path: string, content = ''): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('create_file_cmd', { path, content });
  },

  async createFolder(path: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('create_folder_cmd', { path });
  },

  async renamePath(from: string, to: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('rename_path_cmd', { from, to });
  },

  /** Moves the file or folder to the Recycle Bin. `permanent` deletes it for good instead. */
  async deletePath(path: string, permanent = false): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('delete_path_cmd', { path, permanent });
  },

  async revealInExplorer(path: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('reveal_in_explorer_cmd', { path });
  },

  /** Opens the folder with Scout IDE's own log files, to attach to a bug report. */
  async openLogsFolder(): Promise<void> {
    return invoke<void>('open_logs_folder_cmd');
  },

  /**
   * Writes an error the page did not handle to Scout IDE's log file. The backend leaves out long
   * quoted text and anything shaped like a key, so pass the error as it is.
   */
  async logPageError(message: string, stack: string | null, context: string | null): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('log_page_error_cmd', { message, stack, context });
  },

  /** A folder passed on the command line when Scout IDE was started, if there is one. */
  async launchFolder(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>('launch_folder_cmd');
  },

  async searchWorkspaceText(
    rootPath: string,
    query: string,
    limit = 150,
    caseSensitive = false,
    useRegex = false,
    fileFilter?: string
  ): Promise<SearchHit[]> {
    if (!isTauriRuntime()) return [];
    return invoke<SearchHit[]>('search_workspace_text', {
      rootPath,
      query,
      limit,
      caseSensitive,
      useRegex,
      fileFilter: fileFilter || null,
    });
  },

  async replaceWorkspaceText(
    rootPath: string,
    query: string,
    replacement: string,
    caseSensitive = false,
    useRegex = false,
    fileFilter?: string,
    targetFile?: string
  ): Promise<ReplaceResult> {
    if (!isTauriRuntime()) {
      return { files_changed: 0, replacements: 0, changed_paths: [], failed: [], checkpoint_ids: [] };
    }
    return invoke<ReplaceResult>('replace_workspace_text_cmd', {
      rootPath,
      query,
      replacement,
      caseSensitive,
      useRegex,
      fileFilter: fileFilter || null,
      targetFile: targetFile || null,
    });
  },

  async scaffoldResource(
    workspaceRoot: string,
    name: string,
    framework: string,
    template: string
  ): Promise<ScaffoldResult> {
    return invoke<ScaffoldResult>('scaffold_resource_cmd', {
      workspaceRoot,
      name,
      framework,
      template,
    });
  },

  async inspectLuaFile(filePath: string, content: string): Promise<FileInspection> {
    if (!isTauriRuntime()) {
      const symbols: SymbolResolution[] = DEMO_ENTRIES.filter(
        (e) => content.includes(e.hash_hex) || content.includes(e.name)
      ).map((e) => ({ token: content.includes(e.hash_hex) ? e.hash_hex : e.name, entry: e }));
      const diagnostics: Diagnostic[] = [];
      const lines = content.split('\n');
      lines.forEach((raw, idx) => {
        const t = raw.trim();
        if (t.startsWith('--')) return;
        const lineNo = idx + 1;
        if (t.includes('GetHashKey(')) {
          diagnostics.push({
            code: 'PERF001',
            severity: 'info',
            category: 'idiom',
            message: 'GetHashKey literal evaluates at runtime; prefer Lua 5.4 compile-time backtick hash.',
            suggestion: 'Replace GetHashKey("name") with `name`.',
            file_path: filePath,
            line: lineNo,
            col: 1,
            end_col: Math.max(2, raw.length + 1),
          });
        }
        const mHash = raw.match(/Citizen\.InvokeNative\s*\(\s*(0x[0-9A-Fa-f]{8,16})/);
        if (mHash && !DEMO_ENTRIES.some((e) => e.hash_hex.toLowerCase() === mHash[1].toLowerCase())) {
          diagnostics.push({
            code: 'REDM003',
            severity: 'error',
            category: 'native',
            message: `Unverified native hash ${mHash[1]} — not found in RedLookup RDR3/CFX DB.`,
            suggestion: 'Press Ctrl+K to search verified RDR3 native hashes in RedLookup.',
            file_path: filePath,
            line: lineNo,
            col: Math.max(1, raw.indexOf(mHash[1]) + 1),
            end_col: Math.max(2, raw.indexOf(mHash[1]) + mHash[1].length + 1),
          });
        }
        if (/\bWait\s*\(\s*0\s*\)/.test(t)) {
          diagnostics.push({
            code: 'RESMON001',
            severity: 'warning',
            category: 'performance',
            message: 'Unconditional Wait(0) hurts client resmon; prefer adaptive Wait(sleep).',
            suggestion: 'Use local sleep = 1000 and set sleep = 0 only when near target.',
            file_path: filePath,
            line: lineNo,
            col: Math.max(1, raw.indexOf('Wait') + 1),
            end_col: Math.max(2, raw.length + 1),
          });
        }
      });
      const lowerPath = filePath.replace(/\\/g, '/').toLowerCase();
      const ctx =
        lowerPath.endsWith('fxmanifest.lua') || lowerPath.endsWith('__resource.lua')
          ? 'manifest'
          : lowerPath.includes('config')
            ? 'config'
            : lowerPath.includes('/server/') || lowerPath.includes('sv_') || lowerPath.endsWith('server.lua')
              ? 'server'
              : lowerPath.includes('/shared/') || lowerPath.includes('sh_')
                ? 'shared'
                : 'client';
      return { diagnostics, symbols, context: ctx };
    }
    return invoke<FileInspection>('inspect_lua_file', { filePath, content });
  },

  async formatDocument(filePath: string, content: string, indentSize = 4): Promise<string> {
    if (!isTauriRuntime()) {
      if (filePath.toLowerCase().endsWith('.json')) {
        try {
          return JSON.stringify(JSON.parse(content), null, indentSize) + '\n';
        } catch {
          return content;
        }
      }
      // Browser-preview Lua indent formatter matching Rust backend behavior
      const out: string[] = [];
      let depth = 0;
      const unit = ' '.repeat(indentSize);
      for (const raw of content.replace(/\r\n/g, '\n').split('\n')) {
        const trimmed = raw.trim();
        if (!trimmed) {
          if (out.length && out[out.length - 1] !== '') out.push('');
          continue;
        }
        if (/^(end|else|elseif|until)\b|^\}/.test(trimmed)) {
          depth = Math.max(0, depth - 1);
        }
        out.push(unit.repeat(depth) + trimmed);
        const codeOnly = trimmed.replace(/--.*$/, '').trim();
        const opens =
          (/\b(then|do|repeat)\s*$/.test(codeOnly) ||
            /\bfunction\b[^()]*\([^)]*\)\s*$/.test(codeOnly) ||
            /^else\b/.test(codeOnly) ||
            /\{\s*$/.test(codeOnly)) &&
          !/\bend\s*$/.test(codeOnly);
        if (opens) depth += 1;
      }
      return out.join('\n').trimEnd() + '\n';
    }
    return invoke<string>('format_document_cmd', { filePath, content, indentSize });
  },

  async scanWorkspace(rootPath: string): Promise<WorkspaceAnalysis> {
    if (!isTauriRuntime()) {
      return {
        root_path: rootPath,
        workspace_kind: 'folder',
        parent_server_root: null,
        frameworks: [],
        resources: [],
        events: [],
        diagnostics: [],
        total_files: 0,
      };
    }
    return invoke<WorkspaceAnalysis>('scan_workspace', { rootPath });
  },

  // ---------- Phase 2: 4-Tier RedM HMR ----------

  async getHmrStatus(): Promise<HmrStatus> {
    if (!isTauriRuntime()) {
      return {
        bridge_port: 47321,
        bridge_running: true,
        companion_connected: false,
        fxserver_running: false,
        fxserver_pid: null,
        queued_jobs: 0,
        last_poll_age_secs: null,
        companion_needs_update: false,
      };
    }
    return invoke<HmrStatus>('get_hmr_status');
  },

  async getHmrLogs(): Promise<HmrLogLine[]> {
    if (!isTauriRuntime()) {
      return [
        {
          timestamp: '12:00:00',
          source: 'ide',
          level: 'info',
          message: 'Live Reload needs the Scout IDE desktop app. This browser preview cannot reach your server.',
        },
      ];
    }
    return invoke<HmrLogLine[]>('get_hmr_logs');
  },

  async clearHmrLogs(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('clear_hmr_logs');
  },

  async installScoutHmr(workspaceRoot: string): Promise<string> {
    return invoke<string>('install_scout_hmr_cmd', { workspaceRoot });
  },

  async startFxServer(workspaceRoot: string, fxserverBin?: string): Promise<string> {
    return invoke<string>('start_fxserver_cmd', {
      workspaceRoot,
      fxserverBin: fxserverBin || null,
    });
  },

  async stopFxServer(): Promise<string> {
    return invoke<string>('stop_fxserver_cmd');
  },

  async launchRedm(): Promise<string> {
    return invoke<string>('launch_redm_cmd');
  },
  async redmState(): Promise<RedmState> {
    return invoke<RedmState>('redm_state_cmd');
  },
  async restartRedm(): Promise<string> {
    return invoke<string>('restart_redm_cmd');
  },

  async sendFxServerCmd(command: string): Promise<void> {
    return invoke<void>('send_fxserver_cmd', { command });
  },

  /**
   * Live Reload for a saved file. `content` is ignored (file contents are never sent to the
   * server). Pass `serverRoot` for a script linked to a test server: a script outside that server
   * is linked into it first so the server can load the saved files.
   */
  async triggerHmrForFile(
    filePath: string,
    content: string,
    dependents: string[] = [],
    serverRoot?: string | null
  ): Promise<HmrJob | null> {
    if (!isTauriRuntime()) return null;
    void content;
    return invoke<HmrJob | null>('trigger_hmr_for_file', {
      filePath,
      dependents,
      serverRoot: serverRoot || null,
    });
  },

  async simulateResource(resource:string,task:import('@/core/studio/simulation').Scenario) {
    return invoke<SimResult>('simulate_resource_cmd',{resource,task});
  },

  async simulateLua(filePath: string, content: string): Promise<SimResult> {
    if (!isTauriRuntime()) {
      const threads = (content.match(/\bCreateThread\s*\(/g) ?? []).length;
      const waitZeros = (content.match(/\bWait\s*\(\s*0\s*\)/g) ?? []).length;
      const hashMatches = Array.from(content.matchAll(/Citizen\.InvokeNative\s*\(\s*(0x[0-9A-Fa-f]{8,16})/g));
      const evMatches = Array.from(content.matchAll(/Trigger(?:Server|Client)?Event\s*\(\s*['"]([^'"]+)['"]/g));
      const sqlMatches = Array.from(content.matchAll(/MySQL\.\w+/g));

      const timeline: SimTimelineEvent[] = [];
      let cursorUs = 40;
      if (threads > 0) {
        timeline.push({
          at_us: cursorUs,
          kind: 'thread',
          label: 'CreateThread #1',
          detail: 'Simulated tick cycle',
          duration_us: 320,
        });
        cursorUs += 90;
      }
      const natives: SimNativeCall[] = hashMatches.map((m) => {
        const entry = DEMO_ENTRIES.find((e) => e.hash_hex.toLowerCase() === m[1].toLowerCase());
        const resolved = entry?.camel_name ?? entry?.name ?? null;
        timeline.push({
          at_us: cursorUs,
          kind: 'native',
          label: resolved || m[1],
          detail: m[1],
          duration_us: 45,
        });
        cursorUs += 65;
        return { hash: m[1], resolved_name: resolved, verified: Boolean(entry), args: '' };
      });
      const events: SimEventCall[] = evMatches.map((m) => {
        timeline.push({
          at_us: cursorUs,
          kind: 'event',
          label: `TriggerEvent('${m[1]}')`,
          detail: 'Network dispatch',
          duration_us: 35,
        });
        cursorUs += 55;
        return { direction: 'server', name: m[1], args: '' };
      });
      if (threads > 0) {
        timeline.push({
          at_us: cursorUs,
          kind: 'wait',
          label: waitZeros > 0 ? 'Wait(0ms)' : 'Wait(1000ms)',
          detail: waitZeros > 0 ? 'Every-frame tick yield (0ms)' : 'Adaptive idle sleep (1000ms)',
          duration_us: 25,
        });
      }

      const estMs = +(0.006 + threads * 0.004 + natives.length * 0.003 + waitZeros * 0.052).toFixed(3);
      const rating = estMs <= 0.02 ? 'excellent' : estMs <= 0.06 ? 'good' : estMs <= 0.15 ? 'heavy' : 'critical';

      return {
        ok: true,
        duration_ms: 4,
        logs: [
          ...natives.map((n) => ({
            level: n.verified ? 'native' : 'warn',
            message: n.verified
              ? `InvokeNative ${n.hash} ✓ ${n.resolved_name} ()`
              : `InvokeNative ${n.hash} ⚠ unverified hash`,
          })),
          ...events.map((e) => ({ level: 'event', message: `TriggerServerEvent('${e.name}')` })),
          { level: 'info', message: `${filePath.split(/[\\/]/).pop()} ran with no errors (about ${estMs.toFixed(2)} ms per frame)` },
        ],
        events,
        natives,
        sql_queries: sqlMatches.map(() => 'MySQL.prepare.await(...)'),
        timeline,
        resmon: {
          estimated_ms: estMs,
          rating,
          thread_count: threads,
          wait_zero_ticks: waitZeros,
          min_wait_ms: waitZeros > 0 ? 0 : 1000,
          avg_wait_ms: waitZeros > 0 ? 0 : 1000,
          native_calls: natives.length,
          event_calls: events.length,
          sql_calls: sqlMatches.length,
          advice: [
            waitZeros > 0
              ? `${waitZeros} loop ${waitZeros === 1 ? 'pass runs' : 'passes run'} every frame with Wait(0). Wait longer when the player is far away (for example Wait(1000)) and only use Wait(0) up close.`
              : threads > 0
                ? `Loops rest between passes across ${threads} ${threads === 1 ? 'loop' : 'loops'}, so this should cost almost nothing while idle.`
                : 'No loops running in the background. This script only works when an event fires, which costs nothing while idle.',
            `Called ${natives.length} game ${natives.length === 1 ? 'native' : 'natives'} and ${events.length} ${events.length === 1 ? 'event' : 'events'}.`,
          ],
        },
        error: null,
      };
    }
    return invoke<SimResult>('simulate_lua_cmd', { filePath, content });
  },

  // ---------- Phase 3: Scout Agent Harness, SLM Sidecar & RedLookup MCP ----------

  async checkAiProviders(mcpUrl?: string): Promise<ProviderHealth> {
    if (!isTauriRuntime()) {
      return {
        redlookup_mcp_online: false,
      };
    }
    return invoke<ProviderHealth>('check_ai_providers_cmd', { mcpUrl: mcpUrl || null });
  },

  /** Save a cloud model key, encrypted to this Windows account (see secrets.rs). */
  async saveApiKey(provider: string, key: string): Promise<void> {
    await invoke('save_api_key_cmd', { provider, key });
  },

  async forgetApiKey(provider: string): Promise<void> {
    await invoke('forget_api_key_cmd', { provider });
  },

  /** Which providers have a saved key. The keys themselves never come back to the page. */
  async savedApiKeys(): Promise<string[]> {
    return invoke<string[]>('saved_api_keys_cmd');
  },

  /** Ask the provider which models this key can use. Desktop only: the call is made by the Rust side. */
  async listCloudModels(provider: string, apiKey: string | null, baseUrl: string | null): Promise<CloudModel[]> {
    return invoke<CloudModel[]>('list_cloud_models_cmd', { provider, apiKey, baseUrl });
  },

  async runScoutAgent(request: AgentTurnRequest): Promise<AgentTurnResponse> {
    if (!isTauriRuntime()) {
      return {
        reply:
          "### Scout Harness Ready\n\nI verified `UiPromptRegisterBegin` (`0x04F97DE45A519419`) against RedLookup and loaded the `rdr3-dataview-natives` skill.\n\n```lua\nlocal prompt = Citizen.InvokeNative(0x04F97DE45A519419) -- UiPromptRegisterBegin\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    if prompt and UiPromptIsValid(prompt) then\n        UiPromptDelete(prompt)\n    end\nend)\n```\n\nRun the native desktop app (`./dev.ps1`) for live **Scout 1.0** local inference, BYOK Cloud tool loops, and real file patching with 1-click checkpoint revert.",
        traces: [
          {
            tool: 'load_skill',
            args: '{"name":"rdr3-dataview-natives"}',
            summary: 'Loaded skill `rdr3-dataview-natives` (builtin)',
            ok: true,
          },
          {
            tool: 'redlookup_search',
            args: '{"query":"UiPromptRegisterBegin"}',
            summary: 'Verified RDR3 native hash 0x04F97DE45A519419',
            ok: true,
          },
        ],
        edited_files: [],
        checkpoints: [],
        budget: {
          estimated_tokens: 420,
          max_tokens: 24000,
          usage_pct: 2,
          compacted: false,
        },
        provider_used: `${request.provider} (browser preview)`,
      };
    }
    return invoke<AgentTurnResponse>('run_scout_agent_cmd', { request });
  },

  async compactAgentHistory(
    history: AgentMessage[],
    provider: string,
    force = true
  ): Promise<CompactionResult> {
    if (!isTauriRuntime()) {
      return {
        history: history.slice(-4),
        budget: { estimated_tokens: 280, max_tokens: 24000, usage_pct: 1, compacted: true },
      };
    }
    return invoke<CompactionResult>('compact_agent_history_cmd', { history, provider, force });
  },

  async listMemories(workspaceRoot?: string | null): Promise<MemoryEntry[]> {
    if (!isTauriRuntime()) {
      return [...DEMO_MEMORIES];
    }
    return invoke<MemoryEntry[]>('list_memories_cmd', { workspaceRoot: workspaceRoot || null });
  },

  async saveMemory(
    workspaceRoot: string | null,
    category: string,
    title: string,
    content: string,
    tags = ''
  ): Promise<MemoryEntry> {
    if (!isTauriRuntime()) {
      const entry: MemoryEntry = {
        id: Date.now(),
        workspace_key: 'demo',
        category,
        title,
        content,
        tags,
        updated_at: new Date().toISOString(),
        hit_count: 0,
      };
      DEMO_MEMORIES = [entry, ...DEMO_MEMORIES.filter((m) => m.title.toLowerCase() !== title.toLowerCase())];
      return entry;
    }
    return invoke<MemoryEntry>('save_memory_cmd', {
      workspaceRoot,
      category,
      title,
      content,
      tags,
    });
  },

  async deleteMemory(id: number, workspaceRoot?: string | null): Promise<boolean> {
    if (!isTauriRuntime()) {
      DEMO_MEMORIES = DEMO_MEMORIES.filter((m) => m.id !== id);
      return true;
    }
    return invoke<boolean>('delete_memory_cmd', { id, workspaceRoot: workspaceRoot || null });
  },

  async readScoutMd(workspaceRoot: string): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>('read_scout_md_cmd', { workspaceRoot });
  },

  async saveScoutMd(workspaceRoot: string, content: string): Promise<string> {
    if (!isTauriRuntime()) return 'SCOUT.md (preview)';
    return invoke<string>('save_scout_md_cmd', { workspaceRoot, content });
  },

  async chatHistoryEnabled(workspaceRoot: string | null, enabled?: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return false
    return invoke<boolean>('chat_history_preference_cmd', { workspaceRoot, enabled: enabled ?? null })
  },

  async clearLocalHistory(workspaceRoot: string | null): Promise<number> {
    if (!isTauriRuntime()) return 0
    return invoke<number>('clear_local_chat_history_cmd', { workspaceRoot })
  },

  async listEpisodicSessions(workspaceRoot?: string | null): Promise<SessionSummary[]> {
    if (!isTauriRuntime()) return [];
    return invoke<SessionSummary[]>('list_episodic_sessions_cmd', {
      workspaceRoot: workspaceRoot || null,
    });
  },

  async listSkills(workspaceRoot?: string | null): Promise<SkillSummary[]> {
    if (!isTauriRuntime()) {
      return [
        { name: 'feather-framework', description: 'Feather Core & Feather Menu conventions, { ok, value } contracts, and UI pages.', triggers: ['feather'], source: 'builtin' },
        { name: 'vorp-core', description: 'Modern exports.vorp_core:GetCore(), vorp_inventory, and server callbacks.', triggers: ['vorp'], source: 'builtin' },
        { name: 'bcc-scripts', description: 'bcc-utils prompts, blips, peds, RPCs, and FeatherMenu integration.', triggers: ['bcc'], source: 'builtin' },
        { name: 'rsg-redem', description: 'RSG-Core, RedEM:RP 2023 Reboot, and jo_libs cross-framework bridges.', triggers: ['rsg'], source: 'builtin' },
        { name: 'rdr3-dataview-natives', description: '64-bit RDR3 hashes, DataView 8-byte structs, ResultAs*, invisible ped fix.', triggers: ['dataview'], source: 'builtin' },
        { name: 'redm-nui-studio', description: 'Production NUI bridges, GetParentResourceName(), Esc close, focus safety.', triggers: ['nui'], source: 'builtin' },
        { name: 'redm-security-resmon-audit', description: 'Server-authoritative anti-exploit checks, parameterized oxmysql, 0.00ms resmon.', triggers: ['audit'], source: 'builtin' },
        { name: 'redm-zero-relog-hmr', description: 'Complete onResourceStop cleanup of entities, prompts, blips and NUI, so Live Reload restarts cleanly.', triggers: ['hmr'], source: 'builtin' },
      ];
    }
    return invoke<SkillSummary[]>('list_skills_cmd', { workspaceRoot: workspaceRoot || null });
  },

  async readSkill(name: string, workspaceRoot?: string | null): Promise<ScoutSkill | null> {
    if (!isTauriRuntime()) return null;
    return invoke<ScoutSkill | null>('read_skill_cmd', {
      workspaceRoot: workspaceRoot || null,
      name,
    });
  },

  async createWorkspaceSkill(
    workspaceRoot: string,
    name: string,
    description: string,
    body: string
  ): Promise<string> {
    return invoke<string>('create_workspace_skill_cmd', {
      workspaceRoot,
      name,
      description,
      body,
    });
  },

  async listCheckpoints(): Promise<CheckpointSummary[]> {
    if (!isTauriRuntime()) return [];
    return invoke<CheckpointSummary[]>('list_checkpoints_cmd');
  },

  async getCheckpointDiff(checkpointId: string): Promise<CheckpointDiff> {
    if (!isTauriRuntime()) {
      return {
        id: checkpointId,
        path: 'playground/client/welcome.lua',
        existed: true,
        before_content: '-- Pre-edit checkpoint snapshot\n',
        after_content: '-- Updated by Scout Agent\n',
        timestamp: new Date().toISOString(),
        tool: 'edit_file',
      };
    }
    return invoke<CheckpointDiff>('get_checkpoint_diff_cmd', { checkpointId });
  },

  async revertCheckpoint(checkpointId: string): Promise<string> {
    return invoke<string>('revert_checkpoint_cmd', { checkpointId });
  },

  /** Undo several changes at once (a whole Replace All). Resolves with the files put back. */
  async undoStudio(root:string,checkpointId:string){
    return invoke<string[]>('undo_studio_cmd',{root,checkpointId})
  },

  async revertCheckpoints(checkpointIds: string[]): Promise<BatchUndo> {
    return invoke<BatchUndo>('revert_checkpoints_cmd', { checkpointIds });
  },

  /** The Stop button: the running Scout turn ends at its next check and keeps what it did. */
  async stopScoutAgent(runId?: string | null): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke<boolean>('stop_scout_agent_cmd', { runId: runId ?? null });
  },

  /**
   * Undo one change Scout made. Later changes to the same file are undone with it (the file is
   * put back as it was before this change); `undone_ids` lists every change now undone.
   */
  async undoScoutChange(checkpointId: string): Promise<RevertOutcome> {
    return invoke<RevertOutcome>('undo_scout_change_cmd', { checkpointId });
  },

  /** The user's Allow or Deny for a step Scout asked about. */
  async answerScoutApproval(approvalId: string, allow: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>('answer_scout_approval_cmd', { approvalId, allow });
  },

  async getSlmStatus(): Promise<SlmStatus> {
    if (!isTauriRuntime()) {
      return {
        running: false,
        port: 47322,
        endpoint: 'http://127.0.0.1:47322/v1',
        model_path: null,
        model_tier: 'Scout 1.0',
        model_present: false,
        llama_server_present: false,
        rdr2_running: false,
        execution_mode: 'standby',
      };
    }
    return invoke<SlmStatus>('get_slm_status_cmd');
  },

  async localModelProgress(): Promise<LocalModelProgress | null> {
    return invoke<LocalModelProgress | null>('local_model_progress_cmd');
  },

  async cancelLocalOperation(generation: number): Promise<boolean> {
    return invoke<boolean>('cancel_local_operation_cmd', { generation });
  },

  async inspectInstalledModel(): Promise<SlmStatus> {
    if (!isTauriRuntime()) throw new DesktopOnlyError('inspect_installed_model_cmd');
    return invoke<SlmStatus>('inspect_installed_model_cmd');
  },

  async pickLocalModel(): Promise<string | null> {
    if (!isTauriRuntime()) throw new DesktopOnlyError('select_local_model_cmd');
    const path = await open({
      multiple: false,
      directory: false,
      filters: [{ name: 'Local GGUF model', extensions: ['gguf'] }],
      title: 'Choose a model for this session',
    });
    return typeof path === 'string' ? path : null;
  },

  async selectLocalModel(modelPath: string | null): Promise<SlmStatus> {
    return invoke<SlmStatus>('select_local_model_cmd', { modelPath });
  },

  async startSlm(modelPath?: string): Promise<SlmStatus> {
    return invoke<SlmStatus>('start_slm_cmd', { modelPath: modelPath || null });
  },

  async stopSlm(): Promise<SlmStatus> {
    return invoke<SlmStatus>('stop_slm_cmd');
  },

  /** What installing the built-in model would download, with sizes. */
  async slmInstallPlan(): Promise<SlmInstallPlan> {
    return invoke<SlmInstallPlan>('slm_install_plan_cmd');
  },

  /** Download and install the missing parts. Progress arrives on the `scout-slm-install` event. */
  async slmInstall(action: ModelInstallAction = 'missing'): Promise<SlmStatus> {
    return invoke<SlmStatus>('slm_install_cmd', { action });
  },

  async slmInstallCancel(): Promise<void> {
    return invoke<void>('slm_install_cancel_cmd');
  },

  async fimComplete(
    endpointBase: string,
    model: string,
    prefix: string,
    suffix: string,
    filePath: string,
    apiKey?: string | null
  ): Promise<string> {
    if (!isTauriRuntime()) return '';
    return invoke<string>('slm_fim_complete_cmd', {
      endpointBase,
      model,
      apiKey: apiKey || null,
      prefix,
      suffix,
      filePath,
    });
  },

  async gitStatus(workspaceRoot: string): Promise<GitStatusSummary> {
    if (!isTauriRuntime()) {
      return { is_git_repo: false, branch: 'main', files: [], commits: [] };
    }
    return invoke<GitStatusSummary>('git_status_cmd', { workspaceRoot });
  },

  async gitDiff(workspaceRoot: string, relPath?: string | null): Promise<string> {
    if (!isTauriRuntime()) return 'Git diff requires desktop app runtime.';
    return invoke<string>('git_diff_cmd', { workspaceRoot, relPath: relPath || null });
  },

  async gitStage(workspaceRoot: string, relPath: string, unstage = false): Promise<string> {
    if (!isTauriRuntime()) return '';
    return invoke<string>('git_stage_cmd', { workspaceRoot, relPath, unstage });
  },

  async gitCommit(workspaceRoot: string, message: string): Promise<string> {
    if (!isTauriRuntime()) throw new Error('Git commit requires desktop app runtime.');
    return invoke<string>('git_commit_cmd', { workspaceRoot, message });
  },

  async gitSetupInfo(workspaceRoot: string): Promise<GitSetupInfo> {
    return invoke<GitSetupInfo>('git_setup_info_cmd', { workspaceRoot });
  },

  async gitInit(workspaceRoot: string): Promise<string> {
    return invoke<string>('git_init_cmd', { workspaceRoot });
  },

  async gitSetIdentity(workspaceRoot: string, name: string, email: string): Promise<void> {
    return invoke<void>('git_set_identity_cmd', { workspaceRoot, name, email });
  },

  async gitSetRemote(workspaceRoot: string, url: string): Promise<string> {
    return invoke<string>('git_set_remote_cmd', { workspaceRoot, url });
  },

  /** Sets someone else's repository aside (renamed to `upstream`) so the folder can be connected to the user's own. Returns the new name. */
  async gitMakeOwn(workspaceRoot: string): Promise<string> {
    return invoke<string>('git_make_own_cmd', { workspaceRoot });
  },

  async gitListScripts(workspaceRoot: string): Promise<ScriptRepoList> {
    return invoke<ScriptRepoList>('git_list_scripts_cmd', { workspaceRoot });
  },

  /** Adds `folder` to the .gitignore of the repository around it. Returns a sentence for the user. */
  async gitIgnoreInParentRepo(folder: string): Promise<string> {
    return invoke<string>('git_ignore_in_parent_repo_cmd', { folder });
  },

  async gitPush(workspaceRoot: string): Promise<string> {
    return invoke<string>('git_push_cmd', { workspaceRoot });
  },

  async gitPull(workspaceRoot: string): Promise<string> {
    return invoke<string>('git_pull_cmd', { workspaceRoot });
  },

  /** Opens a web page in the user's default browser (https links only). */
  async openExternal(url: string): Promise<void> {
    if (!/^https:\/\//.test(url)) return;
    if (!isTauriRuntime()) {
      window.open(url, '_blank', 'noopener');
      return;
    }
    await openInBrowser(url);
  },

  async auditRelease(targetDir: string): Promise<ReleaseAuditReport> {
    if (!isTauriRuntime()) {
      return {
        target_dir: targetDir,
        resource_name: 'demo_resource',
        digest:'', dependencies:[], migrations:[], included:[], excluded:[], version:'',
        score: 92,
        file_count: 6,
        has_fxmanifest: true,
        has_rdr3_warning: true,
        has_lua54: true,
        has_escrow_ignore: false,
        issues: [
          {
            severity: 'info',
            category: 'escrow',
            message: "No `escrow_ignore { 'config.lua' }` block found (recommended for Tebex / Keymaster releases)",
            file_path: `${targetDir}/fxmanifest.lua`,
            line: 1,
          },
        ],
      };
    }
    return invoke<ReleaseAuditReport>('audit_release_cmd', { targetDir });
  },

  async practiceCopy(targetDir:string,parent:string,expectedDigest:string) {
    if(!isTauriRuntime()) throw new Error('Use Scout desktop for practice copies.')
    return invoke<string>('practice_copy_cmd',{targetDir,parent,expectedDigest})
  },

  async startupPlan(targetDir:string,expectedDigest:string, applyToken?:string) {
    if(!isTauriRuntime()) throw new Error('Use Scout desktop to manage a test server.')
    return invoke<StartupPlan>('startup_plan_cmd',{targetDir,expectedDigest,applyToken:applyToken??null})
  },

  async packageResourceZip(targetDir: string, expectedDigest:string, outZipPath?: string | null): Promise<PackageZipResult> {
    if (!isTauriRuntime()) throw new Error('Zip packaging requires desktop app runtime.');
    return invoke<PackageZipResult>('package_resource_zip_cmd', {
      targetDir,
      expectedDigest,
      outZipPath: outZipPath || null,
    });
  },
};

export function formatSnippet(
  entry: RedLookupEntry,
  lang: 'lua' | 'js' | 'cs' | 'invoke',
  nativeCase: 'pascal' | 'screaming'
): string {
  if (entry.kind === 'native') {
    const fn = nativeCase === 'pascal' && entry.camel_name ? entry.camel_name : entry.name;
    let params: Array<{ name: string; type: string }> = [];
    try {
      const parsed: unknown = entry.params_json ? JSON.parse(entry.params_json) : null;
      if (Array.isArray(parsed)) params = parsed;
    } catch {
      params = [];
    }
    const argList = params.map((p) => p.name).join(', ');
    if (lang === 'invoke') {
      return argList
        ? `Citizen.InvokeNative(${entry.hash_hex}, ${argList})`
        : `Citizen.InvokeNative(${entry.hash_hex})`;
    }
    if (lang === 'js') return `${fn}(${argList});`;
    if (lang === 'cs')
      return `Function.Call((Hash)${entry.hash_hex}${argList ? ', ' + argList : ''});`;
    return `${fn}(${argList})`;
  }

  if (entry.kind === 'control') {
    if (lang === 'js') return `const ${entry.name} = ${entry.hash_hex}; // [${entry.key_hint ?? '?'}]`;
    if (lang === 'cs')
      return `const uint ${entry.name} = ${entry.hash_hex}; // [${entry.key_hint ?? '?'}]`;
    return `${entry.hash_hex} -- ${entry.name} [${entry.key_hint ?? '?'}]`;
  }

  if (entry.kind === 'blip') {
    if (lang === 'lua' || lang === 'invoke') {
      return `local blip = BlipAddForCoords(1664425300, coords.x, coords.y, coords.z)\nSetBlipSprite(blip, \`${entry.name}\`, true)`;
    }
    return `SetBlipSprite(blip, GetHashKey("${entry.name}"), true);`;
  }

  if (entry.kind === 'ped') {
    if (lang === 'lua' || lang === 'invoke') {
      return `local model = \`${entry.name}\`\nRequestModel(model)\nwhile not HasModelLoaded(model) do Wait(10) end\nlocal ped = CreatePed(model, coords.x, coords.y, coords.z, heading, true, true, false, false)`;
    }
    return `const model = GetHashKey("${entry.name}");`;
  }

  if (entry.kind === 'vehicle') {
    if (lang === 'lua' || lang === 'invoke') {
      return `local model = \`${entry.name}\`\nRequestModel(model)\nwhile not HasModelLoaded(model) do Wait(10) end\nlocal veh = CreateVehicle(model, coords.x, coords.y, coords.z, heading, true, false, false, false)`;
    }
    return `const model = GetHashKey("${entry.name}");`;
  }

  if (lang === 'lua' || lang === 'invoke') {
    return `local obj = CreateObject(\`${entry.name}\`, coords.x, coords.y, coords.z, true, true, false)`;
  }
  return `const obj = CreateObject(GetHashKey("${entry.name}"), coords.x, coords.y, coords.z, true, true, false);`;
}
