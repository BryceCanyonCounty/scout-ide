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

export interface WorkspaceAnalysis {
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
}

export interface HmrJob {
  id: number;
  kind: string;
  resource: string;
  file?: string | null;
  code?: string | null;
  dependents: string[];
  /** Set when `kind` is "rejected": why the reload was refused. */
  error?: string | null;
}

export interface HmrLogLine {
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
  tool: string;
  args: string;
  summary: string;
  ok: boolean;
}

export interface AgentStreamEvent {
  kind: 'status' | 'tool_start' | 'tool_done' | 'verify' | 'checkpoint' | 'compacted' | 'done';
  message: string;
  tool?: string | null;
  ok?: boolean | null;
}

export interface CheckpointSummary {
  id: string;
  path: string;
  existed: boolean;
  timestamp: string;
  tool: string;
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
  kind: 'file' | 'native' | 'diagnostics' | 'map';
  label: string;
  content: string;
}

export interface AgentTurnRequest {
  provider: string;
  base_url?: string | null;
  model: string;
  api_key?: string | null;
  workspace_root?: string | null;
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
}

export interface ReleaseAuditIssue {
  severity: 'error' | 'warning' | 'info' | string;
  category: string;
  message: string;
  file_path: string;
  line: number;
}

export interface ReleaseAuditReport {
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
  zip_path: string;
  files_included: number;
  size_bytes: number;
}

export interface AgentTurnResponse {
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

export interface SlmStatus {
  running: boolean;
  port: number;
  endpoint: string;
  model_path?: string | null;
  model_tier: string;
  model_present: boolean;
  llama_server_present: boolean;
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

  async saveFile(path: string, content: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('save_file', { path, content });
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

  async sendFxServerCmd(command: string): Promise<void> {
    return invoke<void>('send_fxserver_cmd', { command });
  },

  async triggerHmrForFile(
    filePath: string,
    content: string,
    dependents: string[] = []
  ): Promise<HmrJob | null> {
    if (!isTauriRuntime()) return null;
    return invoke<HmrJob | null>('trigger_hmr_for_file', { filePath, content, dependents });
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
        { name: 'redm-zero-relog-hmr', description: 'Complete onResourceStop entity/prompt/blip/NUI cleanup and config hot-patching.', triggers: ['hmr'], source: 'builtin' },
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
  async revertCheckpoints(checkpointIds: string[]): Promise<string[]> {
    return invoke<string[]>('revert_checkpoints_cmd', { checkpointIds });
  },

  /** The Stop button: the running Scout turn ends at its next check and keeps what it did. */
  async stopScoutAgent(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>('stop_scout_agent_cmd');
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
  async slmInstall(): Promise<SlmStatus> {
    return invoke<SlmStatus>('slm_install_cmd');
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

  async packageResourceZip(targetDir: string, outZipPath?: string | null): Promise<PackageZipResult> {
    if (!isTauriRuntime()) throw new Error('Zip packaging requires desktop app runtime.');
    return invoke<PackageZipResult>('package_resource_zip_cmd', {
      targetDir,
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
      if (entry.params_json) params = JSON.parse(entry.params_json);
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
