<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import {
  FolderOpen,
  Search,
  Files,
  GitBranch,
  AlertTriangle,
  AlertCircle,
  Info,
  X,
  Save,
  Zap,
  Sparkles,
  PanelRight,
  PanelLeft,
  PanelLeftClose,
  PanelBottom,
  Maximize2,
  Columns2,
  ChevronRight,
  ChevronDown,
  ListTree,
  Database,
  Plus,
  Play,
  Square,
  MonitorPlay,
  FilePlus,
  FolderPlus,
  RefreshCw,
  Image as ImageIcon,
  FileCode2,
  Terminal,
  WrapText,
  Download,
  Send,
  Command as CommandIcon,
  Map as MapIcon,
  Workflow,
  Replace,
  ReplaceAll,
  Network,
  Package,
  Blocks,
  Radio,
  Braces,
  Settings as SettingsIcon,
  Diff as DiffIcon,
  Lightbulb,
  FileCog,
  AlignLeft,
  BookOpenText,
  Server,
  PanelsTopLeft,
  Keyboard,
  Boxes,
} from 'lucide-vue-next';
import Scout, { type ScoutMood } from '@/components/scout/Scout.vue';
import WindowControls from '@/components/layout/WindowControls.vue';
import CodeMirrorEditor from '@/components/editor/CodeMirrorEditor.vue';
import RedLookupPalette from '@/components/redlookup/RedLookupPalette.vue';
import RedLookupInspector from '@/components/redlookup/RedLookupInspector.vue';
import FileTreeNode from '@/components/layout/FileTreeNode.vue';
import CustomizeDrawer from '@/components/layout/CustomizeDrawer.vue';
import ImagePreviewTab from '@/components/viewer/ImagePreviewTab.vue';
import NuiPreviewSandbox from '@/components/nui/NuiPreviewSandbox.vue';
import NewResourceWizard from '@/components/wizard/NewResourceWizard.vue';
import ContextMenu, { type ContextMenuItem } from '@/components/layout/ContextMenu.vue';
import CommandPalette, { type IdeCommand, type QuickFileItem } from '@/components/layout/CommandPalette.vue';
import UpdatePrompt from '@/components/layout/UpdatePrompt.vue';
import { checkForAppUpdate, startAppUpdateChecks } from '@/composables/useAppUpdate';
import ScoutAgentPanel from '@/components/agent/ScoutAgentPanel.vue';
import SettingsTab, { type SettingsSection } from '@/components/settings/SettingsTab.vue';
import DiffViewer from '@/components/editor/DiffViewer.vue';
import InlineAiEditBar from '@/components/editor/InlineAiEditBar.vue';
import VisualManifestEditor from '@/components/editor/VisualManifestEditor.vue';
import ResourceGraphTab from '@/components/workspace/ResourceGraphTab.vue';
import ResourceAssemblerTab from '@/components/studio/ResourceAssemblerTab.vue';
import ResourceStudioShell, { type StudioViewMode } from '@/components/studio/ResourceStudioShell.vue';
import {
  buildScoutPartPrompt,
  resourceName,
  resourcePath,
  resourceIsExisting,
  bindExistingResource,
  resetStudioParts,
  plannedResourceWrites,
  scoutManifestPatch,
  markResourceSaved,
  RESOURCE_PARTS,
  type ResourcePartId,
} from '@/composables/useResourceProject';
import { type MapFeature } from '@/components/map/mapStudioModel';
import { flowStudioState } from '@/components/flow/flowModel';
import GitReleaseTab, { type GitView } from '@/components/release/GitReleaseTab.vue';
import Rdr3WorldMapTab from '@/components/map/Rdr3WorldMapTab.vue';
import {
  countSpatialFeaturesInLua,
  mapFeatures,
  mapStudioState,
  parseSpatialFeaturesFromLua,
  snapshotMapHistory,
} from '@/components/map/mapStudioModel';
import RedmFlowBuilderTab from '@/components/flow/RedmFlowBuilderTab.vue';
import SimProfilerPanel from '@/components/simulator/SimProfilerPanel.vue';
import { getShortcutKeys, matchesShortcut } from '@/composables/useKeybindings';
import frameworkPacks from '../packages/framework-packs/redm-frameworks.json';
import {
  backend,
  isTauriRuntime,
  friendlyError,
  type ResourceInfo,
  type CheckpointDiff,
  type CheckpointSummary,
  type DetectedServerPath,
  type Diagnostic,
  type EventNode,
  type FileNode,
  type HmrLogLine,
  type HmrStatus,
  type RedLookupEntry,
  type RedLookupStats,
  type ScaffoldResult,
  type SearchHit,
  type SimResult,
  type SymbolResolution,
  type WorkspaceAnalysis,
} from '@/composables/useBackend';
import { initPreferencesSync, prefs } from '@/composables/usePreferences';
import { ctxShort, ctxTitle } from '@/composables/useContextBadge';

type TabKind = 'code' | 'image' | 'nui-preview' | 'map' | 'flow' | 'graph' | 'assembler' | 'git' | 'studio' | 'launcher' | 'settings';

interface OpenTab {
  id: string;
  kind: TabKind;
  path: string;
  name: string;
  content: string;
  savedContent: string;
  context: string;
  dataUrl?: string;
  nuiResource?: string;
  settingsSection?: SettingsSection;
}

const PLAYGROUND_LUA = `-- Welcome to Scout IDE (by BCC Scripts · RedLookup Family) — RedM-First Workbench
-- Press Ctrl+K to search RedLookup natives, objects, peds, controls, blips & vehicles.
-- Press F5 (or click Simulate) to run this script in <15ms inside Scout's Lua 5.4 Cfx VM!

local BccUtils = exports['bcc-utils'].initiate()
local FeatherMenu = exports['feather-menu'].initiate()

local HORSE_MODEL = 'a_c_horse_arabian_white'
local SALOON_BLIP = 'blip_saloon'
local INTERACT_KEY = 0x760A9C6F
local SATCHEL_KEY = 0x4CC0E2FE

CreateThread(function()
    -- Verified RDR3 native hash resolved inline by Scout:
    local prompt = Citizen.InvokeNative(0x04F97DE45A519419)
    print('Initialized Scout prompt handle:', prompt, 'for horse', HORSE_MODEL)

    local target = vector3(-365.4, 791.2, 116.1)
    while true do
        local sleep = 1000
        local dist = #(GetEntityCoords(PlayerPedId()) - target)
        if dist < 3.0 then
            sleep = 0
            TriggerServerEvent('scout:valentine:checkIn', HORSE_MODEL)
        end
        Wait(sleep)
    end
end)

AddEventHandler('onResourceStop', function(res)
    if res ~= GetCurrentResourceName() then return end
    print('[Scout] Cleaned up prompts & blips cleanly for HMR reload!')
end)
`;

initPreferencesSync();

// Core data state
const stats = ref<RedLookupStats | null>(null);
const detectedServers = ref<DetectedServerPath[]>([]);
const workspaceRoot = ref<string | null>(null);
const fileTree = ref<FileNode[]>([]);
const analysis = ref<WorkspaceAnalysis | null>(null);
const scanning = ref(false);

// Multi-kind Tabs
const tabs = ref<OpenTab[]>([
  {
    id: 'playground/client/welcome.lua',
    kind: 'code',
    path: 'playground/client/welcome.lua',
    name: 'welcome.lua',
    content: PLAYGROUND_LUA,
    savedContent: PLAYGROUND_LUA,
    context: 'client',
  },
]);
const activeTabId = ref<string>('playground/client/welcome.lua');
const activeDiagnostics = ref<Diagnostic[]>([]);
const activeSymbols = ref<SymbolResolution[]>([]);
const cursorPos = ref({ line: 1, col: 1, selectedLines: 0, selectedChars: 0, selectedText: '' });
const wordWrap = ref(true);
const nuiReloadNonce = ref(0);
const pendingAgentPrompt = ref<string | null>(null);

// Right-click Context Menu & Inline Rename
const ctxMenu = ref<{ open: boolean; x: number; y: number; items: ContextMenuItem[] }>({
  open: false,
  x: 0,
  y: 0,
  items: [],
});
const inlineRename = ref<{ path: string; name: string } | null>(null);
const inlineRenameInput = ref<HTMLInputElement | null>(null);

// Resizable layout dimensions (tight, space-efficient defaults)
const sidebarWidth = ref(244);
const rightDockWidth = ref(300);
const bottomHeight = ref(180);
const draggingPane = ref<'left' | 'right' | 'bottom' | null>(null);

// Sidebar / Dock / Bottom Console state
const leftView = ref<'explorer' | 'search' | 'events' | 'snippets'>('explorer');
const bottomTab = ref<'diagnostics' | 'simulator' | 'hmr'>('diagnostics');
const eventFilter = ref('');
const workspaceSearchQuery = ref('');
const workspaceReplaceText = ref('');
const workspaceSearchCase = ref(false);
const workspaceSearchRegex = ref(false);
const workspaceSearchGlob = ref('');
const showReplaceRow = ref(true);
const workspaceSearchHits = ref<SearchHit[]>([]);
const searchingWorkspace = ref(false);

const leftSidebarOpen = ref(true);
const bottomPanelOpen = ref(true);
const rightDockOpen = ref(true);
// Scout is the hero of the right dock; RedLookup takes over only when you actually inspect something.
const rightTab = ref<'inspector' | 'agent'>('agent');

// The rail carries text labels so nobody has to decode icons; Compact density drops them.
const railWidth = computed(() => (prefs.density === 'compact' ? 44 : 56));

// Studio parts shown on the New Tab page — same names, hints and icons as inside the Studio itself.
const STUDIO_PART_ICONS: Partial<Record<ResourcePartId, unknown>> = {
  map: MapIcon,
  logic: Workflow,
  database: Database,
  interface: PanelsTopLeft,
  prompts: Keyboard,
  assets: Boxes,
};
const launcherParts = RESOURCE_PARTS.filter((p) => p.id !== 'overview');

function selectLeftRailView(view: 'explorer' | 'search' | 'events' | 'snippets') {
  if (leftSidebarOpen.value && leftView.value === view) {
    // Clicking the active rail tab minimizes JUST the Explorer/side drawer while keeping the 44px rail!
    leftSidebarOpen.value = false;
  } else {
    leftView.value = view;
    leftSidebarOpen.value = true;
  }
}

// Auto-maximize horizontal canvas space when entering full-bleed Visual Studios (Flow, NUI, Map, Settings)
let savedPanelsBeforeStudio: { left: boolean; right: boolean; bottom: boolean } | null = null;
function applyStudioFocus(kind: TabKind | undefined) {
  const isFullStudio =
    kind === 'flow' ||
    kind === 'nui-preview' ||
    kind === 'map' ||
    kind === 'graph' ||
    kind === 'assembler' ||
    kind === 'git' ||
    kind === 'studio' ||
    kind === 'settings';
  if (isFullStudio) {
    if (!savedPanelsBeforeStudio) {
      savedPanelsBeforeStudio = {
        left: leftSidebarOpen.value,
        right: rightDockOpen.value,
        bottom: bottomPanelOpen.value,
      };
    }
    leftSidebarOpen.value = false;
    rightDockOpen.value = false;
    if (kind === 'flow' || kind === 'map' || kind === 'nui-preview' || kind === 'graph' || kind === 'assembler' || kind === 'git' || kind === 'studio') {
      bottomPanelOpen.value = false;
    }
  } else if (savedPanelsBeforeStudio) {
    leftSidebarOpen.value = savedPanelsBeforeStudio.left;
    rightDockOpen.value = savedPanelsBeforeStudio.right;
    bottomPanelOpen.value = savedPanelsBeforeStudio.bottom;
    savedPanelsBeforeStudio = null;
  }
}
const selectedEntry = ref<RedLookupEntry | null>(null);
const codeViewMode = ref<'editor' | 'diff' | 'manifest'>('editor');
const splitTabId = ref<string | null>(null);
const splitDiffMode = ref(false);
const checkpointDiff = ref<CheckpointDiff | null>(null);

const splitTab = computed(() =>
  splitTabId.value ? tabs.value.find((t) => t.id === splitTabId.value) ?? null : null
);

function toggleSplitEditor(targetTabId?: string) {
  if (targetTabId) {
    splitTabId.value = targetTabId;
    splitDiffMode.value = false;
    return;
  }
  if (splitTabId.value) {
    splitTabId.value = null;
    splitDiffMode.value = false;
    return;
  }
  const other = tabs.value.find(
    (t) => t.id !== activeTabId.value && (t.kind === 'code' || t.kind === 'nui-preview' || t.kind === 'image')
  );
  if (other) {
    splitTabId.value = other.id;
  } else if (activeTab.value?.kind === 'code') {
    splitTabId.value = activeTab.value.id;
  } else {
    openStarterManifestTab();
    splitTabId.value = tabs.value[0]?.id ?? null;
  }
  splitDiffMode.value = false;
}

async function handleInspectCheckpointDiff(cp: CheckpointSummary) {
  try {
    const diff = await backend.getCheckpointDiff(cp.id);
    checkpointDiff.value = diff;
  } catch (err) {
    showToast(`Could not load checkpoint diff: ${String(err)}`);
  }
}

async function revertActiveCheckpointDiff() {
  if (!checkpointDiff.value) return;
  const cp = checkpointDiff.value;
  try {
    const restoredPath = await backend.revertCheckpoint(cp.id);
    checkpointDiff.value = null;
    await handleAgentEditedFiles([restoredPath]);
    showToast(`Reverted ${restoredPath.split(/[\\/]/).pop()}`);
  } catch (err) {
    showToast(`Revert failed: ${String(err)}`);
  }
}

const isZenMode = computed(() => !leftSidebarOpen.value && !bottomPanelOpen.value && !rightDockOpen.value);

function toggleZenMode() {
  if (isZenMode.value) {
    const prev = panelsBeforeZen ?? { left: true, bottom: true, right: true };
    leftSidebarOpen.value = prev.left;
    bottomPanelOpen.value = prev.bottom;
    rightDockOpen.value = prev.right;
    if (!prev.left && !prev.bottom && !prev.right) {
      leftSidebarOpen.value = true;
      bottomPanelOpen.value = true;
      rightDockOpen.value = true;
    }
    panelsBeforeZen = null;
  } else {
    panelsBeforeZen = {
      left: leftSidebarOpen.value,
      bottom: bottomPanelOpen.value,
      right: rightDockOpen.value,
    };
    leftSidebarOpen.value = false;
    bottomPanelOpen.value = false;
    rightDockOpen.value = false;
  }
}
let panelsBeforeZen: { left: boolean; bottom: boolean; right: boolean } | null = null;

const isActiveManifest = computed(() => {
  const n = activeTab.value?.name.toLowerCase() ?? '';
  return activeTab.value?.kind === 'code' && (n === 'fxmanifest.lua' || n === '__resource.lua');
});

const isActiveNuiFile = computed(() => {
  const n = activeTab.value?.name.toLowerCase() ?? '';
  return activeTab.value?.kind === 'code' && /\.(html?|css|scss|js|ts|vue)$/.test(n);
});

const activeLuaSpatialCount = computed(() => {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code' || !tab.path.toLowerCase().endsWith('.lua')) return 0;
  return countSpatialFeaturesInLua(tab.content);
});

const lastActiveCodeTab = ref<OpenTab | null>(tabs.value[0] ?? null);

function openActiveFileOnMap() {
  const tab = activeTab.value?.kind === 'code' ? activeTab.value : lastActiveCodeTab.value;
  if (tab && tab.kind === 'code') {
    const parsed = parseSpatialFeaturesFromLua(tab.content, tab.path, tab.name);
    if (parsed.length > 0) {
      snapshotMapHistory();
      mapFeatures.value = [
        ...mapFeatures.value.filter((f) => f.source?.filePath !== tab.path),
        ...parsed,
      ];
      mapStudioState.selectedId = parsed[0].id;
      mapStudioState.focusRequestId += 1;
      showToast(`Opened ${parsed.length} coordinate/zone(s) from ${tab.name} on RDR3 Map`);
    }
  }
  openWorldMapTab();
}

function handleJumpFromMapToCode(payload: { filePath: string; line: number }) {
  const existing = tabs.value.find((t) => t.path === payload.filePath && t.kind === 'code');
  if (existing) {
    activeTabId.value = existing.id;
    window.setTimeout(() => editorRef.value?.jumpToLine(payload.line), 60);
  } else {
    openFileByPath(payload.filePath, payload.line);
  }
}

function handlePatchCodeFromMap(payload: {
  filePath: string;
  rawSnippet: string;
  replacement: string;
  line: number;
}) {
  const tab = tabs.value.find((t) => t.path === payload.filePath && t.kind === 'code');
  if (!tab) {
    showToast('Source tab is no longer open — use Insert in Editor instead');
    return;
  }
  if (tab.content.includes(payload.rawSnippet)) {
    tab.content = tab.content.replace(payload.rawSnippet, payload.replacement);
    activeTabId.value = tab.id;
    window.setTimeout(() => editorRef.value?.jumpToLine(payload.line), 60);
    showToast(`Updated ${tab.name}:${payload.line} directly from RDR3 Map!`);
  } else {
    showToast('Code changed since import — click Import from Open File or Insert in Editor');
  }
}

const activeBreadcrumbs = computed(() => {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return [];
  const norm = tab.path.replace(/\\/g, '/');
  const wsNorm = workspaceRoot.value ? workspaceRoot.value.replace(/\\/g, '/').replace(/\/$/, '') + '/' : '';
  const rel = wsNorm && norm.startsWith(wsNorm) ? norm.slice(wsNorm.length) : norm;
  return rel.split('/').filter(Boolean).slice(-4);
});

// ---------- Drag-and-Drop Tab Reordering ----------
const dragTabId = ref<string | null>(null);
const dropTargetTabId = ref<string | null>(null);

function onTabDragStart(ev: DragEvent, id: string) {
  dragTabId.value = id;
  if (ev.dataTransfer) {
    ev.dataTransfer.effectAllowed = 'move';
    ev.dataTransfer.setData('text/plain', id);
  }
}

function onTabDragOver(id: string) {
  if (dragTabId.value && dragTabId.value !== id) {
    dropTargetTabId.value = id;
  }
}

function onTabDrop(targetId: string) {
  const srcId = dragTabId.value;
  dragTabId.value = null;
  dropTargetTabId.value = null;
  if (!srcId || srcId === targetId) return;
  const fromIdx = tabs.value.findIndex((t) => t.id === srcId);
  const toIdx = tabs.value.findIndex((t) => t.id === targetId);
  if (fromIdx === -1 || toIdx === -1) return;
  const [moved] = tabs.value.splice(fromIdx, 1);
  tabs.value.splice(toIdx, 0, moved);
}

function onTabDragEnd() {
  dragTabId.value = null;
  dropTargetTabId.value = null;
}

// ---------- In-Editor Lua / RedM Symbol Outline & Jump Dropdown (Ctrl+Shift+O) ----------
interface FileSymbol {
  kind: 'fn' | 'net' | 'evt' | 'nui' | 'cmd' | 'exp' | 'thr';
  label: string;
  line: number;
}

const outlineOpen = ref(false);
const outlineFilter = ref('');
const outlineInputRef = ref<HTMLInputElement | null>(null);

const activeFileSymbols = computed<FileSymbol[]>(() => {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return [];
  const lines = tab.content.split('\n');
  const out: FileSymbol[] = [];
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    const trimmed = raw.trim();
    if (!trimmed || trimmed.startsWith('--') || trimmed.startsWith('//')) continue;
    const lineNo = i + 1;

    let m = trimmed.match(/^(?:local\s+)?function\s+([A-Za-z0-9_.:]+)/);
    if (m) {
      out.push({ kind: 'fn', label: m[1], line: lineNo });
      continue;
    }
    m = trimmed.match(/^(?:local\s+)?([A-Za-z0-9_.:]+)\s*=\s*function\s*\(/);
    if (m) {
      out.push({ kind: 'fn', label: m[1], line: lineNo });
      continue;
    }
    m = trimmed.match(/Register(?:Net|Server)Event\s*\(\s*['"]([^'"]+)['"]/);
    if (m) {
      out.push({ kind: 'net', label: m[1], line: lineNo });
      continue;
    }
    m = trimmed.match(/RegisterNUICallback\s*\(\s*['"]([^'"]+)['"]/);
    if (m) {
      out.push({ kind: 'nui', label: m[1], line: lineNo });
      continue;
    }
    m = trimmed.match(/RegisterCommand\s*\(\s*['"]([^'"]+)['"]/);
    if (m) {
      out.push({ kind: 'cmd', label: `/${m[1]}`, line: lineNo });
      continue;
    }
    m = trimmed.match(/AddEventHandler\s*\(\s*['"]([^'"]+)['"]/);
    if (m) {
      out.push({ kind: 'evt', label: m[1], line: lineNo });
      continue;
    }
    m = trimmed.match(/^exports\s*\(\s*['"]([^'"]+)['"]/);
    if (m) {
      out.push({ kind: 'exp', label: m[1], line: lineNo });
      continue;
    }
    if (/^(?:Citizen\.)?CreateThread\s*\(/.test(trimmed)) {
      out.push({ kind: 'thr', label: `CreateThread (Ln ${lineNo})`, line: lineNo });
      continue;
    }
    // JS/TS/NUI functions
    m = trimmed.match(/^(?:export\s+)?(?:async\s+)?function\s+([A-Za-z0-9_$]+)/);
    if (m) {
      out.push({ kind: 'fn', label: m[1], line: lineNo });
    }
  }
  return out;
});

const currentEnclosingSymbol = computed<FileSymbol | null>(() => {
  const list = activeFileSymbols.value;
  if (!list.length) return null;
  const ln = cursorPos.value.line;
  let current: FileSymbol | null = null;
  for (const sym of list) {
    if (sym.line <= ln) current = sym;
    else break;
  }
  return current ?? list[0];
});

const filteredFileSymbols = computed(() => {
  const q = outlineFilter.value.trim().toLowerCase();
  if (!q) return activeFileSymbols.value;
  return activeFileSymbols.value.filter(
    (s) => s.label.toLowerCase().includes(q) || s.kind.toLowerCase().includes(q)
  );
});

function toggleOutlineMenu() {
  outlineOpen.value = !outlineOpen.value;
  if (outlineOpen.value) {
    outlineFilter.value = '';
    nextTick(() => outlineInputRef.value?.focus());
  }
}

function jumpToOutlineSymbol(sym: FileSymbol) {
  outlineOpen.value = false;
  codeViewMode.value = 'editor';
  checkpointDiff.value = null;
  nextTick(() => editorRef.value?.jumpToLine(sym.line));
}

function openNuiSplitSideBySide() {
  const existing = tabs.value.find((t) => t.kind === 'nui-preview');
  if (existing) {
    splitTabId.value = existing.id;
    splitDiffMode.value = false;
    return;
  }
  const resName =
    activeTab.value?.path.replace(/\\/g, '/').split('/').slice(-3, -2)[0] || 'scout_nui_demo';
  const id = `nui-preview:${resName}`;
  tabs.value.push({
    id,
    kind: 'nui-preview',
    path: id,
    name: 'NUI Preview',
    content: '',
    savedContent: '',
    context: 'nui',
    nuiResource: resName,
  });
  splitTabId.value = id;
  splitDiffMode.value = false;
}

watch(activeTabId, () => {
  codeViewMode.value = 'editor';
  checkpointDiff.value = null;
  outlineOpen.value = false;
  cursorPos.value = { line: 1, col: 1, selectedLines: 0, selectedChars: 0, selectedText: '' };
  if (activeTab.value?.kind === 'code') {
    lastActiveCodeTab.value = activeTab.value;
  }
  applyStudioFocus(activeTab.value?.kind);
});

// Modals & Inline Create Prompt
const paletteOpen = ref(false);
const customizeOpen = ref(false);
const wizardOpen = ref(false);
const inlineCreate = ref<{ dirPath: string; kind: 'file' | 'folder'; name: string } | null>(null);
const inlineCreateInput = ref<HTMLInputElement | null>(null);

// Phase 2 HMR & Simulator state
const autoHmrOnSave = ref(true);
const hmrStatus = ref<HmrStatus | null>(null);
const hmrLogs = ref<HmrLogLine[]>([]);
const fxCmdInput = ref('');
const simResult = ref<SimResult | null>(null);
const simulating = ref(false);

// Toast & Mascot
const toastMsg = ref<string | null>(null);
const copiedPulse = ref(false);
const editorRef = ref<InstanceType<typeof CodeMirrorEditor> | null>(null);

const activeTab = computed(() => tabs.value.find((t) => t.id === activeTabId.value) ?? null);
const errorCount = computed(() => activeDiagnostics.value.filter((d) => d.severity === 'error').length);
const warnCount = computed(() => activeDiagnostics.value.filter((d) => d.severity === 'warning').length);

const scoutMood = computed<ScoutMood>(() => {
  if (scanning.value || simulating.value) return 'fetching';
  if (copiedPulse.value) return 'copied';
  if (errorCount.value > 0 || (simResult.value && !simResult.value.ok)) return 'lost';
  return 'idle';
});

interface EventGroup {
  name: string;
  listeners: EventNode[];
  emitters: EventNode[];
  exports: EventNode[];
  paired: boolean;
}

const groupedEvents = computed<EventGroup[]>(() => {
  const all = analysis.value?.events ?? [];
  const q = eventFilter.value.trim().toLowerCase();
  const map = new Map<string, EventGroup>();

  for (const ev of all) {
    if (
      q &&
      !ev.name.toLowerCase().includes(q) &&
      !ev.resource.toLowerCase().includes(q) &&
      !ev.kind.toLowerCase().includes(q)
    ) {
      continue;
    }
    let grp = map.get(ev.name);
    if (!grp) {
      grp = { name: ev.name, listeners: [], emitters: [], exports: [], paired: false };
      map.set(ev.name, grp);
    }
    if (ev.kind === 'register' || ev.kind === 'rpc_register') grp.listeners.push(ev);
    else if (ev.kind === 'export') grp.exports.push(ev);
    else grp.emitters.push(ev);
  }

  const out: EventGroup[] = [];
  for (const grp of map.values()) {
    grp.paired = (grp.listeners.length > 0 && grp.emitters.length > 0) || grp.exports.length > 0;
    out.push(grp);
  }
  out.sort((a, b) => Number(b.paired) - Number(a.paired) || a.name.localeCompare(b.name));
  return out.slice(0, 100);
});

const liveNuiHtml = computed(() => {
  const htmlTab = tabs.value.find(
    (t) => t.kind === 'code' && (t.path.endsWith('.html') || t.path.endsWith('.htm'))
  );
  return htmlTab?.content ?? '';
});

let toastTimer: number | null = null;
function showToast(msg: string) {
  // Never surface raw exception prefixes / IPC internals to users
  let clean = String(msg)
    .replace(/^(DesktopOnlyError|TypeError|Error):\s*/i, '')
    .replace(/Revert failed:\s*(DesktopOnlyError|Error):\s*/i, 'Revert failed: ');
  if (/reading 'invoke'|__TAURI_INTERNALS__/i.test(clean)) clean = 'This action needs the Scout IDE desktop app.';
  toastMsg.value = clean;
  copiedPulse.value = true;
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toastMsg.value = null;
    copiedPulse.value = false;
  }, 2600);
}

// ---------- Diagnostics & Inspection ----------
let inspectTimer: number | null = null;
async function inspectActiveTab() {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code' || !tab.path.toLowerCase().endsWith('.lua')) {
    activeDiagnostics.value = [];
    activeSymbols.value = [];
    return;
  }
  try {
    const res = await backend.inspectLuaFile(tab.path, tab.content);
    activeDiagnostics.value = res.diagnostics;
    activeSymbols.value = res.symbols;
    tab.context = res.context;
  } catch (err) {
    console.error('inspect failed', err);
  }
}

watch(
  () => [activeTab.value?.id, activeTab.value?.content],
  () => {
    if (inspectTimer) window.clearTimeout(inspectTimer);
    inspectTimer = window.setTimeout(inspectActiveTab, 120);
  },
  { immediate: true }
);

// 1-click deterministic Quick-Fix actions on Scout Diagnostics
function canQuickFix(code: string): boolean {
  return ['REDM001', 'REDM002', 'PERF001', 'LEGACY001', 'LIFECYCLE001'].includes(code);
}

function applyQuickFix(d: Diagnostic) {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return;

  if (d.code === 'REDM001') {
    const warning =
      "rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'\n";
    tab.content = tab.content.replace(/(game\s+['"]rdr3['"][^\n]*\n?)/, `$1${warning}`);
    showToast('Added mandatory rdr3_warning to fxmanifest.lua');
  } else if (d.code === 'REDM002') {
    tab.content = `lua54 'yes'\n` + tab.content;
    showToast("Enabled lua54 'yes' in fxmanifest.lua");
  } else if (d.code === 'PERF001') {
    tab.content = tab.content.replace(/GetHashKey\s*\(\s*['"]([^'"]+)['"]\s*\)/, '`$1`');
    showToast('Converted GetHashKey literal to compile-time backtick hash');
  } else if (d.code === 'LEGACY001') {
    tab.content = tab.content.replace(
      /TriggerEvent\s*\(\s*['"]getCore['"][\s\S]*?end\)/,
      'local VORPcore = exports.vorp_core:GetCore()'
    );
    showToast('Upgraded to modern exports.vorp_core:GetCore()');
  } else if (d.code === 'LIFECYCLE001') {
    tab.content += `\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    -- Clean up prompts, blips & entities for zero-relog HMR\nend)\n`;
    showToast('Appended HMR-safe onResourceStop cleanup handler');
  }
}

// ---------- Workspace & File CRUD ----------
async function refreshWorkspace() {
  if (!workspaceRoot.value) return;
  scanning.value = true;
  try {
    const [tree, ws, deepFiles] = await Promise.all([
      backend.listDirectory(workspaceRoot.value, 2),
      backend.scanWorkspace(workspaceRoot.value),
      backend.listWorkspaceFiles(workspaceRoot.value, 2500),
    ]);
    fileTree.value = tree;
    analysis.value = ws;
    indexedQuickFiles.value = deepFiles.map((f) => ({
      name: f.name,
      path: f.path,
      relPath: f.rel_path,
      context: f.context,
    }));
  } finally {
    scanning.value = false;
  }
}

async function openWorkspace(rootPath: string) {
  workspaceRoot.value = rootPath;
  await refreshWorkspace();
  if (analysis.value) {
    showToast(
      `Loaded ${analysis.value.resources.length} RedM resources (${
        analysis.value.frameworks.map((f) => f.label).join(', ') || 'Custom'
      })`
    );
  }
}

async function pickWorkspace() {
  if (!isTauriRuntime()) {
    showToast('Opening folders needs the Scout IDE desktop app');
    return;
  }
  try {
    const picked = await backend.pickFolderDialog();
    if (picked) await openWorkspace(picked);
  } catch (err) {
    showToast(friendlyError(err));
  }
}

async function openFileByPath(filePath: string, jumpLine?: number) {
  const existing = tabs.value.find((t) => t.path === filePath && t.kind !== 'nui-preview');
  if (existing) {
    activeTabId.value = existing.id;
    if (jumpLine && existing.kind === 'code') {
      window.setTimeout(() => editorRef.value?.jumpToLine(jumpLine), 40);
    }
    return;
  }

  const parts = filePath.replace(/\\/g, '/').split('/');
  const name = parts[parts.length - 1] || filePath;
  const isImage = /\.(png|jpe?g|webp|gif|svg|ico|bmp)$/i.test(name);

  try {
    if (isImage) {
      const dataUrl = await backend.readFileAsDataUrl(filePath);
      const tab: OpenTab = {
        id: filePath,
        kind: 'image',
        path: filePath,
        name,
        content: '',
        savedContent: '',
        context: 'nui',
        dataUrl,
      };
      tabs.value.push(tab);
      activeTabId.value = tab.id;
      return;
    }

    const content = await backend.readFile(filePath);
    tabs.value.push({
      id: filePath,
      kind: 'code',
      path: filePath,
      name,
      content,
      savedContent: content,
      context: 'shared',
    });
    activeTabId.value = filePath;
    if (jumpLine) {
      window.setTimeout(() => editorRef.value?.jumpToLine(jumpLine), 60);
    }
  } catch (err) {
    showToast(`Could not open ${name}: ${String(err)}`);
  }
}

function handleOpenNode(node: FileNode) {
  if (!node.is_dir) openFileByPath(node.path);
}

async function startInlineCreate(dirPath: string, kind: 'file' | 'folder') {
  inlineCreate.value = { dirPath, kind, name: '' };
  leftView.value = 'explorer';
  await nextTick();
  inlineCreateInput.value?.focus();
}

async function commitInlineCreate() {
  if (!inlineCreate.value) return;
  const { dirPath, kind, name } = inlineCreate.value;
  const trimmed = name.trim();
  inlineCreate.value = null;
  if (!trimmed) return;

  const sep = dirPath.includes('\\') ? '\\' : '/';
  const fullPath = `${dirPath}${dirPath.endsWith(sep) ? '' : sep}${trimmed}`;

  try {
    if (kind === 'folder') {
      await backend.createFolder(fullPath);
      showToast(`Created folder ${trimmed}`);
    } else {
      const starter = trimmed.endsWith('.lua') ? `-- ${trimmed}\n` : '';
      await backend.createFile(fullPath, starter);
      await openFileByPath(fullPath);
      showToast(`Created ${trimmed}`);
    }
    await refreshWorkspace();
  } catch (err) {
    showToast(`Create failed: ${String(err)}`);
  }
}

async function handleDeleteNode(node: FileNode) {
  try {
    await backend.deletePath(node.path);
    closeTab(node.path);
    await refreshWorkspace();
    showToast(`Deleted ${node.name}`);
  } catch (err) {
    showToast(`Delete failed: ${String(err)}`);
  }
}

async function startInlineRename(node: FileNode) {
  inlineRename.value = { path: node.path, name: node.name };
  await nextTick();
  inlineRenameInput.value?.focus();
  inlineRenameInput.value?.select();
}

async function commitInlineRename() {
  if (!inlineRename.value) return;
  const { path, name } = inlineRename.value;
  const trimmed = name.trim();
  inlineRename.value = null;
  if (!trimmed) return;
  const sep = path.includes('\\') ? '\\' : '/';
  const parts = path.split(sep);
  parts[parts.length - 1] = trimmed;
  const target = parts.join(sep);
  if (target === path) return;
  try {
    await backend.renamePath(path, target);
    const openTab = tabs.value.find((t) => t.path === path);
    if (openTab) {
      openTab.path = target;
      openTab.id = target;
      openTab.name = trimmed;
      if (activeTabId.value === path) activeTabId.value = target;
    }
    await refreshWorkspace();
    showToast(`Renamed to ${trimmed}`);
  } catch (err) {
    showToast(`Rename failed: ${String(err)}`);
  }
}

// ---------- Right-Click Context Menus (Explorer, Editor, Tabs) ----------
function openExplorerContextMenu(payload: { x: number; y: number; node: FileNode }) {
  const { node } = payload;
  const items: ContextMenuItem[] = [];
  if (node.is_dir) {
    items.push(
      { label: 'New File…', action: () => startInlineCreate(node.path, 'file') },
      { label: 'New Folder…', action: () => startInlineCreate(node.path, 'folder') },
      { label: 'New RedM Resource…', action: () => (wizardOpen.value = true) },
      { separator: true }
    );
  } else {
    items.push({ label: 'Open in Tab', action: () => openFileByPath(node.path) });
    if (node.name.toLowerCase().endsWith('.lua')) {
      items.push({
        label: 'Simulate in Lua 5.4 VM',
        shortcut: 'F5',
        action: async () => {
          await openFileByPath(node.path);
          runSimulator();
        },
      });
    }
    if (node.name.toLowerCase().endsWith('.html')) {
      items.push({
        label: 'Open Live NUI Preview',
        action: async () => {
          await openFileByPath(node.path);
          openNuiPreviewTab();
        },
      });
    }
    items.push({ separator: true });
  }
  items.push(
    { label: 'Rename', shortcut: 'F2', action: () => startInlineRename(node) },
    {
      label: 'Copy Path',
      action: () => {
        navigator.clipboard.writeText(node.path);
        showToast('Copied path to clipboard');
      },
    },
    {
      label: 'Reveal in File Explorer',
      action: () => backend.revealInExplorer(node.path),
    },
    { separator: true },
    { label: 'Delete', danger: true, action: () => handleDeleteNode(node) }
  );
  ctxMenu.value = { open: true, x: payload.x, y: payload.y, items };
}

const inlineEditOpen = ref(false);
const inlineEditDiff = ref<{ before: string; after: string; instruction: string } | null>(null);

function openInlineAiEdit() {
  if (activeTab.value?.kind !== 'code') {
    showToast('Open a code file first to use Scout Inline Edit (Ctrl+I)');
    return;
  }
  inlineEditDiff.value = null;
  inlineEditOpen.value = true;
}

function applyInlineAiEdit(nextContent: string) {
  if (activeTab.value?.kind !== 'code') return;
  activeTab.value.content = nextContent;
  inlineEditDiff.value = null;
  inlineEditOpen.value = false;
  showToast(`Applied Scout Inline Edit to ${activeTab.value.name}`);
}

function openEditorContextMenu(payload: { x: number; y: number; selectedText: string }) {
  const hasSel = payload.selectedText.trim().length > 0;
  const items: ContextMenuItem[] = [
    { label: 'Go to Definition (Event / Export / Fn)', shortcut: 'F12', action: () => {
      const tok = editorRef.value?.getTokenAtCursor();
      if (tok) handleGoToDefinition(tok);
    } },
    { label: 'Scout Inline Edit…', shortcut: 'Ctrl+I', action: () => openInlineAiEdit() },
    { separator: true },
    { label: 'Cut', shortcut: 'Ctrl+X', disabled: !hasSel, action: () => editorRef.value?.runCommand('cut') },
    { label: 'Copy', shortcut: 'Ctrl+C', disabled: !hasSel, action: () => editorRef.value?.runCommand('copy') },
    { label: 'Paste', shortcut: 'Ctrl+V', action: () => editorRef.value?.runCommand('paste') },
    { label: 'Select All', shortcut: 'Ctrl+A', action: () => editorRef.value?.runCommand('selectAll') },
    { separator: true },
    { label: 'Toggle Line Comment', shortcut: 'Ctrl+/', action: () => editorRef.value?.runCommand('comment') },
    { label: 'Format Document', shortcut: 'Shift+Alt+F', action: () => formatActiveTab() },
    { label: 'Scout Inline Complete (RedM SLM)', shortcut: 'Alt+\\', action: () => triggerInlineFim() },
    { label: 'Duplicate Line', shortcut: 'Shift+Alt+↓', action: () => editorRef.value?.runCommand('duplicate') },
    { label: 'Move Line Up', shortcut: 'Alt+↑', action: () => editorRef.value?.runCommand('moveUp') },
    { label: 'Move Line Down', shortcut: 'Alt+↓', action: () => editorRef.value?.runCommand('moveDown') },
    { label: 'Find & Replace', shortcut: 'Ctrl+F', action: () => editorRef.value?.runCommand('find') },
    { separator: true },
    {
      label: hasSel ? 'Ask Scout About Selection' : 'Ask Scout About This File',
      action: () => {
        rightDockOpen.value = true;
        rightTab.value = 'agent';
        pendingAgentPrompt.value = hasSel
          ? 'Explain and review this selected RedM code for bugs, resmon, security, and native hashes.'
          : 'Review this file for RedM best practices, security, resmon, and HMR safety.';
      },
    },
    {
      label: 'Search RedLookup',
      shortcut: 'Ctrl+K',
      action: () => (paletteOpen.value = true),
    },
    {
      label: 'Edit Coordinates / PolyZone on RDR3 Map',
      shortcut: 'Ctrl+Shift+M',
      action: () => openActiveFileOnMap(),
    },
    {
      label: 'Simulate in Lua 5.4 VM',
      shortcut: 'F5',
      action: () => runSimulator(),
    },
  ];
  ctxMenu.value = { open: true, x: payload.x, y: payload.y, items };
}

function openTabContextMenu(ev: MouseEvent, tab: OpenTab) {
  ev.preventDefault();
  const items: ContextMenuItem[] = [
    {
      label: 'Open to the Side (Split View)',
      shortcut: 'Ctrl+\\',
      disabled: tab.kind === 'launcher' || tab.kind === 'settings',
      action: () => toggleSplitEditor(tab.id),
    },
    { separator: true },
    { label: 'Close Tab', action: () => closeTab(tab.id) },
    {
      label: 'Close Other Tabs',
      action: () => {
        tabs.value = tabs.value.filter((t) => t.id === tab.id);
        activeTabId.value = tab.id;
      },
    },
    {
      label: 'Close All Tabs',
      action: () => {
        tabs.value = [];
        activeTabId.value = '';
      },
    },
    { separator: true },
    {
      label: 'Copy Path',
      action: () => {
        navigator.clipboard.writeText(tab.path);
        showToast('Copied tab path');
      },
    },
    {
      label: 'Reveal in File Explorer',
      disabled: tab.path.startsWith('playground/') || tab.kind !== 'code',
      action: () => backend.revealInExplorer(tab.path),
    },
  ];
  ctxMenu.value = { open: true, x: ev.clientX, y: ev.clientY, items };
}

async function handleAgentEditedFiles(paths: string[]) {
  for (const p of paths) {
    const open = tabs.value.find((t) => t.path === p && t.kind === 'code');
    if (open) {
      try {
        const fresh = await backend.readFile(p);
        open.content = fresh;
        open.savedContent = fresh;
      } catch {
        // ignore
      }
    }
  }
  await refreshWorkspace();
  showToast(`Scout updated ${paths.length} file(s)`);
}

// Multi-kind tab helpers
let untitledCount = 1;
function openUntitledLuaTab() {
  const id = `untitled-${untitledCount++}.lua`;
  tabs.value.push({
    id,
    kind: 'code',
    path: `playground/client/${id}`,
    name: id,
    content: `-- ${id} (Press Ctrl+K for RedLookup or F5 to Simulate)\n`,
    savedContent: '',
    context: 'client',
  });
  activeTabId.value = id;
}

// ---------- Unified Resource Studio (Visual · AI · Code are three views of ONE resource) ----------
const studioPart = ref<ResourcePartId>('overview');
const studioView = ref<StudioViewMode>('visual');

watch(studioPart, (p) => {
  if (p === 'logic') flowStudioState.activeView = 'flow';
  else if (p === 'database') flowStudioState.activeView = 'sql';
});

function openStudio(part?: ResourcePartId) {
  if (part) studioPart.value = part;
  // Auto-bind to the resource that owns the file you were just editing (the most intuitive default)
  if (!resourcePath.value && lastActiveCodeTab.value && analysis.value?.resources.length) {
    const fp = lastActiveCodeTab.value.path;
    const owner = analysis.value.resources
      .filter((r) => fp.startsWith(r.path))
      .sort((a, b) => b.path.length - a.path.length)[0];
    if (owner) void bindStudioResource(owner, true);
  }
  if (studioPart.value === 'logic') flowStudioState.activeView = 'flow';
  if (studioPart.value === 'database') flowStudioState.activeView = 'sql';
  const existing = tabs.value.find((t) => t.kind === 'studio');
  if (existing) {
    activeTabId.value = existing.id;
    return;
  }
  const id = '__resource_studio__';
  tabs.value.push({
    id,
    kind: 'studio',
    path: id,
    name: resourceName.value || 'Resource Studio',
    content: '',
    savedContent: '',
    context: 'shared',
  });
  activeTabId.value = id;
}

// Keep the studio tab titled with the resource you're actually editing
watch(resourceName, (n) => {
  const t = tabs.value.find((x) => x.kind === 'studio');
  if (t) t.name = n || 'Resource Studio';
});

const studioSaving = ref(false);

async function bindStudioResource(r: ResourceInfo, silent = false) {
  bindExistingResource({ name: r.name, path: r.path, dependencies: r.dependencies });
  resetStudioParts();
  // Pull this resource's real blips & zones into the map part — the visual studio edits the same thing as the code
  let imported: MapFeature[] = [];
  if (workspaceRoot.value) {
    try {
      const files = await backend.listWorkspaceFiles(workspaceRoot.value, 4000);
      const luaFiles = files
        .filter((f) => f.path.startsWith(r.path) && f.name.toLowerCase().endsWith('.lua') && f.name.toLowerCase() !== 'fxmanifest.lua')
        .slice(0, 30);
      for (const f of luaFiles) {
        try {
          const src = await backend.readFile(f.path);
          imported = imported.concat(parseSpatialFeaturesFromLua(src, f.path, f.name));
        } catch {
          // skip unreadable files
        }
      }
    } catch {
      // ignore listing failures
    }
  }
  mapFeatures.value = imported;
  if (!silent || imported.length) {
    showToast(
      imported.length
        ? `Editing ${r.name} — loaded ${imported.length} blips/zones from its code`
        : `Editing ${r.name} — start building its parts`
    );
  }
}

async function saveStudioResource() {
  if (!workspaceRoot.value) {
    showToast('Open a workspace folder first — that’s where your resource gets saved');
    return;
  }
  const sep = workspaceRoot.value.includes('\\') ? '\\' : '/';
  const base = resourcePath.value ?? `${workspaceRoot.value}${sep}${resourceName.value}`;
  if (!resourcePath.value) {
    const clash = analysis.value?.resources.find((r) => r.path === base || r.name === resourceName.value);
    if (clash) {
      showToast(`A resource named ${resourceName.value} already exists — pick it from the resource menu to edit it`);
      return;
    }
  }
  studioSaving.value = true;
  try {
    const writes = plannedResourceWrites(base, sep);
    for (const w of writes) await backend.saveFile(w.path, w.content);
    if (resourceIsExisting.value) {
      const manifestPath = `${base}${sep}fxmanifest.lua`;
      try {
        const existing = await backend.readFile(manifestPath);
        const patched = scoutManifestPatch(existing);
        if (patched) await backend.saveFile(manifestPath, patched);
      } catch {
        // resource without readable manifest — generated parts are still written
      }
    }
    markResourceSaved(base);
    await refreshWorkspace();
    showToast(
      resourceIsExisting.value
        ? `Saved ${writes.length} generated files into ${resourceName.value}/scout/ — your own files were not touched`
        : `Created ${resourceName.value} with ${writes.length} files in your workspace`
    );
  } catch (err) {
    showToast(`Save failed: ${friendlyError(err)}`);
  } finally {
    studioSaving.value = false;
  }
}

function askScoutAboutPart(part: ResourcePartId) {
  pendingAgentPrompt.value = buildScoutPartPrompt(part);
  rightTab.value = 'agent';
  rightDockOpen.value = true;
}

function openStudioFiles(files: Array<{ path: string; name: string; content: string; context: string }>) {
  for (const f of files) openGeneratedFileTab(f);
  showToast(`Opened ${files.length} compiled files — hand-edit away!`);
}

function openNuiPreviewTab() {
  openStudio('interface');
}

function legacyOpenNuiPreviewTab() {
  const existing = tabs.value.find((t) => t.kind === 'nui-preview');
  if (existing) {
    activeTabId.value = existing.id;
    return;
  }
  const resName =
    activeTab.value?.path.replace(/\\/g, '/').split('/').slice(-3, -2)[0] || 'scout_nui_demo';
  const id = `nui-preview:${resName}`;
  tabs.value.push({
    id,
    kind: 'nui-preview',
    path: id,
    name: `NUI Studio`,
    content: '',
    savedContent: '',
    context: 'nui',
    nuiResource: resName,
  });
  activeTabId.value = id;
}

function handleSyncVisualNuiHtml(html: string) {
  const id = 'playground/web/index.html';
  const existing = tabs.value.find((t) => t.id === id || (t.kind === 'code' && t.name === 'index.html'));
  if (existing) {
    existing.content = html;
    activeTabId.value = existing.id;
  } else {
    tabs.value.push({
      id,
      kind: 'code',
      path: id,
      name: 'index.html',
      content: html,
      savedContent: html,
      context: 'nui',
    });
    activeTabId.value = id;
  }
  nuiReloadNonce.value++;
  showToast('Synced Visual NUI layout → web/index.html');
}

function handleGenerateVisualNuiLua(luaCode: string) {
  const id = 'playground/client/nui_bridge.lua';
  const existing = tabs.value.find((t) => t.id === id);
  if (existing) {
    existing.content = luaCode;
    activeTabId.value = existing.id;
  } else {
    tabs.value.push({
      id,
      kind: 'code',
      path: id,
      name: 'nui_bridge.lua',
      content: luaCode,
      savedContent: luaCode,
      context: 'client',
    });
    activeTabId.value = id;
  }
  showToast('Generated RedM Lua 5.4 NUI Bridge → client/nui_bridge.lua');
}

function openNewTabLauncher() {
  const existing = tabs.value.find((t) => t.kind === 'launcher');
  if (existing) {
    activeTabId.value = existing.id;
    return;
  }
  const id = `launcher:${Date.now()}`;
  tabs.value.push({
    id,
    kind: 'launcher',
    path: id,
    name: 'New Tab',
    content: '',
    savedContent: '',
    context: 'shared',
  });
  activeTabId.value = id;
}

function openStarterManifestTab() {
  const id = 'playground/fxmanifest.lua';
  const existing = tabs.value.find((t) => t.id === id);
  if (existing) {
    activeTabId.value = id;
    codeViewMode.value = 'manifest';
    return;
  }
  const starter = `fx_version 'cerulean'
game 'rdr3'
rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'
lua54 'yes'

author 'Scout Creator'
description 'RedM Lua 5.4 Resource'
version '1.0.0'

shared_scripts {
    'config.lua',
}

client_scripts {
    'client/main.lua',
}

server_scripts {
    '@oxmysql/lib/MySQL.lua',
    'server/main.lua',
}

dependencies {
    '/onesync',
    'oxmysql',
}
`;
  tabs.value.push({
    id,
    kind: 'code',
    path: id,
    name: 'fxmanifest.lua',
    content: starter,
    savedContent: starter,
    context: 'manifest',
  });
  activeTabId.value = id;
  codeViewMode.value = 'manifest';
}

function openWorldMapTab() {
  openStudio('map');
}

function legacyOpenWorldMapTab() {
  const existing = tabs.value.find((t) => t.kind === 'map');
  if (existing) {
    activeTabId.value = existing.id;
    return;
  }
  const id = 'scout:rdr3-map';
  tabs.value.push({
    id,
    kind: 'map',
    path: id,
    name: 'RDR3 Map',
    content: '',
    savedContent: '',
    context: 'shared',
  });
  activeTabId.value = id;
}

function openFlowStudioTab() {
  openStudio('logic');
}

function legacyOpenFlowStudioTab() {
  const existing = tabs.value.find((t) => t.kind === 'flow');
  if (existing) {
    activeTabId.value = existing.id;
    return;
  }
  const id = 'scout:flow-studio';
  tabs.value.push({
    id,
    kind: 'flow',
    path: id,
    name: 'Flow & SQL Studio',
    content: '',
    savedContent: '',
    context: 'shared',
  });
  activeTabId.value = id;
}

function openGeneratedFileTab(payload: { path: string; name: string; content: string; context: string }) {
  const existing = tabs.value.find((t) => t.path === payload.path);
  if (existing) {
    existing.content = payload.content;
    activeTabId.value = existing.id;
  } else {
    tabs.value.push({
      id: payload.path,
      kind: 'code',
      path: payload.path,
      name: payload.name,
      content: payload.content,
      savedContent: payload.content,
      context: payload.context,
    });
    activeTabId.value = payload.path;
  }
}

function wireManifestAutomatically(opts: {
  dbDriver?: 'oxmysql' | 'feathersql';
  includeNui?: boolean;
  includeNuiBridge?: boolean;
  includeFlow?: boolean;
}) {
  let manifestTab = tabs.value.find(
    (t) => t.kind === 'code' && (t.name.toLowerCase() === 'fxmanifest.lua' || t.name.toLowerCase() === '__resource.lua')
  );
  if (!manifestTab) {
    openStarterManifestTab();
    manifestTab = tabs.value.find((t) => t.id === 'playground/fxmanifest.lua');
  }
  if (!manifestTab) return;

  let src = manifestTab.content;

  if (opts.includeNui && !src.includes("ui_page 'web/index.html'")) {
    if (/ui_page\s+['"][^'"]+['"]/.test(src)) {
      src = src.replace(/ui_page\s+['"][^'"]+['"]/, "ui_page 'web/index.html'");
    } else {
      src += `\nui_page 'web/index.html'\n`;
    }
    if (!src.includes('files {')) {
      src += `\nfiles {\n    'web/index.html',\n}\n`;
    } else if (!src.includes("'web/index.html'")) {
      src = src.replace(/files\s*\{/, "files {\n    'web/index.html',");
    }
  }

  const ensureInBlock = (blockName: string, entry: string) => {
    if (src.includes(entry)) return;
    const re = new RegExp(`${blockName}\\s*\\{`);
    if (re.test(src)) {
      src = src.replace(re, `${blockName} {\n    '${entry}',`);
    } else {
      src += `\n${blockName} {\n    '${entry}',\n}\n`;
    }
  };

  if (opts.includeNuiBridge) ensureInBlock('client_scripts', 'client/nui_bridge.lua');
  if (opts.includeFlow) {
    ensureInBlock('client_scripts', 'client/flow.lua');
    ensureInBlock('server_scripts', 'server/db.lua');
    ensureInBlock('server_scripts', 'server/flow.lua');
  }
  if (opts.dbDriver === 'oxmysql') {
    ensureInBlock('server_scripts', '@oxmysql/lib/MySQL.lua');
    ensureInBlock('dependencies', 'oxmysql');
  } else if (opts.dbDriver === 'feathersql') {
    ensureInBlock('dependencies', 'feather-sql');
  }

  manifestTab.content = src;
  activeTabId.value = manifestTab.id;
  codeViewMode.value = 'manifest';
  showToast('Auto-wired fxmanifest.lua! Ready to run on RedM.');
}

function handleWireAllNui(payload: { html: string; lua: string }) {
  handleSyncVisualNuiHtml(payload.html);
  handleGenerateVisualNuiLua(payload.lua);
  wireManifestAutomatically({ includeNui: true, includeNuiBridge: true });
  showToast('1-Click Complete: Synced web/index.html, client/nui_bridge.lua & wired fxmanifest.lua!');
}

function openSettingsTab(section: SettingsSection = 'setup') {
  const existing = tabs.value.find((t) => t.kind === 'settings');
  if (existing) {
    existing.settingsSection = section;
    activeTabId.value = existing.id;
    return;
  }
  const id = 'scout:settings';
  tabs.value.push({
    id,
    kind: 'settings',
    path: id,
    name: 'Settings',
    content: '',
    savedContent: '',
    context: 'shared',
    settingsSection: section,
  });
  activeTabId.value = id;
}

function closeTab(id: string) {
  const idx = tabs.value.findIndex((t) => t.id === id);
  if (idx === -1) return;
  tabs.value.splice(idx, 1);
  if (splitTabId.value === id) {
    splitTabId.value = null;
    splitDiffMode.value = false;
  }
  if (activeTabId.value === id) {
    activeTabId.value = tabs.value[Math.max(0, idx - 1)]?.id ?? '';
  }
}

async function handleResourceCreated(res: ScaffoldResult) {
  await refreshWorkspace();
  await openFileByPath(res.entry_file);
  showToast(`Scaffolded ${res.created_files.length} files! Ready to simulate or HMR.`);
}

// ---------- Save + Automatic 4-Tier HMR Dispatch ----------
const ghostText = ref<string | null>(null);

async function triggerInlineFim() {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return;
  const ctx = editorRef.value?.getCursorContext();
  if (!ctx) return;
  try {
    const completion = await backend.fimComplete(
      'http://127.0.0.1:47322/v1',
      'scout-1',
      ctx.prefix,
      ctx.suffix,
      tab.path
    );
    if (completion.trim()) {
      ghostText.value = completion;
      showToast('Scout 1.0 suggestion ready (Tab to accept, Esc to dismiss)');
    } else {
      showToast('Start Built-in Scout 1.0 in Settings → Scout AI for inline ghost text');
    }
  } catch {
    showToast('Scout 1.0 is standby — start it in Settings → Scout AI for Alt+\\ completions');
  }
}

async function formatActiveTab() {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return;
  const formatted = await backend.formatDocument(tab.path, tab.content, 4);
  if (formatted !== tab.content) {
    tab.content = formatted;
    showToast(`Formatted ${tab.name}`);
  } else {
    showToast(`${tab.name} is already formatted`);
  }
}

const unsavedTabCount = computed(
  () => tabs.value.filter((t) => t.kind === 'code' && t.content !== t.savedContent).length
);

/** Save every file with unsaved changes (used before restarting for an update). */
async function saveAllTabs() {
  let saved = 0;
  let failed = 0;
  for (const tab of tabs.value) {
    if (tab.kind !== 'code' || tab.content === tab.savedContent) continue;
    try {
      if (!tab.path.startsWith('playground/')) await backend.saveFile(tab.path, tab.content);
      tab.savedContent = tab.content;
      saved++;
    } catch {
      failed++;
    }
  }
  if (failed) showToast(`Could not save ${failed} ${failed === 1 ? 'file' : 'files'}`);
  else if (saved) showToast(`Saved ${saved} ${saved === 1 ? 'file' : 'files'}`);
}

async function saveActiveTab() {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return;

  if (prefs.formatOnSave) {
    const formatted = await backend.formatDocument(tab.path, tab.content, 4);
    if (formatted !== tab.content) {
      tab.content = formatted;
    }
  }

  if (tab.path.startsWith('playground/')) {
    tab.savedContent = tab.content;
    nuiReloadNonce.value++;
    showToast('Saved playground buffer');
    return;
  }

  try {
    await backend.saveFile(tab.path, tab.content);
    tab.savedContent = tab.content;
    nuiReloadNonce.value++;

    if (autoHmrOnSave.value && tab.path.toLowerCase().endsWith('.lua')) {
      const job = await backend.triggerHmrForFile(tab.path, tab.content, []);
      if (job) {
        showToast(
          job.kind === 'hot_patch'
            ? `⚡ Tier 3 Hot-Patched ${job.resource}/${job.file}`
            : `⚡ HMR Reloaded ${job.resource} (+ session replay)`
        );
        await pollHmrState();
        return;
      }
    }
    showToast(`Saved ${tab.name}`);
  } catch (err) {
    showToast(`Save failed: ${String(err)}`);
  }
}

// ---------- Tier 4 Lua 5.4 Simulator & FXServer Controls ----------
async function runSimulator() {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code' || !tab.path.toLowerCase().endsWith('.lua')) {
    showToast('Open a .lua file to run in Scout Lua 5.4 Simulator');
    return;
  }
  simulating.value = true;
  bottomTab.value = 'simulator';
  try {
    simResult.value = await backend.simulateLua(tab.path, tab.content);
    showToast(
      simResult.value.ok
        ? `Simulated ${tab.name} cleanly in ${simResult.value.duration_ms}ms`
        : `Simulation hit a Lua error (${simResult.value.duration_ms}ms)`
    );
  } finally {
    simulating.value = false;
  }
}

// Which page of Git & Release is showing. Lives here so Settings can deep-link straight to "Connect GitHub".
const gitView = ref<GitView>('git');
function openGitSetup() {
  gitView.value = 'setup';
  openGitReleaseTab();
}

function openGitReleaseTab() {
  const existing = tabs.value.find((t) => t.kind === 'git');
  if (existing) {
    activeTabId.value = existing.id;
    return;
  }
  const id = '__git_release__';
  tabs.value.push({
    id,
    kind: 'git',
    path: id,
    name: 'Git & Release',
    content: '',
    savedContent: '',
    context: 'shared',
  });
  activeTabId.value = id;
}

function openResourceAssemblerTab() {
  openStudio('overview');
}

function legacyOpenResourceAssemblerTab() {
  const existing = tabs.value.find((t) => t.kind === 'assembler');
  if (existing) {
    activeTabId.value = existing.id;
    return;
  }
  const id = '__resource_assembler__';
  tabs.value.push({
    id,
    kind: 'assembler',
    path: id,
    name: 'No-Code Studio',
    content: '',
    savedContent: '',
    context: 'shared',
  });
  activeTabId.value = id;
}

async function simulateCustomSnippet(payload: { name: string; content: string }) {
  simulating.value = true;
  bottomPanelOpen.value = true;
  bottomTab.value = 'simulator';
  try {
    simResult.value = await backend.simulateLua(payload.name, payload.content);
    showToast(
      simResult.value.ok
        ? `Simulated ${payload.name} cleanly (${simResult.value.duration_ms}ms)`
        : `Simulator reported error in ${payload.name}`
    );
  } finally {
    simulating.value = false;
  }
}

function openResourceGraphTab() {
  const existing = tabs.value.find((t) => t.kind === 'graph');
  if (existing) {
    activeTabId.value = existing.id;
    return;
  }
  const id = '__resource_graph__';
  tabs.value.push({
    id,
    kind: 'graph',
    path: id,
    name: 'Resource Graph',
    content: '',
    savedContent: '',
    context: 'shared',
  });
  activeTabId.value = id;
}

async function handleGoToDefinition(payload: { token: string; lineText: string }) {
  const token = payload.token.trim();
  if (!token) return;

  // 1. Cross-file RedM NetEvent / EventHandler jump (RegisterNetEvent / AddEventHandler preferred)
  const events = analysis.value?.events ?? [];
  const matchingHandlers = events.filter(
    (e) =>
      e.name === token &&
      (e.kind === 'RegisterNetEvent' || e.kind === 'AddEventHandler' || e.kind === 'RegisterServerEvent')
  );
  if (matchingHandlers.length > 0) {
    const target = matchingHandlers[0];
    await openFileByPath(target.file_path, target.line);
    showToast(`Jumped to ${target.kind} '${token}' (${target.resource}:${target.line})`);
    return;
  }
  const anyEvent = events.find((e) => e.name === token);
  if (anyEvent) {
    await openFileByPath(anyEvent.file_path, anyEvent.line);
    showToast(`Jumped to event '${token}' (${anyEvent.resource}:${anyEvent.line})`);
    return;
  }

  // 2. RedM exports['resource-name'] jump -> open that resource's fxmanifest.lua
  const matchingRes = (analysis.value?.resources ?? []).find(
    (r) => r.name.toLowerCase() === token.toLowerCase()
  );
  if (matchingRes) {
    const sep = matchingRes.path.includes('\\') ? '\\' : '/';
    await openFileByPath(`${matchingRes.path}${sep}fxmanifest.lua`, 1);
    showToast(`Opened exported resource ${matchingRes.name}`);
    return;
  }

  // 3. Same-file local variable / constant definition
  if (activeTab.value?.kind === 'code') {
    const ident = token.split(':').pop() || token;
    const esc = ident.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const localRe = new RegExp(`^\\s*local\\s+(?:[A-Za-z0-9_]+\\s*,\\s*)*${esc}\\b`);
    const assignRe = new RegExp(`^\\s*${esc}\\s*=`);
    const lines = activeTab.value.content.split('\n');
    const idx = lines.findIndex((ln) => localRe.test(ln) || assignRe.test(ln));
    if (idx >= 0) {
      editorRef.value?.jumpToLine(idx + 1);
      showToast(`Jumped to definition of ${ident} (Ln ${idx + 1})`);
      return;
    }
  }

  // 3b. Same-file Lua function definition
  if (activeTab.value?.kind === 'code') {
    const cleanIdent = token.split(':').pop() || token;
    const fnRe = new RegExp(`\\bfunction\\s+(?:[A-Za-z0-9_.:]*[:.])?${cleanIdent.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\(`);
    const lines = activeTab.value.content.split('\n');
    const localIdx = lines.findIndex((ln) => fnRe.test(ln));
    if (localIdx >= 0) {
      editorRef.value?.jumpToLine(localIdx + 1);
      showToast(`Jumped to function ${cleanIdent} (Ln ${localIdx + 1})`);
      return;
    }

    // 4. Cross-workspace Lua function / export definition search
    if (workspaceRoot.value) {
      try {
        const hits = await backend.searchWorkspaceText(
          workspaceRoot.value,
          `function ${cleanIdent}`,
          10,
          false,
          false,
          '*.lua'
        );
        if (hits.length > 0) {
          await openFileByPath(hits[0].file_path, hits[0].line);
          showToast(`Jumped to ${cleanIdent} in ${hits[0].file_name}:${hits[0].line}`);
          return;
        }
      } catch {
        // fallback below
      }
    }
  }

  // 5. Fallback: check RedLookup native/asset inspector
  try {
    const found = await backend.searchRedLookup(token, undefined, undefined, 1);
    if (found.length > 0) {
      handleSelectSymbol(found[0]);
      showToast(`Resolved '${token}' in RedLookup`);
      return;
    }
  } catch {
    // ignore
  }
  showToast(`No definition found for '${token}'`);
}

interface FxLogSegment {
  text: string;
  ref?: { resource?: string; relPath: string; line: number };
}

function parseFxLogSegments(msg: string): FxLogSegment[] {
  // Matches `@resource/path/file.lua:42` or `client/main.lua:42`
  const re = /(@([A-Za-z0-9_.-]+)\/([^\s:'")]+\.(?:lua|js|ts|html|css|json)):(\d+))|((?:client|server|shared)\/[^\s:'")]+\.lua:(\d+))/g;
  const out: FxLogSegment[] = [];
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(msg)) !== null) {
    if (m.index > last) out.push({ text: msg.slice(last, m.index) });
    if (m[1]) {
      out.push({
        text: m[1],
        ref: { resource: m[2], relPath: m[3], line: Number(m[4]) },
      });
    } else if (m[5]) {
      const colonIdx = m[5].lastIndexOf(':');
      out.push({
        text: m[5],
        ref: { relPath: m[5].slice(0, colonIdx), line: Number(m[6]) },
      });
    }
    last = re.lastIndex;
  }
  if (last < msg.length) out.push({ text: msg.slice(last) });
  return out.length ? out : [{ text: msg }];
}

async function openFxStackRef(ref: { resource?: string; relPath: string; line: number }) {
  if (ref.resource) {
    const res = (analysis.value?.resources ?? []).find(
      (r) => r.name.toLowerCase() === ref.resource!.toLowerCase()
    );
    if (res) {
      const sep = res.path.includes('\\') ? '\\' : '/';
      const full = `${res.path}${sep}${ref.relPath.replace(/[\\/]/g, sep)}`;
      await openFileByPath(full, ref.line);
      return;
    }
  }
  if (workspaceRoot.value) {
    const sep = workspaceRoot.value.includes('\\') ? '\\' : '/';
    await openFileByPath(`${workspaceRoot.value}${sep}${ref.relPath.replace(/[\\/]/g, sep)}`, ref.line);
    return;
  }
  showToast(`Open a workspace first to jump to ${ref.relPath}:${ref.line}`);
}

async function restartResourceFromGraph(resourceName: string) {
  try {
    await backend.sendFxServerCmd(`ensure ${resourceName}`);
    showToast(`Queued HMR reload for ${resourceName}`);
  } catch (err) {
    showToast(`HMR reload: ${String(err)}`);
  }
}

async function pollHmrState() {
  const [st, logs] = await Promise.all([backend.getHmrStatus(), backend.getHmrLogs()]);
  hmrStatus.value = st;
  hmrLogs.value = logs;
}

async function installScoutHmr() {
  if (!workspaceRoot.value) {
    showToast('Open your RedM server folder first to install scout-hmr');
    return;
  }
  try {
    const msg = await backend.installScoutHmr(workspaceRoot.value);
    showToast(msg);
    bottomTab.value = 'hmr';
    await Promise.all([refreshWorkspace(), pollHmrState()]);
  } catch (err) {
    showToast(`Install failed: ${String(err)}`);
  }
}

async function toggleFxServer() {
  if (!workspaceRoot.value) {
    showToast('Open your RedM server folder first');
    return;
  }
  bottomTab.value = 'hmr';
  try {
    if (hmrStatus.value?.fxserver_running) {
      showToast(await backend.stopFxServer());
    } else {
      showToast(await backend.startFxServer(workspaceRoot.value));
    }
    await pollHmrState();
  } catch (err) {
    showToast(String(err));
  }
}

async function sendFxCmd() {
  const cmd = fxCmdInput.value.trim();
  if (!cmd) return;
  fxCmdInput.value = '';
  hmrLogs.value = [
    ...hmrLogs.value,
    { timestamp: new Date().toLocaleTimeString(), level: 'info', source: 'you', message: `> ${cmd}` } as HmrLogLine,
  ];
  try {
    await backend.sendFxServerCmd(cmd);
    await pollHmrState();
  } catch (err) {
    const msg = friendlyError(err);
    hmrLogs.value = [
      ...hmrLogs.value,
      { timestamp: new Date().toLocaleTimeString(), level: 'warn', source: 'scout', message: msg } as HmrLogLine,
    ];
    showToast(msg);
  }
}

// ---------- Global Workspace Search & Multi-File Replace (Ctrl+Shift+F / Ctrl+Shift+H) ----------
function buildSearchRegex(q: string): RegExp | null {
  try {
    const src = workspaceSearchRegex.value ? q : q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    return new RegExp(src, workspaceSearchCase.value ? 'g' : 'gi');
  } catch {
    return null;
  }
}

async function runGlobalSearch() {
  const q = workspaceSearchQuery.value.trim();
  if (q.length < 2) {
    workspaceSearchHits.value = [];
    return;
  }
  searchingWorkspace.value = true;
  try {
    if (workspaceRoot.value) {
      workspaceSearchHits.value = await backend.searchWorkspaceText(
        workspaceRoot.value,
        q,
        180,
        workspaceSearchCase.value,
        workspaceSearchRegex.value,
        workspaceSearchGlob.value
      );
    } else {
      // Search across all open code tabs cleanly even before opening a folder
      const re = buildSearchRegex(q);
      if (!re) {
        workspaceSearchHits.value = [];
        return;
      }
      const flt = workspaceSearchGlob.value.trim().toLowerCase().replace(/^\*/, '');
      const hits: SearchHit[] = [];
      for (const tab of tabs.value) {
        if (tab.kind !== 'code') continue;
        if (flt && !tab.path.toLowerCase().includes(flt)) continue;
        const lines = tab.content.split('\n');
        lines.forEach((line, idx) => {
          re.lastIndex = 0;
          const m = re.exec(line);
          if (m) {
            hits.push({
              file_path: tab.path,
              file_name: tab.name,
              line: idx + 1,
              col: m.index + 1,
              preview: line.trim().slice(0, 120),
              context: tab.context,
            });
          }
        });
      }
      workspaceSearchHits.value = hits;
    }
  } finally {
    searchingWorkspace.value = false;
  }
}

const groupedSearchHits = computed(() => {
  const map = new Map<string, { file_path: string; file_name: string; context: string; hits: SearchHit[] }>();
  for (const h of workspaceSearchHits.value) {
    let g = map.get(h.file_path);
    if (!g) {
      g = { file_path: h.file_path, file_name: h.file_name, context: h.context, hits: [] };
      map.set(h.file_path, g);
    }
    g.hits.push(h);
  }
  return Array.from(map.values());
});

async function runGlobalReplace(targetFilePath?: string) {
  const q = workspaceSearchQuery.value.trim();
  if (!q) return;

  if (workspaceRoot.value) {
    try {
      const res = await backend.replaceWorkspaceText(
        workspaceRoot.value,
        q,
        workspaceReplaceText.value,
        workspaceSearchCase.value,
        workspaceSearchRegex.value,
        workspaceSearchGlob.value,
        targetFilePath
      );
      for (const p of res.changed_paths) {
        const open = tabs.value.find((t) => t.path === p && t.kind === 'code');
        if (open) {
          const fresh = await backend.readFile(p);
          open.content = fresh;
          open.savedContent = fresh;
        }
      }
      showToast(`Replaced ${res.replacements} occurrence(s) across ${res.files_changed} file(s)`);
      await runGlobalSearch();
    } catch (err) {
      showToast(`Replace failed: ${String(err)}`);
    }
    return;
  }

  // Open-buffer multi-tab replace when working in playground mode
  const re = buildSearchRegex(q);
  if (!re) {
    showToast('Invalid regular expression');
    return;
  }
  let totalCount = 0;
  let filesCount = 0;
  for (const tab of tabs.value) {
    if (tab.kind !== 'code') continue;
    if (targetFilePath && tab.path !== targetFilePath) continue;
    const matches = tab.content.match(re);
    if (matches && matches.length > 0) {
      tab.content = tab.content.replace(re, workspaceReplaceText.value);
      totalCount += matches.length;
      filesCount++;
    }
  }
  showToast(`Replaced ${totalCount} occurrence(s) in ${filesCount} open tab(s)`);
  await runGlobalSearch();
}

let searchTimer: number | null = null;
watch(
  [workspaceSearchQuery, workspaceSearchCase, workspaceSearchRegex, workspaceSearchGlob],
  () => {
    if (searchTimer) window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(runGlobalSearch, 140);
  }
);

// ---------- Resizable Split Panes ----------
function startResize(pane: 'left' | 'right' | 'bottom', ev: PointerEvent) {
  ev.preventDefault();
  draggingPane.value = pane;
  const startX = ev.clientX;
  const startY = ev.clientY;
  const origLeft = sidebarWidth.value;
  const origRight = rightDockWidth.value;
  const origBottom = bottomHeight.value;

  function onMove(e: PointerEvent) {
    if (pane === 'left') {
      sidebarWidth.value = Math.min(480, Math.max(200, origLeft + (e.clientX - startX)));
    } else if (pane === 'right') {
      rightDockWidth.value = Math.min(520, Math.max(240, origRight - (e.clientX - startX)));
    } else if (pane === 'bottom') {
      bottomHeight.value = Math.min(440, Math.max(110, origBottom - (e.clientY - startY)));
    }
  }
  function onUp() {
    draggingPane.value = null;
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
  }
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

function insertSnippet(snippet: string) {
  const text = snippet.endsWith('\n') ? snippet : `${snippet}\n`;
  if (activeTab.value?.kind !== 'code') {
    openUntitledLuaTab();
    window.setTimeout(() => editorRef.value?.insertAtCursor(text), 40);
  } else {
    editorRef.value?.insertAtCursor(text);
  }
  showToast('Inserted snippet at cursor');
}

function handleSelectSymbol(entry: RedLookupEntry) {
  selectedEntry.value = entry;
  rightDockOpen.value = true;
  rightTab.value = 'inspector';
}

const cmdPaletteOpen = ref(false);
const cmdPaletteMode = ref<'commands' | 'files'>('commands');
const indexedQuickFiles = ref<QuickFileItem[]>([]);

function flattenFileTree(nodes: FileNode[], root: string | null, out: QuickFileItem[] = []): QuickFileItem[] {
  const normRoot = root ? root.replace(/\\/g, '/').replace(/\/$/, '') + '/' : '';
  for (const n of nodes) {
    if (n.is_dir && n.children) {
      flattenFileTree(n.children, root, out);
    } else if (!n.is_dir) {
      const norm = n.path.replace(/\\/g, '/');
      const rel = normRoot && norm.startsWith(normRoot) ? norm.slice(normRoot.length) : n.name;
      out.push({
        name: n.name,
        path: n.path,
        relPath: rel,
        context: n.context || 'shared',
      });
    }
  }
  return out;
}

const quickFiles = computed<QuickFileItem[]>(() =>
  indexedQuickFiles.value.length > 0
    ? indexedQuickFiles.value
    : flattenFileTree(fileTree.value, workspaceRoot.value)
);

const ideCommands = computed<IdeCommand[]>(() => [
  { id: 'format', category: 'Editor', label: 'Format Document', shortcut: 'Shift+Alt+F', run: () => formatActiveTab() },
  {
    id: 'toggle-format-save',
    category: 'Editor',
    label: prefs.formatOnSave ? 'Disable Auto-Format on Save' : 'Enable Auto-Format on Save',
    run: () => {
      prefs.formatOnSave = !prefs.formatOnSave;
      showToast(`Auto-Format on Save: ${prefs.formatOnSave ? 'Enabled' : 'Disabled'}`);
    },
  },
  { id: 'fim', category: 'AI', label: 'Scout Inline Complete (RedM SLM)', shortcut: 'Alt+\\', run: () => triggerInlineFim() },
  {
    id: 'open-agent',
    category: 'AI',
    label: 'Open Scout Chat',
    run: () => {
      rightDockOpen.value = true;
      rightTab.value = 'agent';
    },
  },
  { id: 'sim', category: 'RedM', label: 'Simulate Active Lua File', shortcut: getShortcutKeys('simulate'), run: () => runSimulator() },
  { id: 'world-map', category: 'RedM', label: 'Resource Studio: Map & Zones', shortcut: getShortcutKeys('worldMap'), run: () => openWorldMapTab() },
  { id: 'redlookup', category: 'RedLookup', label: 'Search RedLookup (natives, peds, objects, controls)', shortcut: getShortcutKeys('redlookup'), run: () => (paletteOpen.value = true) },
  { id: 'new-res', category: 'RedM', label: 'New RedM Resource…', run: () => (wizardOpen.value = true) },
  { id: 'nui', category: 'RedM', label: 'Resource Studio: Interface', shortcut: getShortcutKeys('nuiStudio'), run: () => openNuiPreviewTab() },
  { id: 'flow-studio', category: 'RedM', label: 'Resource Studio: Logic', shortcut: getShortcutKeys('flowStudio'), run: () => openFlowStudioTab() },
  { id: 'global-replace', category: 'Editor', label: 'Search & Replace in Files', shortcut: getShortcutKeys('globalReplace'), run: () => { leftSidebarOpen.value = true; leftView.value = 'search'; showReplaceRow.value = true; } },
  { id: 'shortcuts', category: 'Settings', label: 'Edit Keyboard Shortcuts', run: () => openSettingsTab('shortcuts') },
  { id: 'scratch', category: 'File', label: 'New Lua Scratchpad', run: () => openUntitledLuaTab() },
  { id: 'open-folder', category: 'File', label: 'Open Folder…', run: () => pickWorkspace() },
  { id: 'hmr-install', category: 'HMR', label: 'Set Up Live Reload (install scout-hmr)', run: () => installScoutHmr() },
  {
    id: 'fx-toggle',
    category: 'HMR',
    label: hmrStatus.value?.fxserver_running ? 'Stop Local FXServer' : 'Start Local FXServer',
    run: () => toggleFxServer(),
  },
  {
    id: 'hmr-auto',
    category: 'HMR',
    label: autoHmrOnSave.value ? 'Pause Live Reload on Save' : 'Turn On Live Reload on Save',
    run: () => {
      autoHmrOnSave.value = !autoHmrOnSave.value;
      showToast(`Auto-HMR on Save: ${autoHmrOnSave.value ? 'Ready' : 'Paused'}`);
    },
  },
  {
    id: 'luals',
    category: 'RedLookup',
    label: 'Generate LuaLS RDR3 Native Stubs (.scout/rdr3_natives.lua)',
    run: async () => {
      if (!workspaceRoot.value) {
        showToast('Open a RedM workspace first');
        return;
      }
      showToast(await backend.generateLuaLsDefs(workspaceRoot.value));
    },
  },
  {
    id: 'theme',
    category: 'View',
    label: `Switch Theme to ${prefs.theme === 'dark' ? 'Parchment Light' : 'Saloon Dark'}`,
    run: () => {
      prefs.theme = prefs.theme === 'dark' ? 'light' : 'dark';
    },
  },
  {
    id: 'wrap',
    category: 'View',
    label: wordWrap.value ? 'Disable Word Wrap' : 'Enable Word Wrap',
    run: () => {
      wordWrap.value = !wordWrap.value;
    },
  },
  { id: 'diff', category: 'Editor', label: 'Show Unsaved Changes (Diff)', shortcut: 'Ctrl+Shift+D', run: () => { if (activeTab.value?.kind === 'code') codeViewMode.value = codeViewMode.value === 'diff' ? 'editor' : 'diff'; } },
  { id: 'outline', category: 'Editor', label: 'Go to Symbol in Active File', shortcut: 'Ctrl+Shift+O', run: () => { if (activeTab.value?.kind === 'code') toggleOutlineMenu(); } },
  { id: 'split', category: 'Editor', label: splitTabId.value ? 'Close Split Editor' : 'Split Editor Side-by-Side', shortcut: 'Ctrl+\\', run: () => toggleSplitEditor() },
  { id: 'nui-split', category: 'RedM', label: 'Preview This Interface Side by Side', run: () => openNuiSplitSideBySide() },
  { id: 'zen', category: 'View', label: isZenMode.value ? 'Exit Focus Mode' : 'Enter Focus Mode', shortcut: 'Ctrl+Shift+Z', run: () => toggleZenMode() },
  { id: 'toggle-left', category: 'View', label: 'Toggle Left Sidebar', shortcut: 'Ctrl+B', run: () => (leftSidebarOpen.value = !leftSidebarOpen.value) },
  { id: 'toggle-bottom', category: 'View', label: 'Toggle Bottom Panel', shortcut: 'Ctrl+J', run: () => (bottomPanelOpen.value = !bottomPanelOpen.value) },
  { id: 'settings-ai', category: 'Settings', label: 'Open Settings', shortcut: 'Ctrl+,', run: () => openSettingsTab() },
  { id: 'settings-models', category: 'Settings', label: 'Set Up Scout AI Models', run: () => openSettingsTab('ai') },
  { id: 'git-setup', category: 'Settings', label: 'Connect GitHub', run: () => openGitSetup() },
  { id: 'check-updates', category: 'Settings', label: 'Check for Updates', run: () => { openSettingsTab('updates'); checkForAppUpdate(); } },
  { id: 'customize', category: 'View', label: 'Open Quick Theme Drawer', run: () => (customizeOpen.value = true) },
]);

function onGlobalKeydown(ev: KeyboardEvent) {
  if (matchesShortcut(ev, 'openSettings')) {
    ev.preventDefault();
    openSettingsTab();
  } else if (matchesShortcut(ev, 'worldMap')) {
    ev.preventDefault();
    openWorldMapTab();
  } else if (matchesShortcut(ev, 'nuiStudio')) {
    ev.preventDefault();
    openNuiPreviewTab();
  } else if (matchesShortcut(ev, 'flowStudio')) {
    ev.preventDefault();
    openFlowStudioTab();
  } else if (matchesShortcut(ev, 'zenMode')) {
    ev.preventDefault();
    toggleZenMode();
  } else if (matchesShortcut(ev, 'symbolOutline')) {
    ev.preventDefault();
    if (activeTab.value?.kind === 'code') toggleOutlineMenu();
  } else if (matchesShortcut(ev, 'splitEditor')) {
    ev.preventDefault();
    toggleSplitEditor();
  } else if (matchesShortcut(ev, 'visualDiff')) {
    ev.preventDefault();
    if (activeTab.value?.kind === 'code') {
      codeViewMode.value = codeViewMode.value === 'diff' ? 'editor' : 'diff';
    }
  } else if (matchesShortcut(ev, 'toggleSidebar')) {
    ev.preventDefault();
    leftSidebarOpen.value = !leftSidebarOpen.value;
  } else if (matchesShortcut(ev, 'toggleConsole')) {
    ev.preventDefault();
    bottomPanelOpen.value = !bottomPanelOpen.value;
  } else if (matchesShortcut(ev, 'commandPalette')) {
    ev.preventDefault();
    cmdPaletteMode.value = 'commands';
    cmdPaletteOpen.value = true;
  } else if (matchesShortcut(ev, 'quickOpen')) {
    ev.preventDefault();
    cmdPaletteMode.value = 'files';
    cmdPaletteOpen.value = true;
  } else if (matchesShortcut(ev, 'globalReplace')) {
    ev.preventDefault();
    leftSidebarOpen.value = true;
    leftView.value = 'search';
    showReplaceRow.value = true;
  } else if (matchesShortcut(ev, 'globalSearch')) {
    ev.preventDefault();
    leftSidebarOpen.value = true;
    leftView.value = 'search';
  } else if (matchesShortcut(ev, 'redlookup')) {
    ev.preventDefault();
    paletteOpen.value = !paletteOpen.value;
  } else if (matchesShortcut(ev, 'inlineEdit')) {
    ev.preventDefault();
    openInlineAiEdit();
  } else if (matchesShortcut(ev, 'save')) {
    ev.preventDefault();
    saveActiveTab();
  } else if (matchesShortcut(ev, 'format')) {
    ev.preventDefault();
    formatActiveTab();
  } else if (matchesShortcut(ev, 'simulate')) {
    ev.preventDefault();
    runSimulator();
  }
}

function onGlobalClick() {
  if (outlineOpen.value) outlineOpen.value = false;
  if (wsMenuOpen.value) wsMenuOpen.value = false;
}

const wsMenuOpen = ref(false);
const booting = ref(true);
const bootMessage = ref('Waking up Scout…');

let hmrPollInterval: number | null = null;
let unlistenRedlookup: UnlistenFn | null = null;
let unlistenDragDrop: UnlistenFn | null = null;
const osDragHover = ref(false);
const LAYOUT_STORAGE_KEY = 'scout_ide_layout_v1';

function saveLayoutState() {
  try {
    localStorage.setItem(
      LAYOUT_STORAGE_KEY,
      JSON.stringify({
        sidebarWidth: sidebarWidth.value,
        rightDockWidth: rightDockWidth.value,
        bottomHeight: bottomHeight.value,
        lastWorkspace: workspaceRoot.value,
      })
    );
  } catch {
    // ignore
  }
}

watch([sidebarWidth, rightDockWidth, bottomHeight, workspaceRoot], () => {
  saveLayoutState();
});

onMounted(async () => {
  startAppUpdateChecks();

  window.addEventListener('keydown', onGlobalKeydown);
  window.addEventListener('click', onGlobalClick);
  // Restore persisted panel geometry
  try {
    const saved = JSON.parse(localStorage.getItem(LAYOUT_STORAGE_KEY) || 'null');
    if (saved) {
      if (typeof saved.sidebarWidth === 'number') sidebarWidth.value = Math.min(460, Math.max(190, saved.sidebarWidth));
      if (typeof saved.rightDockWidth === 'number') rightDockWidth.value = Math.min(540, Math.max(240, saved.rightDockWidth));
      if (typeof saved.bottomHeight === 'number') bottomHeight.value = Math.min(440, Math.max(120, saved.bottomHeight));
    }
  } catch {
    // ignore
  }
  if (isTauriRuntime()) {
    unlistenRedlookup = await listen<RedLookupStats>('scout-redlookup-ready', (ev) => {
      stats.value = ev.payload;
      inspectActiveTab();
      showToast(`Indexed ${ev.payload.total.toLocaleString()} RedLookup RDR3 entries locally!`);
    });
    try {
      unlistenDragDrop = await getCurrentWebview().onDragDropEvent(async (event) => {
        if (event.payload.type === 'enter' || event.payload.type === 'over') {
          osDragHover.value = true;
        } else if (event.payload.type === 'leave') {
          osDragHover.value = false;
        } else if (event.payload.type === 'drop') {
          osDragHover.value = false;
          const paths = event.payload.paths || [];
          for (const dropped of paths) {
            // Try opening as folder first; if it fails (it's a file), open as file tab!
            try {
              await backend.listDirectory(dropped, 1);
              await openWorkspace(dropped);
              showToast(`Opened dropped workspace: ${dropped.split(/[\\/]/).pop()}`);
              break;
            } catch {
              await openFileByPath(dropped);
            }
          }
        }
      });
    } catch {
      // ignore on non-Tauri runtimes
    }
  }
  const bootStart = performance.now();
  bootMessage.value = 'Loading RedLookup index…';
  const [st, servers] = await Promise.all([
    backend.getRedLookupStats().catch(() => null),
    backend.discoverLocalWorkspaces().catch(() => []),
  ]);
  if (st) stats.value = st;
  detectedServers.value = servers;
  bootMessage.value = st ? `${st.total.toLocaleString()} natives & assets ready` : 'Ready';
  const elapsed = performance.now() - bootStart;
  window.setTimeout(() => (booting.value = false), Math.max(0, 650 - elapsed));
  await pollHmrState().catch(() => undefined);
  hmrPollInterval = window.setInterval(() => pollHmrState().catch(() => undefined), 2500);
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKeydown);
  window.removeEventListener('click', onGlobalClick);
  unlistenRedlookup?.();
  unlistenDragDrop?.();
  if (hmrPollInterval) window.clearInterval(hmrPollInterval);
});
</script>

<template>
  <div class="workbench">
    <!-- Native OS Drag-and-Drop Overlay -->
    <div v-if="osDragHover" class="os-drop-overlay">
      <div class="os-drop-card">
        <FolderOpen :size="28" class="acc-icon" />
        <strong>Drop RedM folder or script to open in Scout IDE</strong>
        <span>Folders open as your active workspace · Lua/HTML/Images open directly in a tab</span>
      </div>
    </div>

    <!-- Boot Splash (fades out once RedLookup + workspace discovery are ready) -->
    <Transition name="splash">
      <div v-if="booting" class="boot-splash" data-tauri-drag-region>
        <div class="boot-card">
          <div class="boot-mascot"><Scout :size="64" mood="fetching" /></div>
          <div class="boot-word">Scout<span>IDE</span></div>
          <div class="boot-bar"><span></span></div>
          <div class="boot-sub">{{ bootMessage }}</div>
        </div>
      </div>
    </Transition>

    <!-- Unified Titlebar (single row: brand · workspace · command center · actions · window controls) -->
    <header class="titlebar" data-tauri-drag-region>
      <div class="tb-left" data-tauri-drag-region>
        <span class="tb-mascot" data-tauri-drag-region title="Scout IDE — by BCC Scripts · RedLookup Family">
          <Scout
            v-if="prefs.scoutVisibility !== 'hidden'"
            :size="22"
            :mood="prefs.scoutVisibility === 'lively' ? scoutMood : 'idle'"
          />
        </span>

        <div class="ws-anchor" @click.stop>
          <button
            class="ws-switch"
            :class="{ open: wsMenuOpen }"
            title="Switch workspace"
            @click="wsMenuOpen = !wsMenuOpen"
          >
            <FolderOpen :size="13" />
            <span class="ws-name">{{ workspaceRoot ? workspaceRoot.split(/[\\/]/).pop() : 'Open a workspace' }}</span>
            <ChevronDown :size="12" class="ws-chev" />
          </button>
          <Transition name="pop">
            <div v-if="wsMenuOpen" class="ws-menu">
              <button class="ws-item primary" @click="wsMenuOpen = false; pickWorkspace()">
                <FolderOpen :size="14" />
                <span>Open Folder…</span>
              </button>
              <button class="ws-item" @click="wsMenuOpen = false; wizardOpen = true">
                <FolderPlus :size="14" />
                <span>New RedM Resource…</span>
              </button>
              <template v-if="detectedServers.length">
                <div class="ws-sec">Detected on this PC</div>
                <button
                  v-for="srv in detectedServers"
                  :key="srv.path"
                  class="ws-item"
                  :class="{ current: srv.path === workspaceRoot }"
                  :title="srv.path"
                  @click="wsMenuOpen = false; openWorkspace(srv.path)"
                >
                  <Server :size="14" />
                  <span class="ws-item-name">{{ srv.label }}</span>
                  <span v-if="srv.path === workspaceRoot" class="ws-cur">Current</span>
                </button>
              </template>
            </div>
          </Transition>
        </div>

        <div v-if="analysis?.frameworks.length" class="fw-badges" data-tauri-drag-region>
          <span
            v-for="fw in analysis.frameworks.slice(0, 2)"
            :key="fw.id"
            class="fw-pill"
            :title="fw.resources.join(', ')"
          >
            {{ fw.label }} <span class="fw-count">{{ fw.resources.length }}</span>
          </span>
          <span
            v-if="analysis.frameworks.length > 2"
            class="fw-pill more"
            :title="analysis.frameworks.slice(2).map((f) => f.label).join(', ')"
          >+{{ analysis.frameworks.length - 2 }}</span>
        </div>
      </div>

      <button
        class="command-center"
        title="Search natives & assets (Ctrl+K) · Go to file (Ctrl+P) · Commands (Ctrl+Shift+P)"
        @click="paletteOpen = true"
      >
        <Search :size="13" />
        <span class="cc-label">Search natives, assets &amp; files</span>
        <span class="cc-count">{{ stats ? stats.total.toLocaleString() : '29,967' }}</span>
        <span class="kbd">Ctrl K</span>
      </button>

      <div class="tb-right" data-tauri-drag-region>
        <button
          class="run-btn"
          :class="{ busy: simulating }"
          :disabled="simulating"
          title="Run this Lua file in Scout's simulator — no game needed (F5)"
          @click="runSimulator"
        >
          <RefreshCw v-if="simulating" :size="12" class="spin" />
          <Play v-else :size="12" />
          <span class="run-label">{{ simulating ? 'Running' : 'Simulate' }}</span>
        </button>

        <button
          class="hmr-pill"
          :class="{
            connected: autoHmrOnSave && hmrStatus?.companion_connected,
            waiting: autoHmrOnSave && !hmrStatus?.companion_connected,
            off: !autoHmrOnSave,
          }"
          :title="
            !autoHmrOnSave
              ? 'Live reload is paused. Click to reload your resource in-game every time you save.'
              : hmrStatus?.companion_connected
                ? 'Connected to your server — every save reloads the resource in-game. Click to pause.'
                : 'Live reload is on, but your server is not connected yet (start it with the scout-hmr resource). Click to pause.'
          "
          @click="autoHmrOnSave = !autoHmrOnSave"
        >
          <span class="hmr-dot"></span>
          <span>{{ !autoHmrOnSave ? 'Reload off' : hmrStatus?.companion_connected ? 'Live' : 'Live reload' }}</span>
        </button>

        <div class="seg" role="group" aria-label="Layout">
          <button
            :class="{ active: leftSidebarOpen }"
            aria-label="Toggle side panel"
            title="Side panel (Ctrl+B)"
            @click="leftSidebarOpen = !leftSidebarOpen"
          >
            <PanelLeft :size="14" />
          </button>
          <button
            :class="{ active: bottomPanelOpen }"
            aria-label="Toggle bottom panel"
            title="Problems, simulator & server console (Ctrl+J)"
            @click="bottomPanelOpen = !bottomPanelOpen"
          >
            <PanelBottom :size="14" />
          </button>
          <button
            :class="{ active: rightDockOpen }"
            aria-label="Toggle Scout panel"
            title="Scout chat & RedLookup"
            @click="rightDockOpen = !rightDockOpen"
          >
            <PanelRight :size="14" />
          </button>
          <span class="seg-div"></span>
          <button
            :class="{ active: isZenMode }"
            aria-label="Focus mode"
            title="Focus mode — hide every panel (Ctrl+Shift+Z)"
            @click="toggleZenMode"
          >
            <Maximize2 :size="13" />
          </button>
        </div>

        <WindowControls />
      </div>
    </header>

    <!-- Main Resizable 3-Pane IDE Body (the labelled rail stays put even when the side panel is closed) -->
    <div
      class="main-grid"
      :class="{ resizing: draggingPane !== null }"
      :style="{
        '--rail-w': `${railWidth}px`,
        gridTemplateColumns: `${leftSidebarOpen ? sidebarWidth + railWidth - 44 : railWidth}px ${leftSidebarOpen ? 4 : 0}px minmax(0, 1fr) ${rightDockOpen ? 4 : 0}px ${rightDockOpen ? rightDockWidth : 0}px`,
      }"
    >
      <!-- Left Activity Rail + Independently Collapsible Explorer/Side Drawer -->
      <aside class="sidebar" :class="{ collapsed: !leftSidebarOpen }">
        <!-- Rail: side panels on top, full workspaces in the middle, Settings pinned at the bottom.
             Every destination has a word under it; one icon means one thing across the whole app. -->
        <nav class="rail" aria-label="Main navigation">
          <button
            :class="{ active: leftSidebarOpen && leftView === 'explorer' }"
            title="Files — browse your workspace (Ctrl+B)"
            @click="selectLeftRailView('explorer')"
          >
            <Files :size="18" />
            <span class="rail-label">Files</span>
          </button>
          <button
            :class="{ active: leftSidebarOpen && leftView === 'search' }"
            title="Search & replace across files (Ctrl+Shift+F)"
            @click="selectLeftRailView('search')"
          >
            <Search :size="18" />
            <span class="rail-label">Search</span>
          </button>
          <button
            :class="{ active: leftSidebarOpen && leftView === 'events' }"
            title="Events & exports — who triggers what, and who listens, across resources"
            @click="selectLeftRailView('events')"
          >
            <Radio :size="18" />
            <span class="rail-label">Events</span>
          </button>
          <button
            :class="{ active: leftSidebarOpen && leftView === 'snippets' }"
            title="Snippets for Feather, VORP, BCC, RSG, jo_libs & kibook"
            @click="selectLeftRailView('snippets')"
          >
            <Braces :size="18" />
            <span class="rail-label">Snippets</span>
          </button>
          <div class="rail-sep"></div>
          <button
            :class="{ active: activeTab?.kind === 'studio' }"
            title="Resource Studio — build a resource visually, with Scout, or as code"
            @click="openStudio()"
          >
            <Blocks :size="18" />
            <span class="rail-label">Studio</span>
          </button>
          <button
            :class="{ active: activeTab?.kind === 'graph' }"
            title="Resource graph — which resources depend on which"
            @click="openResourceGraphTab"
          >
            <Network :size="18" />
            <span class="rail-label">Graph</span>
          </button>
          <button
            :class="{ active: activeTab?.kind === 'git' }"
            title="Git & Release — commit changes, check escrow, package a release zip"
            @click="openGitReleaseTab"
          >
            <GitBranch :size="18" />
            <span class="rail-label">Release</span>
          </button>
          <div class="rail-spacer"></div>
          <button
            :class="{ active: activeTab?.kind === 'settings' }"
            title="Settings (Ctrl+,)"
            @click="openSettingsTab()"
          >
            <SettingsIcon :size="18" />
            <span class="rail-label">Settings</span>
          </button>
        </nav>

        <!-- Fixed min-width: while the panel animates open, content is clipped instead of re-wrapping word by word -->
        <div v-if="leftSidebarOpen" class="side-panel" :style="{ minWidth: `${sidebarWidth - 45}px` }">
          <!-- Explorer View -->
          <template v-if="leftView === 'explorer'">
            <div class="side-head">
              <span>FILES</span>
              <div class="side-head-actions">
                <button
                  v-if="workspaceRoot"
                  class="mini-btn"
                  title="New File in workspace root"
                  @click="startInlineCreate(workspaceRoot, 'file')"
                >
                  <FilePlus :size="13" />
                </button>
                <button
                  v-if="workspaceRoot"
                  class="mini-btn"
                  title="New Folder in workspace root"
                  @click="startInlineCreate(workspaceRoot, 'folder')"
                >
                  <FolderPlus :size="13" />
                </button>
                <button
                  v-if="workspaceRoot"
                  class="mini-btn"
                  title="Refresh workspace"
                  @click="refreshWorkspace"
                >
                  <RefreshCw :size="13" :class="{ spin: scanning }" />
                </button>
                <button
                  class="mini-btn"
                  title="Hide side panel (Ctrl+B)"
                  @click="leftSidebarOpen = false"
                >
                  <PanelLeftClose :size="13" />
                </button>
              </div>
            </div>

            <!-- Inline Rename Bar -->
            <div v-if="inlineRename" class="inline-create">
              <span class="muted mono">Rename:</span>
              <input
                ref="inlineRenameInput"
                v-model="inlineRename.name"
                @keydown.enter="commitInlineRename"
                @keydown.esc="inlineRename = null"
              />
              <div class="ic-btns">
                <button class="ic-ok" @click="commitInlineRename">Rename</button>
                <button class="ic-cancel" @click="inlineRename = null">Cancel</button>
              </div>
            </div>

            <!-- Inline Create File / Folder Bar -->
            <div v-if="inlineCreate" class="inline-create">
              <span class="muted mono">New {{ inlineCreate.kind }}:</span>
              <input
                ref="inlineCreateInput"
                v-model="inlineCreate.name"
                placeholder="e.g. client.lua or utils"
                @keydown.enter="commitInlineCreate"
                @keydown.esc="inlineCreate = null"
              />
              <div class="ic-btns">
                <button class="ic-ok" @click="commitInlineCreate">Create</button>
                <button class="ic-cancel" @click="inlineCreate = null">Cancel</button>
              </div>
            </div>

            <div v-if="!workspaceRoot" class="side-welcome">
              <Scout v-if="prefs.scoutVisibility === 'lively'" :size="40" mood="idle" />
              <p class="fell">Pick a trail, partner.</p>
              <button class="btn-primary full" @click="pickWorkspace">
                <FolderOpen :size="14" /> Open Folder
              </button>
              <button class="btn-ghost full" @click="wizardOpen = true">
                <Plus :size="14" /> New RedM Resource
              </button>
              <button class="btn-ghost full" @click="openStudio('overview')">
                <Blocks :size="14" /> Open Resource Studio
              </button>
              <p class="side-hint">
                Build one resource three ways — visually, with Scout AI, or as code. Map, Logic, Database, Interface &amp; Prompts all compile into the same files.
              </p>

              <div v-if="detectedServers.length" class="detected-list">
                <div class="sub-head">Detected on this PC</div>
                <button
                  v-for="srv in detectedServers"
                  :key="srv.path"
                  class="detected-btn"
                  @click="openWorkspace(srv.path)"
                >
                  <span class="mono">{{ srv.label }}</span>
                  <span class="detected-path">{{ srv.path }}</span>
                </button>
              </div>
            </div>

            <div v-else class="tree-scroll">
              <div v-if="scanning" class="scout-progress"></div>
              <div v-if="scanning && fileTree.length === 0" class="tree-skeleton" aria-label="Loading workspace">
                <div v-for="n in 9" :key="n" class="tree-skel-row" :style="{ paddingLeft: `${(n % 3) * 14 + 10}px` }">
                  <span class="skeleton" style="width: 14px; height: 12px"></span>
                  <span class="skeleton skeleton-line" :style="{ width: `${40 + ((n * 17) % 45)}%`, margin: 0 }"></span>
                </div>
              </div>
              <FileTreeNode
                v-for="node in fileTree"
                :key="node.path"
                :node="node"
                :active-path="activeTab?.path ?? null"
                @open-file="handleOpenNode"
                @create-in="startInlineCreate($event.dirPath, $event.kind)"
                @delete-node="handleDeleteNode"
                @context-menu="openExplorerContextMenu"
              />
            </div>
          </template>

          <!-- Global Workspace Search & Multi-File Replace -->
          <template v-else-if="leftView === 'search'">
            <div class="side-head">
              <span>SEARCH &amp; REPLACE</span>
              <div class="side-head-actions">
                <span class="muted mono">{{ workspaceSearchHits.length }}</span>
                <button
                  class="mini-btn"
                  :class="{ active: showReplaceRow }"
                  title="Toggle Replace Row (Ctrl+Shift+H)"
                  @click="showReplaceRow = !showReplaceRow"
                >
                  <Replace :size="13" />
                </button>
              </div>
            </div>
            <div class="side-search search-stack">
              <div class="search-input-row">
                <input v-model="workspaceSearchQuery" placeholder="Find across workspace or open tabs…" />
                <button
                  class="sr-flag"
                  :class="{ active: workspaceSearchCase }"
                  title="Match Case"
                  @click="workspaceSearchCase = !workspaceSearchCase"
                >
                  Aa
                </button>
                <button
                  class="sr-flag"
                  :class="{ active: workspaceSearchRegex }"
                  title="Use Regular Expression"
                  @click="workspaceSearchRegex = !workspaceSearchRegex"
                >
                  .*
                </button>
              </div>
              <div v-if="showReplaceRow" class="search-input-row">
                <input
                  v-model="workspaceReplaceText"
                  placeholder="Replace with…"
                  @keydown.enter="runGlobalReplace()"
                />
                <button
                  class="sr-replace-all"
                  :disabled="workspaceSearchHits.length === 0"
                  title="Replace All Matches"
                  @click="runGlobalReplace()"
                >
                  <ReplaceAll :size="13" />
                </button>
              </div>
              <input
                v-model="workspaceSearchGlob"
                class="glob-in"
                placeholder="Files filter (e.g. *.lua, client/)"
              />
            </div>
            <div class="event-list">
              <div v-if="searchingWorkspace" class="side-empty">Searching…</div>
              <div v-else-if="workspaceSearchQuery.length < 2" class="side-empty">
                Type 2+ characters to search &amp; replace across {{ workspaceRoot ? 'your RedM workspace' : 'open tabs (or open a folder for full server search)' }}.
              </div>
              <div v-else-if="workspaceSearchHits.length === 0" class="side-empty">
                No matches for "{{ workspaceSearchQuery }}".
              </div>
              <div v-for="grp in groupedSearchHits" :key="grp.file_path" class="ev-group-card">
                <div class="ev-group-head">
                  <span class="ev-name mono">{{ grp.file_name }}</span>
                  <div class="sr-grp-actions">
                    <span class="ctx-badge" :class="`ctx-${grp.context}`">{{ grp.hits.length }}</span>
                    <button
                      v-if="showReplaceRow"
                      class="sr-file-rep"
                      title="Replace matches in this file"
                      @click="runGlobalReplace(grp.file_path)"
                    >
                      Replace
                    </button>
                  </div>
                </div>
                <div class="ev-group-links">
                  <button
                    v-for="(hit, idx) in grp.hits"
                    :key="`${hit.file_path}:${hit.line}:${idx}`"
                    class="ev-link-row"
                    @click="openFileByPath(hit.file_path, hit.line)"
                  >
                    <span class="mono muted">Ln {{ hit.line }}</span>
                    <span class="ev-name mono">{{ hit.preview }}</span>
                  </button>
                </div>
              </div>
            </div>
          </template>

          <!-- Cross-Resource Event & Export Graph -->
          <template v-else-if="leftView === 'events'">
            <div class="side-head">
              <span>EVENTS &amp; EXPORTS</span>
              <span class="muted mono">{{ analysis?.events.length ?? 0 }}</span>
            </div>
            <div class="side-search">
              <input v-model="eventFilter" placeholder="Filter NetEvents, RPCs, exports…" />
            </div>
            <div class="event-list">
              <div v-if="!analysis" class="side-empty">
                Open a server folder and Scout pairs every event trigger with its listener — and flags the ones nobody is listening to.
              </div>
              <div v-for="grp in groupedEvents" :key="grp.name" class="ev-group-card">
                <div class="ev-group-head">
                  <span class="ev-name mono">{{ grp.name }}</span>
                  <span class="pair-badge" :class="grp.paired ? 'paired' : 'orphan'">
                    {{ grp.exports.length ? 'export' : grp.paired ? 'paired' : 'unmatched' }}
                  </span>
                </div>
                <div class="ev-group-links">
                  <button
                    v-for="(ev, li) in [...grp.listeners, ...grp.emitters, ...grp.exports]"
                    :key="`${ev.file_path}:${ev.line}:${li}`"
                    class="ev-link-row"
                    @click="openFileByPath(ev.file_path, ev.line)"
                  >
                    <span class="ev-kind">{{ ev.kind.replace('_', ' ') }}</span>
                    <span class="muted mono">{{ ev.resource }}:{{ ev.line }}</span>
                  </button>
                </div>
              </div>
            </div>
          </template>

          <!-- RedM Framework Snippets -->
          <template v-else-if="leftView === 'snippets'">
            <div class="side-head">
              <span>SNIPPETS</span>
            </div>
            <div class="snippet-scroll">
              <div v-for="fw in frameworkPacks.frameworks" :key="fw.id" class="fw-group">
                <div class="fw-group-title">{{ fw.name }}</div>
                <button
                  v-for="snip in fw.snippets"
                  :key="snip.title"
                  class="snip-card"
                  @click="insertSnippet(snip.code)"
                >
                  <div class="snip-top">
                    <span>{{ snip.title }}</span>
                    <span class="ctx-badge" :class="`ctx-${snip.context}`">{{ snip.context }}</span>
                  </div>
                  <span class="muted">Click to insert at cursor</span>
                </button>
              </div>
            </div>
          </template>
        </div>
      </aside>

      <!-- Left Resize Handle -->
      <div
        v-show="leftSidebarOpen"
        class="resize-handle-x col-lhandle"
        :class="{ dragging: draggingPane === 'left' }"
        @pointerdown="startResize('left', $event)"
      ></div>

      <!-- Center Multi-Kind Tabs + Breadcrumb + Bottom Console -->
      <main
        class="center"
        :class="{ resizing: draggingPane !== null }"
        :style="{
          gridTemplateRows: `36px minmax(0, 1fr) ${bottomPanelOpen ? 4 : 0}px ${bottomPanelOpen ? bottomHeight : 0}px`,
        }"
      >
        <!-- Multi-Kind Tab Bar -->
        <div class="tabbar">
          <div class="tabs">
            <div
              v-for="tab in tabs"
              :key="tab.id"
              class="tab"
              :class="{
                active: tab.id === activeTabId,
                dragging: dragTabId === tab.id,
                'drop-target': dropTargetTabId === tab.id,
              }"
              draggable="true"
              @dragstart="onTabDragStart($event, tab.id)"
              @dragover.prevent="onTabDragOver(tab.id)"
              @dragleave="dropTargetTabId === tab.id && (dropTargetTabId = null)"
              @drop.prevent="onTabDrop(tab.id)"
              @dragend="onTabDragEnd"
              @click="activeTabId = tab.id"
              @auxclick.middle.prevent="closeTab(tab.id)"
              @contextmenu="openTabContextMenu($event, tab)"
            >
              <MonitorPlay v-if="tab.kind === 'nui-preview'" :size="12" class="tab-kind-icon nui" />
              <Workflow v-else-if="tab.kind === 'flow'" :size="12" class="tab-kind-icon flow" />
              <MapIcon v-else-if="tab.kind === 'map'" :size="12" class="tab-kind-icon map" />
              <ImageIcon v-else-if="tab.kind === 'image'" :size="12" class="tab-kind-icon img" />
              <SettingsIcon v-else-if="tab.kind === 'settings'" :size="12" class="tab-kind-icon" />
              <Plus v-else-if="tab.kind === 'launcher'" :size="12" class="tab-kind-icon" />
              <Blocks v-else-if="tab.kind === 'studio' || tab.kind === 'assembler'" :size="12" class="tab-kind-icon studio" />
              <Network v-else-if="tab.kind === 'graph'" :size="12" class="tab-kind-icon" />
              <GitBranch v-else-if="tab.kind === 'git'" :size="12" class="tab-kind-icon" />
              <span v-else class="ctx-badge" :class="`ctx-${tab.context}`" :title="ctxTitle(tab.context)">{{ ctxShort(tab.context) }}</span>
              <span class="tab-name">{{ tab.name }}</span>
              <span
                v-if="tab.kind === 'code' && tab.content !== tab.savedContent"
                class="dirty-dot"
                title="Unsaved changes"
              ></span>
              <button class="tab-close" aria-label="Close tab" @click.stop="closeTab(tab.id)">
                <X :size="12" />
              </button>
            </div>
            <button class="new-tab-btn" title="New tab" @click="openNewTabLauncher">
              <Plus :size="14" />
            </button>
          </div>

          <div class="tabbar-tools">
            <button
              v-if="activeTab?.kind === 'code'"
              class="mini-tool"
              :class="{ active: Boolean(splitTab) }"
              title="Split editor (Ctrl+\)"
              @click="toggleSplitEditor()"
            >
              <Columns2 :size="13" />
            </button>
            <button
              v-if="activeTab?.kind === 'code'"
              class="mini-tool"
              title="Tidy up formatting (Shift+Alt+F)"
              @click="formatActiveTab"
            >
              <AlignLeft :size="13" />
            </button>
            <button
              v-if="activeTab?.kind === 'code'"
              class="mini-tool"
              :class="{ active: wordWrap }"
              title="Wrap long lines"
              @click="wordWrap = !wordWrap"
            >
              <WrapText :size="13" />
            </button>
            <button v-if="activeTab?.kind === 'code'" class="save-btn" @click="saveActiveTab" title="Save (Ctrl+S)">
              <Save :size="13" /> Save
            </button>
          </div>
        </div>

        <!-- Active Tab Surface (Breadcrumb + Code / Visual Diff / Visual Manifest / Image / NUI / Settings) -->
        <div class="editor-area" :class="{ 'has-crumb': activeTab?.kind === 'code' }">
          <!-- Apple Xcode / Zed-Style 28px Breadcrumb & Smart Context Bar -->
          <div v-if="activeTab?.kind === 'code'" class="breadcrumb-bar">
            <div class="crumb-trail">
              <template v-for="(seg, sidx) in activeBreadcrumbs" :key="sidx">
                <ChevronRight v-if="sidx > 0" :size="11" class="crumb-sep" />
                <span class="crumb-seg" :class="{ current: sidx === activeBreadcrumbs.length - 1 }">{{ seg }}</span>
              </template>
              <span class="crumb-ctx" :class="`ctx-${activeTab.context}`">{{ activeTab.context }}</span>

              <!-- Interactive Lua / RedM Symbol Outline Jump Dropdown (Ctrl+Shift+O) -->
              <template v-if="activeFileSymbols.length > 0">
                <ChevronRight :size="11" class="crumb-sep" />
                <div class="outline-anchor" @click.stop>
                  <button
                    class="outline-trigger"
                    :class="{ active: outlineOpen }"
                    title="Jump to a function, event or thread in this file (Ctrl+Shift+O)"
                    @click="toggleOutlineMenu"
                  >
                    <ListTree :size="11" />
                    <span v-if="currentEnclosingSymbol" class="sym-kind" :class="`sk-${currentEnclosingSymbol.kind}`">
                      {{ currentEnclosingSymbol.kind }}
                    </span>
                    <span class="outline-label">{{ currentEnclosingSymbol?.label ?? 'Outline' }}</span>
                    <span class="outline-count">{{ activeFileSymbols.length }}</span>
                    <ChevronDown :size="11" />
                  </button>

                  <div v-if="outlineOpen" class="outline-popover">
                    <input
                      ref="outlineInputRef"
                      v-model="outlineFilter"
                      class="outline-search"
                      placeholder="Filter symbols, events, callbacks…"
                      @keydown.esc="outlineOpen = false"
                      @keydown.enter="filteredFileSymbols[0] && jumpToOutlineSymbol(filteredFileSymbols[0])"
                    />
                    <div class="outline-list">
                      <div v-if="filteredFileSymbols.length === 0" class="outline-empty">
                        No matching symbols
                      </div>
                      <button
                        v-for="sym in filteredFileSymbols"
                        :key="`${sym.kind}:${sym.label}:${sym.line}`"
                        class="outline-row"
                        :class="{ current: currentEnclosingSymbol?.line === sym.line }"
                        @click="jumpToOutlineSymbol(sym)"
                      >
                        <span class="sym-kind" :class="`sk-${sym.kind}`">{{ sym.kind }}</span>
                        <span class="outline-sym-name mono">{{ sym.label }}</span>
                        <span class="outline-sym-line mono">Ln {{ sym.line }}</span>
                      </button>
                    </div>
                  </div>
                </div>
              </template>
            </div>

            <div class="crumb-actions">
              <button
                v-if="isActiveManifest"
                class="crumb-pill"
                :class="{ active: codeViewMode === 'manifest' }"
                title="Edit this manifest as a form instead of code"
                @click="codeViewMode = codeViewMode === 'manifest' ? 'editor' : 'manifest'"
              >
                <FileCog :size="11" />
                <span>{{ codeViewMode === 'manifest' ? 'Edit as Code' : 'Edit as Form' }}</span>
              </button>
              <button
                v-if="isActiveNuiFile"
                class="crumb-pill"
                title="See this interface rendered live, next to its code"
                @click="openNuiSplitSideBySide"
              >
                <MonitorPlay :size="11" />
                <span>Preview</span>
              </button>
              <button
                v-if="activeLuaSpatialCount > 0"
                class="crumb-pill map-pill"
                title="See and move this file's coordinates and zones on the map"
                @click="openActiveFileOnMap"
              >
                <MapIcon :size="11" />
                <span>Show on Map</span>
                <span class="crumb-count">{{ activeLuaSpatialCount }}</span>
              </button>
              <button
                class="crumb-pill"
                :class="{ active: inlineEditOpen }"
                title="Tell Scout what to change in this file or selection (Ctrl+I)"
                @click="openInlineAiEdit"
              >
                <Sparkles :size="11" />
                <span>Ask Scout</span>
              </button>
              <button
                class="crumb-pill"
                :class="{ active: codeViewMode === 'diff', dirty: activeTab.content !== activeTab.savedContent }"
                title="Compare with the last saved version (Ctrl+Shift+D)"
                @click="codeViewMode = codeViewMode === 'diff' ? 'editor' : 'diff'"
              >
                <DiffIcon :size="11" />
                <span>{{ codeViewMode === 'diff' ? 'Back to Editor' : 'Changes' }}</span>
              </button>
            </div>
          </div>

          <InlineAiEditBar
            v-if="inlineEditOpen && activeTab?.kind === 'code'"
            :file-path="activeTab.path"
            :file-content="activeTab.content"
            :selected-text="cursorPos.selectedText"
            :diagnostics="activeDiagnostics"
            :workspace-root="workspaceRoot"
            @close="inlineEditOpen = false; inlineEditDiff = null"
            @preview-diff="inlineEditDiff = $event"
            @apply="applyInlineAiEdit"
            @toast="showToast"
          />

          <div v-if="inlineEditDiff && activeTab?.kind === 'code'" class="code-surface">
            <DiffViewer
              :file-name="activeTab.name"
              :original="inlineEditDiff.before"
              :modified="inlineEditDiff.after"
              original-label="Current File"
              :modified-label="`Proposed: ${inlineEditDiff.instruction.slice(0, 48)}`"
              @close="inlineEditDiff = null"
              @revert="inlineEditDiff = null; inlineEditOpen = false"
            />
          </div>

          <div v-else-if="checkpointDiff" class="code-surface">
            <DiffViewer
              :file-name="checkpointDiff.path.split(/[\\/]/).pop() || checkpointDiff.path"
              :original="checkpointDiff.before_content"
              :modified="checkpointDiff.after_content"
              :original-label="`Pre-Edit Checkpoint (${checkpointDiff.tool})`"
              modified-label="Current File"
              @close="checkpointDiff = null"
              @revert="revertActiveCheckpointDiff"
            />
          </div>

          <div
            v-else-if="activeTab?.kind === 'code'"
            class="code-surface"
            :class="{ 'is-split': Boolean(splitTab) }"
          >
            <div class="split-pane primary-pane">
              <VisualManifestEditor
                v-if="codeViewMode === 'manifest' && isActiveManifest"
                v-model="activeTab.content"
                @switch-to-code="codeViewMode = 'editor'"
              />
              <DiffViewer
                v-else-if="codeViewMode === 'diff'"
                :file-name="activeTab.name"
                :original="activeTab.savedContent"
                :modified="activeTab.content"
                @close="codeViewMode = 'editor'"
                @revert="activeTab.content = activeTab.savedContent; codeViewMode = 'editor'; showToast(`Reverted ${activeTab.name}`)"
              />
              <CodeMirrorEditor
                v-else
                ref="editorRef"
                v-model="activeTab.content"
                :file-path="activeTab.path"
                :diagnostics="activeDiagnostics"
                :symbols="activeSymbols"
                :word-wrap="wordWrap"
                :ghost-text="ghostText"
                @save="saveActiveTab"
                @format="formatActiveTab"
                @trigger-fim="triggerInlineFim"
                @accept-ghost="ghostText = null"
                @select-symbol="handleSelectSymbol"
                @cursor-change="cursorPos = $event"
                @context-menu="openEditorContextMenu"
                @goto-definition="handleGoToDefinition"
              />
            </div>

            <!-- Side-by-Side Secondary Split Pane (Client↔Server / Code↔NUI Preview) -->
            <div v-if="splitTab" class="split-pane secondary-pane">
              <div class="split-header">
                <div class="split-picker-wrap">
                  <span class="ctx-badge" :class="`ctx-${splitTab.context}`" :title="ctxTitle(splitTab.context)">{{ ctxShort(splitTab.context) }}</span>
                  <select
                    class="split-select"
                    :value="splitTab.id"
                    aria-label="Choose tab for split pane"
                    @change="splitTabId = ($event.target as HTMLSelectElement).value; splitDiffMode = false"
                  >
                    <option
                      v-for="t in tabs.filter((x) => x.kind === 'code' || x.kind === 'nui-preview' || x.kind === 'image')"
                      :key="t.id"
                      :value="t.id"
                    >
                      {{ t.name }}
                    </option>
                  </select>
                </div>
                <div class="split-actions">
                  <button
                    v-if="splitTab.kind === 'code'"
                    class="crumb-pill"
                    :class="{ active: splitDiffMode }"
                    @click="splitDiffMode = !splitDiffMode"
                  >
                    {{ splitDiffMode ? 'Code' : 'Diff' }}
                  </button>
                  <button
                    class="split-close-btn"
                    title="Close Split Pane"
                    aria-label="Close Split Pane"
                    @click="splitTabId = null; splitDiffMode = false"
                  >
                    <X :size="12" />
                  </button>
                </div>
              </div>

              <div class="split-body">
                <DiffViewer
                  v-if="splitTab.kind === 'code' && splitDiffMode"
                  :file-name="splitTab.name"
                  :original="splitTab.savedContent"
                  :modified="splitTab.content"
                  @close="splitDiffMode = false"
                  @revert="splitTab.content = splitTab.savedContent; splitDiffMode = false; showToast(`Reverted ${splitTab.name}`)"
                />
                <CodeMirrorEditor
                  v-else-if="splitTab.kind === 'code'"
                  v-model="splitTab.content"
                  :file-path="splitTab.path"
                  :diagnostics="[]"
                  :symbols="splitTab.id === activeTab.id ? activeSymbols : []"
                  :word-wrap="wordWrap"
                  @save="saveActiveTab"
                  @select-symbol="handleSelectSymbol"
                />
                <NuiPreviewSandbox
                  v-else-if="splitTab.kind === 'nui-preview'"
                  :resource-name="splitTab.nuiResource ?? 'scout_preview'"
                  :html-content="liveNuiHtml"
                  :reload-nonce="nuiReloadNonce"
                  @sync-html="handleSyncVisualNuiHtml"
                  @generate-lua="handleGenerateVisualNuiLua"
                  @wire-all="handleWireAllNui"
                />
                <ImagePreviewTab
                  v-else-if="splitTab.kind === 'image'"
                  :name="splitTab.name"
                  :path="splitTab.path"
                  :data-url="splitTab.dataUrl ?? ''"
                />
              </div>
            </div>
          </div>

          <ImagePreviewTab
            v-else-if="activeTab?.kind === 'image'"
            :name="activeTab.name"
            :path="activeTab.path"
            :data-url="activeTab.dataUrl ?? ''"
          />

          <NuiPreviewSandbox
            v-else-if="activeTab?.kind === 'nui-preview'"
            :resource-name="activeTab.nuiResource ?? 'scout_preview'"
            :html-content="liveNuiHtml"
            :reload-nonce="nuiReloadNonce"
            @sync-html="handleSyncVisualNuiHtml"
            @generate-lua="handleGenerateVisualNuiLua"
            @wire-all="handleWireAllNui"
          />

          <ResourceStudioShell
            v-else-if="activeTab?.kind === 'studio'"
            v-model:part="studioPart"
            v-model:view-mode="studioView"
            :resources="analysis?.resources ?? []"
            :workspace-root="workspaceRoot"
            :saving="studioSaving"
            @ask-scout="askScoutAboutPart"
            @open-files="openStudioFiles"
            @bind="bindStudioResource($event)"
            @save="saveStudioResource"
          >
            <ResourceAssemblerTab
              v-if="studioPart === 'overview' || studioPart === 'prompts' || studioPart === 'assets'"
              embedded
              :mode="studioPart === 'overview' ? 'assembler' : studioPart"
              :workspace-root="workspaceRoot"
              @open-generated-file="openGeneratedFileTab"
              @insert-code="insertSnippet"
              @simulate-code="simulateCustomSnippet"
              @workspace-changed="refreshWorkspace"
              @toast="showToast"
              @save-resource="saveStudioResource"
            />
            <Rdr3WorldMapTab
              v-else-if="studioPart === 'map'"
              embedded
              :active-file-path="lastActiveCodeTab?.path ?? null"
              :active-file-content="lastActiveCodeTab?.content ?? null"
              :active-file-name="lastActiveCodeTab?.name ?? null"
              @insert-code="insertSnippet"
              @jump-to-code="handleJumpFromMapToCode"
              @patch-code-feature="handlePatchCodeFromMap"
              @toast="showToast"
            />
            <RedmFlowBuilderTab
              v-else-if="studioPart === 'logic' || studioPart === 'database'"
              embedded
              :resource-name="resourceName || 'scout_resource'"
              @open-generated-file="openGeneratedFileTab"
              @wire-manifest="wireManifestAutomatically({ dbDriver: $event.dbDriver, includeNui: $event.includeNui, includeFlow: true })"
              @toast="showToast"
            />
            <NuiPreviewSandbox
              v-else
              :resource-name="resourceName || 'scout_resource'"
              :html-content="liveNuiHtml"
              :reload-nonce="nuiReloadNonce"
              @sync-html="handleSyncVisualNuiHtml"
              @generate-lua="handleGenerateVisualNuiLua"
              @wire-all="handleWireAllNui"
            />
          </ResourceStudioShell>

          <RedmFlowBuilderTab
            v-else-if="activeTab?.kind === 'flow'"
            :resource-name="workspaceRoot ? workspaceRoot.split(/[\\/]/).pop() || 'scout_resource' : 'scout_resource'"
            @open-generated-file="openGeneratedFileTab"
            @wire-manifest="wireManifestAutomatically({ dbDriver: $event.dbDriver, includeNui: $event.includeNui, includeFlow: true })"
            @toast="showToast"
          />

          <Rdr3WorldMapTab
            v-else-if="activeTab?.kind === 'map'"
            :active-file-path="lastActiveCodeTab?.path ?? null"
            :active-file-content="lastActiveCodeTab?.content ?? null"
            :active-file-name="lastActiveCodeTab?.name ?? null"
            @insert-code="insertSnippet"
            @jump-to-code="handleJumpFromMapToCode"
            @patch-code-feature="handlePatchCodeFromMap"
            @toast="showToast"
          />

          <ResourceGraphTab
            v-else-if="activeTab?.kind === 'graph'"
            :analysis="analysis"
            :workspace-root="workspaceRoot"
            @open-file="openFileByPath"
            @restart-resource="restartResourceFromGraph"
            @rescan="refreshWorkspace"
          />

          <ResourceAssemblerTab
            v-else-if="activeTab?.kind === 'assembler'"
            :workspace-root="workspaceRoot"
            @open-generated-file="openGeneratedFileTab"
            @insert-code="insertSnippet"
            @simulate-code="simulateCustomSnippet"
            @workspace-changed="refreshWorkspace"
            @toast="showToast"
          />

          <GitReleaseTab
            v-else-if="activeTab?.kind === 'git'"
            v-model:view="gitView"
            :workspace-root="workspaceRoot"
            :resources="analysis?.resources ?? []"
            @open-file="openFileByPath"
            @toast="showToast"
          />

          <SettingsTab
            v-else-if="activeTab?.kind === 'settings'"
            :initial-section="activeTab.settingsSection ?? 'setup'"
            :stats="stats"
            :workspace-root="workspaceRoot"
            :auto-hmr-on-save="autoHmrOnSave"
            :hmr-status="hmrStatus"
            :hmr-installed="(analysis?.resources ?? []).some((r) => r.name === 'scout-hmr')"
            @open-git-setup="openGitSetup"
            @open-folder="pickWorkspace"
            @stats-updated="stats = $event"
            @toggle-auto-hmr="autoHmrOnSave = $event"
            @install-hmr="installScoutHmr"
            @toast="showToast"
          />

          <!-- New Tab: two plain questions — where do you want to start, and what do you want to build?
               The build cards ARE the Studio parts (same names, hints and icons), so nothing has two names. -->
          <div v-else class="launcher">
            <div class="launcher-inner">
              <Scout :size="48" mood="idle" />
              <h2 class="empty-heading">What are we building, partner?</h2>

              <section class="launch-group">
                <h3 class="launch-label">Start</h3>
                <div class="launcher-grid">
                  <button class="launch-card" @click="pickWorkspace">
                    <FolderOpen :size="18" class="acc-icon" />
                    <strong>Open Folder</strong>
                    <span>A RedM server or a single resource</span>
                  </button>
                  <button class="launch-card" @click="wizardOpen = true">
                    <FolderPlus :size="18" class="acc-icon" />
                    <strong>New Resource</strong>
                    <span>Guided setup for Feather, VORP, BCC, RSG &amp; more</span>
                  </button>
                  <button class="launch-card" @click="openUntitledLuaTab">
                    <FileCode2 :size="18" class="acc-icon" />
                    <strong>Scratchpad</strong>
                    <span>Try Lua &amp; natives, run it with F5</span>
                  </button>
                </div>
              </section>

              <section class="launch-group">
                <h3 class="launch-label">Build in Resource Studio</h3>
                <div class="launcher-grid">
                  <button
                    v-for="p in launcherParts"
                    :key="p.id"
                    class="launch-card"
                    @click="openStudio(p.id)"
                  >
                    <component :is="STUDIO_PART_ICONS[p.id]" :size="18" class="acc-icon" />
                    <strong>{{ p.label }}</strong>
                    <span>{{ p.hint }}</span>
                  </button>
                </div>
              </section>

              <div class="launch-links">
                <button @click="paletteOpen = true"><BookOpenText :size="13" /> Search RedLookup <span class="kbd">Ctrl K</span></button>
                <button @click="openStarterManifestTab"><FileCog :size="13" /> Edit an fxmanifest</button>
                <button @click="openSettingsTab()"><SettingsIcon :size="13" /> Settings</button>
              </div>
            </div>
          </div>
        </div>

        <!-- Bottom Resize Handle -->
        <div
          v-show="bottomPanelOpen"
          class="resize-handle-y row-bhandle"
          :class="{ dragging: draggingPane === 'bottom' }"
          @pointerdown="startResize('bottom', $event)"
        ></div>

        <!-- 3-Tab Pro Bottom Panel: Diagnostics | Lua 5.4 Simulator | FXServer & HMR Console -->
        <section class="bottom-panel row-bpanel" :class="{ closed: !bottomPanelOpen }" :inert="!bottomPanelOpen">
          <div class="bottom-head">
            <div class="bottom-tabs">
              <button :class="{ active: bottomTab === 'diagnostics' }" title="Issues Scout found in this file" @click="bottomTab = 'diagnostics'">
                <AlertCircle :size="11" /> Problems
                <span v-if="activeDiagnostics.length" class="pill-count" :class="{ err: errorCount > 0 }">{{ activeDiagnostics.length }}</span>
              </button>
              <button :class="{ active: bottomTab === 'simulator' }" title="Output from running this file in Scout's Lua simulator" @click="bottomTab = 'simulator'">
                <Play :size="11" /> Simulator
              </button>
              <button :class="{ active: bottomTab === 'hmr' }" title="Your local FXServer console and live-reload log" @click="bottomTab = 'hmr'">
                <Terminal :size="11" /> Server Console
                <span v-if="hmrStatus?.companion_connected" class="live-dot"></span>
              </button>
            </div>

            <div class="spacer"></div>

            <template v-if="bottomTab === 'diagnostics'">
              <span class="diag-count err"><AlertCircle :size="12" /> {{ errorCount }}</span>
              <span class="diag-count warn"><AlertTriangle :size="12" /> {{ warnCount }}</span>
              <span class="diag-count info"><Info :size="12" /> {{ activeDiagnostics.length - errorCount - warnCount }}</span>
            </template>

            <template v-else-if="bottomTab === 'simulator'">
              <span v-if="simResult" class="mono muted">
                {{ simResult.ok ? '✓ Passed' : '✕ Error' }} · {{ simResult.duration_ms }}ms ·
                {{ simResult.natives.length }} natives · {{ simResult.events.length }} events
              </span>
              <button class="mini-action" @click="runSimulator">
                <Play :size="11" /> Run (F5)
              </button>
            </template>

            <template v-else-if="bottomTab === 'hmr'">
              <button class="mini-action" @click="installScoutHmr" title="Adds the scout-hmr resource to your server so saves reload in-game without relogging">
                <Download :size="11" /> Set up live reload
              </button>
              <button class="mini-action" :class="{ danger: hmrStatus?.fxserver_running }" @click="toggleFxServer">
                <Square v-if="hmrStatus?.fxserver_running" :size="11" />
                <Play v-else :size="11" />
                {{ hmrStatus?.fxserver_running ? 'Stop server' : 'Start server' }}
              </button>
            </template>
          </div>

          <!-- Diagnostics Tab -->
          <div v-if="bottomTab === 'diagnostics'" class="diag-list">
            <div v-if="activeDiagnostics.length === 0" class="diag-clean">
              <span class="ok-dot"></span>
              No problems in this file. Scout checks the manifest, native hashes, security and performance as you type.
            </div>
            <div
              v-for="(d, i) in activeDiagnostics"
              :key="`${d.code}-${d.line}-${i}`"
              class="diag-row"
              @click="editorRef?.jumpToLine(d.line)"
            >
              <span class="diag-sev" :class="`sev-${d.severity}`">{{ d.code }}</span>
              <span class="diag-msg">{{ d.message }}</span>
              <span v-if="d.suggestion" class="diag-sug">{{ d.suggestion }}</span>
              <button
                v-if="canQuickFix(d.code)"
                class="fix-btn"
                @click.stop="applyQuickFix(d)"
              >
                <Lightbulb :size="11" /> Fix
              </button>
              <span class="diag-loc mono">Ln {{ d.line }}:{{ d.col }}</span>
            </div>
          </div>

          <!-- Lua 5.4 Simulator + Resmon & Event Timeline Profiler Tab -->
          <SimProfilerPanel v-else-if="bottomTab === 'simulator'" :result="simResult" />

          <!-- FXServer & HMR Console Tab -->
          <div v-else class="hmr-console">
            <div class="hmr-logs">
              <div
                v-for="(line, idx) in hmrLogs"
                :key="idx"
                class="sim-line mono"
                :class="`sim-${line.level}`"
              >
                <span class="muted">{{ line.timestamp }}</span>
                <span class="sim-tag">{{ line.source }}</span>
                <span>
                  <template v-for="(seg, si) in parseFxLogSegments(line.message)" :key="si">
                    <button
                      v-if="seg.ref"
                      class="stack-link"
                      title="Click to jump to file & line"
                      @click="openFxStackRef(seg.ref)"
                    >
                      {{ seg.text }}
                    </button>
                    <template v-else>{{ seg.text }}</template>
                  </template>
                </span>
              </div>
            </div>
            <div class="fx-input-bar">
              <span class="mono muted">FXServer &gt;</span>
              <input
                v-model="fxCmdInput"
                placeholder="Type a server command — e.g. refresh, ensure my-script, resmon"
                @keydown.enter="sendFxCmd"
              />
              <button class="mini-action" @click="sendFxCmd">
                <Send :size="11" /> Send
              </button>
            </div>
          </div>
        </section>
      </main>

      <!-- Right Resize Handle -->
      <div
        v-show="rightDockOpen"
        class="resize-handle-x col-rhandle"
        :class="{ dragging: draggingPane === 'right' }"
        @pointerdown="startResize('right', $event)"
      ></div>

      <!-- Right Dock: RedLookup Inspector & Scout Agent Panel (kept mounted so chat state survives toggling) -->
      <aside class="right-dock col-rdock" :class="{ closed: !rightDockOpen }" :inert="!rightDockOpen">
        <div class="right-dock-inner" :style="{ minWidth: `${rightDockWidth - 1}px` }">
        <div class="dock-tabs" role="tablist">
          <button :class="{ active: rightTab === 'agent' }" title="Chat with Scout, your RedM coding partner" @click="rightTab = 'agent'">
            <Sparkles :size="13" /> Scout
          </button>
          <button :class="{ active: rightTab === 'inspector' }" title="Details for the native, ped, object or control you clicked" @click="rightTab = 'inspector'">
            <BookOpenText :size="13" /> RedLookup
          </button>
        </div>

        <RedLookupInspector
          v-show="rightTab === 'inspector'"
          :entry="selectedEntry"
          @insert="insertSnippet"
        />

        <ScoutAgentPanel
          v-show="rightTab === 'agent'"
          :workspace-root="workspaceRoot"
          :active-file-path="activeTab?.kind === 'code' ? activeTab.path : null"
          :active-file-content="activeTab?.kind === 'code' ? activeTab.content : null"
          :selected-text="cursorPos.selectedText"
          :active-diagnostics="activeDiagnostics"
          :pending-prompt="pendingAgentPrompt"
          @insert-code="insertSnippet"
          @open-file="openFileByPath"
          @inspect-checkpoint-diff="handleInspectCheckpointDiff"
          @files-edited="handleAgentEditedFiles"
          @open-settings="openSettingsTab"
          @consume-pending="pendingAgentPrompt = null"
          @toast="showToast"
        />
        </div>
      </aside>
    </div>

    <!-- Status Bar -->
    <footer class="statusbar">
      <div class="status-left">
        <button
          class="status-btn"
          :class="{ err: errorCount > 0, warn: errorCount === 0 && warnCount > 0 }"
          title="Show problems in this file (Ctrl+J)"
          @click="bottomPanelOpen = true; bottomTab = 'diagnostics'"
        >
          <AlertCircle :size="11" /> {{ errorCount }}
          <AlertTriangle :size="11" class="status-gap" /> {{ warnCount }}
        </button>
        <span class="muted">RedM · Lua 5.4</span>
        <span v-if="hmrStatus" class="muted" :title="`Live-reload bridge on port ${hmrStatus.bridge_port}`">
          <span class="status-dot" :class="{ on: hmrStatus.companion_connected }"></span>
          {{ hmrStatus.companion_connected ? 'Server connected' : 'Server not connected' }}
        </span>
      </div>
      <div class="status-right">
        <span v-if="cursorPos.selectedChars > 0" class="mono acc-sel">
          ({{ cursorPos.selectedLines }} {{ cursorPos.selectedLines === 1 ? 'line' : 'lines' }}, {{ cursorPos.selectedChars }} chars)
        </span>
        <span v-if="activeTab?.kind === 'code'" class="mono">Ln {{ cursorPos.line }}, Col {{ cursorPos.col }}</span>
        <span v-if="activeTab?.kind === 'code'" class="mono muted">UTF-8</span>
      </div>
    </footer>

    <!-- Modals & Toast -->
    <CommandPalette
      :open="cmdPaletteOpen"
      :mode="cmdPaletteMode"
      :commands="ideCommands"
      :files="quickFiles"
      @close="cmdPaletteOpen = false"
      @open-file="openFileByPath"
      @switch-mode="cmdPaletteMode = $event"
    />

    <RedLookupPalette
      :open="paletteOpen"
      @close="paletteOpen = false"
      @insert="insertSnippet"
      @select="handleSelectSymbol"
    />

    <NewResourceWizard
      :open="wizardOpen"
      :workspace-root="workspaceRoot"
      @close="wizardOpen = false"
      @created="handleResourceCreated"
      @toast="showToast"
    />

    <CustomizeDrawer
      :open="customizeOpen"
      :stats="stats"
      :workspace-root="workspaceRoot"
      @close="customizeOpen = false"
      @stats-updated="stats = $event"
      @toast="showToast"
    />

    <ContextMenu
      :open="ctxMenu.open"
      :x="ctxMenu.x"
      :y="ctxMenu.y"
      :items="ctxMenu.items"
      @close="ctxMenu.open = false"
    />

    <UpdatePrompt :unsaved-count="unsavedTabCount" @save-all="saveAllTabs" />

    <Transition name="toast">
      <div v-if="toastMsg" class="scout-toast">
        <Scout :size="22" mood="copied" />
        <span>{{ toastMsg }}</span>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.workbench {
  display: grid;
  grid-template-rows: 38px 1fr 24px;
  height: 100vh;
  width: 100vw;
  background: var(--bg);
  color: var(--text);
  overflow: hidden;
}

/* ---------- Unified Titlebar ---------- */
.titlebar {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 10px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
  user-select: none;
  z-index: 60;
}
.tb-left,
.tb-right {
  flex: 1 1 0;
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  height: 100%;
}
.tb-right { justify-content: flex-end; gap: 6px; }
.tb-mascot {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  flex-shrink: 0;
}
.tb-mascot :deep(*) { pointer-events: none; }

.ws-anchor { position: relative; min-width: 0; }
.ws-switch {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 240px;
  height: 26px;
  padding: 0 8px 0 9px;
  border-radius: 7px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--text);
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}
.ws-switch:hover,
.ws-switch.open { background: var(--chip); border-color: var(--line2); }
.ws-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ws-chev { color: var(--muted); transition: transform 180ms var(--ease); flex-shrink: 0; }
.ws-switch.open .ws-chev { transform: rotate(180deg); }
.ws-menu {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  width: 290px;
  padding: 6px;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  z-index: 80;
  display: flex;
  flex-direction: column;
  gap: 1px;
  transform-origin: top left;
}
.ws-sec {
  padding: 8px 9px 4px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--muted);
}
.ws-item {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 7px 9px;
  border-radius: 8px;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 12.5px;
  text-align: left;
  cursor: pointer;
}
.ws-item:hover { background: var(--chip); }
.ws-item.primary { color: var(--acc); font-weight: 600; }
.ws-item.current { background: var(--acc-soft); }
.ws-item-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--mono); font-size: 12px; }
.ws-cur { font-size: 10px; color: var(--acc); font-weight: 600; }

.command-center {
  flex: 0 1 420px;
  min-width: 180px;
  height: 26px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 6px 0 10px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
  transition: border-color 160ms var(--ease), color 160ms var(--ease), box-shadow 200ms var(--ease);
}
.command-center:hover {
  border-color: var(--acc-border);
  color: var(--text);
  box-shadow: 0 0 0 3px var(--acc-soft);
}
.cc-label { flex: 1; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cc-count { font-family: var(--mono); font-size: 10.5px; color: var(--muted); opacity: 0.8; }
.command-center .kbd { flex-shrink: 0; }

.seg {
  display: inline-flex;
  align-items: center;
  gap: 1px;
  padding: 2px;
  height: 26px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line);
}
.seg button {
  width: 26px;
  height: 20px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.seg button:hover { color: var(--text); background: var(--chip); }
.seg button.active { color: var(--text); background: var(--chip); box-shadow: inset 0 0 0 1px var(--line2); }
.seg-div { width: 1px; height: 14px; background: var(--line2); margin: 0 2px; }

.hmr-dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
.hmr-pill.connected .hmr-dot { animation: pulse-dot 1.8s var(--ease) infinite; }
@keyframes pulse-dot {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.35; }
}

@media (max-width: 1260px) {
  .cc-count, .run-label, .fw-badges { display: none; }
}
@media (max-width: 1080px) {
  .cc-label { display: none; }
  .command-center { flex: 0 0 auto; min-width: 0; }
}

/* ---------- Boot Splash ---------- */
.boot-splash {
  position: fixed;
  inset: 0;
  z-index: 5000;
  display: flex;
  align-items: center;
  justify-content: center;
  background: radial-gradient(circle at 50% 42%, #2a1817 0%, var(--bg) 62%);
}
.boot-card { display: flex; flex-direction: column; align-items: center; gap: 12px; }
.boot-mascot { animation: boot-float 2.4s var(--ease) infinite; }
.boot-word { font-family: var(--slab); font-size: 26px; letter-spacing: 0.02em; color: var(--text); }
.boot-word span { color: var(--acc); margin-left: 6px; }
.boot-bar { width: 180px; height: 3px; border-radius: 999px; background: var(--line2); overflow: hidden; }
.boot-bar span {
  display: block;
  width: 40%;
  height: 100%;
  border-radius: inherit;
  background: var(--acc);
  animation: boot-indeterminate 1.1s var(--ease) infinite;
}
.boot-sub { font-size: 12px; color: var(--muted); }
@keyframes boot-float { 0%, 100% { transform: translateY(0); } 50% { transform: translateY(-6px); } }
@keyframes boot-indeterminate { 0% { transform: translateX(-110%); } 100% { transform: translateX(260%); } }
.splash-leave-active { transition: opacity 380ms var(--ease), transform 380ms var(--ease); }
.splash-leave-to { opacity: 0; transform: scale(1.03); }
.pop-enter-active { transition: opacity 140ms var(--ease), transform 180ms var(--spring); }
.pop-leave-active { transition: opacity 100ms var(--ease), transform 100ms var(--ease); }
.pop-enter-from,
.pop-leave-to { opacity: 0; transform: scale(0.96) translateY(-4px); }

.fw-badges {
  display: flex;
  align-items: center;
  gap: 5px;
  overflow: hidden;
}
.fw-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--acc-soft);
  border: 1px solid var(--acc-border);
  color: var(--acc);
  font-size: 10.5px;
  font-weight: 500;
  white-space: nowrap;
}
.fw-pill.more { background: var(--chip); border-color: var(--line2); color: var(--muted); }
.fw-count { font-family: var(--mono); font-size: 10px; opacity: 0.8; }

.run-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 10px;
  border-radius: 8px;
  background: var(--acc);
  color: var(--on-acc);
  border: none;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  transition: filter 140ms var(--ease), transform 120ms var(--ease);
}
.run-btn:hover:not(:disabled) { filter: brightness(1.08); }
.run-btn.busy { opacity: 0.85; cursor: progress; }
.hmr-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 26px;
  padding: 0 9px;
  border-radius: 999px;
  background: var(--ok-bg);
  border: 1px solid var(--ok-line);
  color: var(--ok);
  font-family: var(--mono);
  font-size: 11px;
  cursor: pointer;
}
.hmr-pill {
  font-family: var(--sans);
  font-weight: 500;
  white-space: nowrap;
}
/* On, but nothing to talk to yet: must not look "green and fine" */
.hmr-pill.waiting {
  background: var(--subtle);
  border-color: var(--line2);
  color: var(--text2);
}
.hmr-pill.waiting .hmr-dot { background: var(--warn); }
.hmr-pill.off {
  background: transparent;
  border-color: var(--line2);
  color: var(--muted);
}
.hmr-pill.off .hmr-dot { background: transparent; box-shadow: inset 0 0 0 1.5px var(--faint); }
.icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 26px;
  border-radius: 7px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.icon-btn:hover,
.icon-btn.active {
  background: var(--chip);
  color: var(--text);
  border-color: var(--line2);
}

.main-grid {
  display: grid;
  min-height: 0;
  overflow: hidden;
  transition: grid-template-columns 240ms var(--ease);
}
.main-grid.resizing,
.center.resizing { transition: none !important; }
.main-grid > .sidebar { grid-column: 1; grid-row: 1; }
.main-grid > .col-lhandle { grid-column: 2; grid-row: 1; }
.main-grid > .center { grid-column: 3; grid-row: 1; transition: grid-template-rows 240ms var(--ease); }
.main-grid > .col-rhandle { grid-column: 4; grid-row: 1; }
.main-grid > .col-rdock { grid-column: 5; grid-row: 1; }
.center > .row-bhandle { grid-row: 3; }
.center > .row-bpanel { grid-row: 4; min-height: 0; overflow: hidden; }
.bottom-panel.closed { border-top-color: transparent !important; }
.right-dock { min-width: 0; overflow: hidden; }
.right-dock.closed { border-left-color: transparent !important; }
.right-dock-inner { width: 100%; height: 100%; display: flex; flex-direction: column; min-height: 0; }
.right-dock-inner > :not(.dock-tabs) { flex: 1 1 auto; min-height: 0; }
.center { grid-template-columns: minmax(0, 1fr); min-width: 0; }
.center > * { min-width: 0; }

.sidebar {
  display: grid;
  grid-template-columns: var(--rail-w, 56px) 1fr;
  background: var(--bar);
  border-right: 1px solid var(--line);
  min-height: 0;
  overflow: hidden;
}
.sidebar.collapsed {
  grid-template-columns: var(--rail-w, 56px);
}
.rail-sep {
  width: 22px;
  height: 1px;
  background: var(--line2);
  margin: 4px 0;
}
.rail {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding: 6px 0;
  border-right: 1px solid var(--line);
  background: var(--bg);
  min-height: 0;
  overflow: hidden;
}
.rail button {
  width: calc(var(--rail-w, 56px) - 8px);
  height: 44px;
  border-radius: 9px;
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  flex-shrink: 0;
  transition: color 140ms var(--ease), background 140ms var(--ease);
}
.rail-label {
  font-size: 10px;
  font-weight: 500;
  line-height: 1;
  letter-spacing: 0.01em;
  white-space: nowrap;
}
.rail button:hover { color: var(--text); background: var(--subtle); }
.rail button.active { color: var(--acc); background: var(--acc-soft); }
.rail button.active .rail-label { font-weight: 600; }
.rail-spacer { flex: 1 1 auto; min-height: 4px; }
:root[data-density='compact'] .rail { gap: 6px; padding: 8px 0; }
:root[data-density='compact'] .rail button { width: 32px; height: 32px; border-radius: 8px; }
:root[data-density='compact'] .rail-label { display: none; }

.side-panel { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
.side-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 9px 10px;
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--faint);
  border-bottom: 1px solid var(--line);
}
.side-head-actions { display: flex; gap: 2px; }
.mini-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.mini-btn:hover { background: var(--chip); color: var(--text); }

.inline-create {
  padding: 8px;
  background: var(--subtle);
  border-bottom: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.inline-create input {
  padding: 5px 8px;
  border-radius: 6px;
  background: var(--code);
  border: 1px solid var(--acc-border);
  color: var(--text);
  font-family: var(--mono);
  font-size: 12px;
  outline: none;
}
.ic-btns { display: flex; gap: 6px; }
.ic-ok {
  flex: 1;
  background: var(--acc);
  color: var(--on-acc);
  border: none;
  border-radius: 5px;
  padding: 4px;
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.ic-cancel {
  background: var(--chip);
  color: var(--text);
  border: 1px solid var(--line2);
  border-radius: 5px;
  padding: 4px 8px;
  font-size: 11px;
  cursor: pointer;
}

.side-welcome {
  padding: 16px 12px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  text-align: center;
  overflow-y: auto;
}
.fell { font-family: var(--fell); font-style: italic; font-size: 15px; color: var(--text2); margin: 0; }
.btn-primary.full,
.btn-ghost.full {
  width: 100%;
  display: inline-flex;
  justify-content: center;
  align-items: center;
  gap: 6px;
  border-radius: 8px;
  padding: 7px 10px;
  font-size: 12px;
  cursor: pointer;
}
.btn-primary.full { background: var(--acc); color: var(--on-acc); border: none; font-weight: 600; }
.btn-ghost.full { background: var(--subtle); color: var(--text); border: 1px solid var(--line2); }
.detected-list { width: 100%; display: flex; flex-direction: column; gap: 5px; margin-top: 6px; text-align: left; }
.sub-head { font-size: 10.5px; text-transform: uppercase; letter-spacing: 0.05em; color: var(--faint); }
.detected-btn {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 7px 9px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
  color: var(--text);
  cursor: pointer;
  text-align: left;
}
.detected-btn:hover { border-color: var(--acc-border); }
.detected-path { font-size: 10.5px; color: var(--faint); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tree-scroll { flex: 1; overflow-y: auto; padding: 6px; }
.side-search { padding: 8px; border-bottom: 1px solid var(--line); }
.side-search input {
  width: 100%;
  padding: 6px 8px;
  border-radius: 6px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.event-list,
.snippet-scroll { flex: 1; overflow-y: auto; padding: 6px; display: flex; flex-direction: column; gap: 4px; }
.side-empty { padding: 14px 10px; color: var(--muted); font-size: 12px; line-height: 1.5; }
.event-row {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 6px 8px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid transparent;
  color: var(--text);
  cursor: pointer;
  text-align: left;
}
.event-row:hover { border-color: var(--acc-border); }
.ev-group-card {
  padding: 7px 8px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.ev-group-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}
.pair-badge {
  font-family: var(--mono);
  font-size: 9.5px;
  text-transform: uppercase;
  padding: 1px 6px;
  border-radius: 999px;
  flex-shrink: 0;
}
.pair-badge.paired { background: var(--ok-bg); color: var(--ok); border: 1px solid var(--ok-line); }
.pair-badge.orphan { background: var(--warn-bg); color: var(--warn); border: 1px solid var(--warn-line); }
.ev-group-links { display: flex; flex-direction: column; gap: 2px; }
.ev-link-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 3px 5px;
  border-radius: 5px;
  border: none;
  background: transparent;
  color: var(--text2);
  font-size: 11px;
  cursor: pointer;
}
.ev-link-row:hover { background: var(--surface); color: var(--text); }
.event-top { display: flex; justify-content: space-between; align-items: center; font-size: 10.5px; }
.ev-kind {
  font-family: var(--mono);
  font-size: 9.5px;
  text-transform: uppercase;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--chip);
  color: var(--acc);
}
.ev-name { font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.fw-group { display: flex; flex-direction: column; gap: 5px; margin-bottom: 10px; }
.fw-group-title { font-size: 11px; font-weight: 600; color: var(--acc); padding: 2px 4px; }
.snip-card {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 8px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
  color: var(--text);
  cursor: pointer;
  text-align: left;
  font-size: 12px;
}
.snip-card:hover { border-color: var(--acc-border); }
.snip-top { display: flex; justify-content: space-between; align-items: center; gap: 6px; }

.center {
  display: grid;
  min-width: 0;
  min-height: 0;
}
.tabbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
  padding: 0 8px;
  gap: 8px;
}
.tabs { display: flex; align-items: center; gap: 2px; overflow-x: auto; flex: 1; min-width: 0; scrollbar-width: none; }
.tabs::-webkit-scrollbar { display: none; }
.tab {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 9px;
  border-radius: 7px 7px 0 0;
  color: var(--muted);
  cursor: pointer;
  font-size: 12px;
  border: 1px solid transparent;
  border-bottom: none;
  white-space: nowrap;
}
.tab.active { background: var(--code); color: var(--text); border-color: var(--line); }
.tab.dragging { opacity: 0.42; }
.tab.drop-target { box-shadow: inset 2px 0 0 var(--acc); background: var(--acc-soft); }
.tab-kind-icon.nui { color: #caa8f5; }
.tab-kind-icon.flow { color: #9fd8ae; }
.tab-kind-icon.map { color: #e0a44a; }
.tab-kind-icon.img { color: #6fa8e8; }
.tab-kind-icon.studio { color: var(--acc); }
.tab-kind-icon { flex-shrink: 0; }
.search-stack { display: flex; flex-direction: column; gap: 5px; }
.search-input-row { display: flex; align-items: center; gap: 4px; }
.search-input-row input { flex: 1; min-width: 0; }
.sr-flag,
.sr-replace-all {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 26px;
  height: 26px;
  padding: 0 5px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--muted);
  font-family: var(--mono);
  font-size: 11px;
  cursor: pointer;
}
.sr-flag.active { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); font-weight: 700; }
.sr-replace-all { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); }
.sr-replace-all:disabled { opacity: 0.35; cursor: not-allowed; }
.glob-in { font-size: 11px !important; opacity: 0.85; }
.sr-grp-actions { display: flex; align-items: center; gap: 5px; }
.sr-file-rep {
  padding: 1px 6px;
  border-radius: 4px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  font-size: 10px;
  font-weight: 600;
  cursor: pointer;
}
.dirty-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--acc); }
.tab-close { border: none; background: transparent; color: var(--faint); cursor: pointer; padding: 2px; border-radius: 4px; }
.tab-close:hover { color: var(--text); background: var(--chip); }
.new-tab-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.new-tab-btn:hover { background: var(--chip); color: var(--text); }
.tabbar-tools { display: flex; align-items: center; gap: 5px; flex-shrink: 0; }
.mini-tool {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 6px;
  border: 1px solid var(--line);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.mini-tool.active { background: var(--acc-soft); color: var(--acc); border-color: var(--acc-border); }
.save-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 9px;
  border-radius: 6px;
  background: var(--chip);
  border: 1px solid var(--line2);
  color: var(--text);
  font-size: 11.5px;
  cursor: pointer;
}
.save-btn:hover { border-color: var(--acc-border); }

.top-divider {
  width: 1px;
  height: 16px;
  background: var(--line2);
  margin: 0 2px;
}

.editor-area {
  min-height: 0;
  overflow: hidden;
  background: var(--code);
  display: flex;
  flex-direction: column;
}
.code-surface {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  display: flex;
}
.code-surface.is-split {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
}
.split-pane {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.secondary-pane {
  border-left: 1px solid var(--line2);
  background: var(--code);
}
.split-header {
  height: 28px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 0 10px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
}
.split-picker-wrap {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.split-select {
  background: transparent;
  border: 1px solid transparent;
  border-radius: 5px;
  color: var(--text);
  font-family: var(--mono);
  font-size: 11.5px;
  padding: 2px 4px;
  outline: none;
  cursor: pointer;
  max-width: 220px;
}
.split-select:hover,
.split-select:focus {
  border-color: var(--line2);
  background: var(--subtle);
}
.split-select option {
  background: var(--surface);
  color: var(--text);
}
.split-actions {
  display: flex;
  align-items: center;
  gap: 5px;
}
.split-close-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: 5px;
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.split-close-btn:hover {
  background: var(--chip);
  color: var(--text);
}
.split-body {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}
.breadcrumb-bar {
  height: 28px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 0 12px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
  font-size: 11.5px;
}
.crumb-trail,
.crumb-actions {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  white-space: nowrap;
}
.crumb-trail { flex: 1 1 auto; overflow: hidden; }
.crumb-actions { flex-shrink: 0; }
.crumb-sep { color: var(--faint); flex-shrink: 0; }
.crumb-seg {
  color: var(--muted);
  font-family: var(--mono);
  font-size: 11px;
  white-space: nowrap;
}
.crumb-seg.current { color: var(--text); font-weight: 500; }
.crumb-ctx {
  margin-left: 4px;
  font-family: var(--mono);
  font-size: 9.5px;
  text-transform: uppercase;
  padding: 1px 6px;
  border-radius: 999px;
}
.outline-anchor {
  position: relative;
  display: inline-flex;
  align-items: center;
}
.outline-trigger {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 7px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--text2);
  font-size: 11px;
  cursor: pointer;
  max-width: 240px;
}
.outline-trigger:hover,
.outline-trigger.active {
  background: var(--subtle);
  border-color: var(--line2);
  color: var(--text);
}
.outline-label {
  font-family: var(--mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.outline-count {
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--faint);
  padding: 0 4px;
  border-radius: 999px;
  background: var(--chip);
}
.outline-popover {
  position: absolute;
  top: calc(100% + 5px);
  left: 0;
  width: 320px;
  max-height: 310px;
  display: flex;
  flex-direction: column;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  z-index: 1400;
  overflow: hidden;
}
.outline-search {
  width: 100%;
  padding: 8px 10px;
  border: none;
  border-bottom: 1px solid var(--line);
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.outline-list {
  flex: 1;
  overflow-y: auto;
  padding: 4px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.outline-empty {
  padding: 14px;
  text-align: center;
  color: var(--muted);
  font-size: 11.5px;
}
.outline-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px 8px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--text2);
  font-size: 11.5px;
  cursor: pointer;
  text-align: left;
}
.outline-row:hover,
.outline-row.current {
  background: var(--subtle);
  color: var(--text);
}
.outline-sym-name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.outline-sym-line {
  font-size: 10px;
  color: var(--faint);
  flex-shrink: 0;
}
.sym-kind {
  font-family: var(--mono);
  font-size: 9px;
  font-weight: 700;
  text-transform: uppercase;
  padding: 1px 4px;
  border-radius: 4px;
  flex-shrink: 0;
}
.sk-fn { background: rgba(224, 164, 74, 0.16); color: #e0a44a; }
.sk-net { background: rgba(231, 107, 107, 0.16); color: #f08a8a; }
.sk-evt { background: rgba(111, 168, 232, 0.16); color: #8ec1f2; }
.sk-nui { background: rgba(180, 140, 232, 0.16); color: #caa8f5; }
.sk-cmd { background: rgba(111, 185, 138, 0.16); color: #9fd8ae; }
.sk-exp { background: rgba(224, 164, 74, 0.22); color: #f0bc68; }
.sk-thr { background: var(--chip); color: var(--muted); }
.crumb-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 8px;
  border-radius: 6px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--text2);
  font-size: 11px;
  cursor: pointer;
  white-space: nowrap;
  flex-shrink: 0;
  transition: border-color 140ms, background 140ms, color 140ms, transform 100ms;
}
.crumb-pill.map-pill {
  border-color: rgba(224, 164, 74, 0.44);
  color: #f0bc68;
}
.crumb-pill.map-pill:hover {
  background: rgba(224, 164, 74, 0.14);
}
.crumb-pill:hover { border-color: var(--acc-border); color: var(--text); }
.crumb-pill:active { transform: scale(0.97); }
.crumb-pill.active {
  background: var(--acc-soft);
  border-color: var(--acc);
  color: var(--acc);
  font-weight: 600;
}
.crumb-pill.dirty::after {
  content: '';
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--warn);
}

/* New Tab Launcher */
.launcher {
  height: 100%;
  overflow-y: auto;
  display: flex;
  padding: 28px;
}
.launcher-inner {
  margin: auto;
  width: 100%;
  max-width: 720px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  text-align: center;
}
.empty-heading { margin: 0 0 4px; font-family: var(--slab); font-size: 20px; }
.launch-group { width: 100%; display: flex; flex-direction: column; gap: 8px; margin-top: 10px; }
.launch-label {
  margin: 0;
  text-align: left;
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--faint);
}
.launcher-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
  gap: 10px;
}
.launch-links {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 4px 6px;
  margin-top: 14px;
}
.launch-links button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 10px;
  border: none;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
}
.launch-links button:hover { background: var(--subtle); color: var(--text); }
.launch-card {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 5px;
  padding: 13px 14px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--line2);
  color: var(--text);
  cursor: pointer;
  text-align: left;
}
.launch-card:hover { border-color: var(--acc); background: var(--subtle); }
.launch-card strong { font-size: 13px; }
.launch-card span { font-size: 11.5px; color: var(--muted); line-height: 1.4; }
.acc-icon { color: var(--acc); }

/* Bottom Panel */
.bottom-panel {
  display: flex;
  flex-direction: column;
  background: var(--bar);
  border-top: 1px solid var(--line);
  min-height: 0;
}
.bottom-head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 4px 10px;
  border-bottom: 1px solid var(--line);
  font-size: 11.5px;
  white-space: nowrap;
  overflow-x: auto;
  scrollbar-width: none;
  flex-shrink: 0;
}
.bottom-tabs { display: flex; gap: 4px; flex-shrink: 0; }
.bottom-tabs button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 9px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.bottom-tabs button.active { background: var(--acc-soft); color: var(--acc); }
.pill-count {
  font-family: var(--mono);
  font-size: 10px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--chip);
  color: var(--text2);
}
.pill-count.err { background: var(--err-bg); color: var(--err); }
.live-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--ok); }
.mini-action {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px 8px;
  border-radius: 6px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text);
  font-size: 11px;
  cursor: pointer;
}
.mini-action:hover { border-color: var(--acc-border); }
.mini-action.danger { border-color: var(--err-line); color: var(--err); }

.diag-count { display: inline-flex; align-items: center; gap: 4px; font-family: var(--mono); }
.diag-count.err { color: var(--err); }
.diag-count.warn { color: var(--warn); }
.diag-count.info { color: var(--info); }
.spacer { flex: 1; }

.diag-list,
.sim-console {
  flex: 1;
  overflow-y: auto;
  padding: 6px;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.diag-clean { display: flex; align-items: center; gap: 8px; padding: 10px; color: var(--ok); font-size: 12px; }
.diag-clean.muted { color: var(--muted); }
.ok-dot { width: 7px; height: 7px; border-radius: 50%; background: var(--ok); }
.diag-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 5px 8px;
  border-radius: 6px;
  background: var(--subtle);
  color: var(--text);
  cursor: pointer;
  font-size: 12px;
}
.diag-row:hover { background: var(--chip); }
.diag-sev { font-family: var(--mono); font-size: 10.5px; padding: 1px 6px; border-radius: 4px; font-weight: 600; }
.sev-error { background: var(--err-bg); color: var(--err); }
.sev-warning { background: var(--warn-bg); color: var(--warn); }
.sev-info { background: var(--info-bg); color: var(--info); }
.diag-sug { color: var(--muted); font-size: 11.5px; }
.fix-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 5px;
  background: var(--acc-soft);
  border: 1px solid var(--acc-border);
  color: var(--acc);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.diag-loc { margin-left: auto; color: var(--faint); font-size: 11px; }

.sim-line {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 3px 6px;
  border-radius: 4px;
  font-size: 11.5px;
  line-height: 1.45;
}
.sim-tag {
  font-size: 9.5px;
  text-transform: uppercase;
  padding: 0 5px;
  border-radius: 4px;
  background: var(--chip);
  color: var(--muted);
  flex-shrink: 0;
}
.sim-native { color: var(--ok); }
.sim-event { color: var(--info); }
.sim-hmr { color: var(--acc); }
.sim-warn { color: var(--warn); }
.sim-error { color: var(--err); background: var(--err-bg); }

.hmr-console {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.hmr-logs {
  flex: 1;
  overflow-y: auto;
  padding: 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.fx-input-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 5px 10px;
  border-top: 1px solid var(--line);
  background: var(--code);
}
.fx-input-bar input {
  flex: 1;
  background: transparent;
  border: none;
  outline: none;
  color: var(--text);
  font-family: var(--mono);
  font-size: 12px;
}

.right-dock {
  display: flex;
  flex-direction: column;
  background: var(--bar);
  border-left: 1px solid var(--line);
  min-height: 0;
  overflow: hidden;
}
.dock-tabs { display: flex; gap: 4px; padding: 6px; border-bottom: 1px solid var(--line); }
.dock-tabs button {
  flex: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 6px 8px;
  border-radius: 7px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
}
.dock-tabs button.active { background: var(--acc-soft); color: var(--acc); font-weight: 600; }
.agent-placeholder {
  flex: 1;
  padding: 20px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  text-align: center;
  gap: 10px;
}
.agent-title { font-family: var(--slab); font-size: 16px; }
.agent-roadmap { text-align: left; font-size: 12px; color: var(--muted); line-height: 1.6; padding-left: 18px; margin: 4px 0 0; }

.statusbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 0 12px;
  background: var(--bar);
  border-top: 1px solid var(--line);
  font-size: 11px;
}
.status-left,
.status-right { display: flex; align-items: center; gap: 14px; }
.status-left > span { display: inline-flex; align-items: center; gap: 6px; }
.status-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 18px;
  padding: 0 6px;
  margin-left: -6px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 11px;
  cursor: pointer;
}
.status-gap { margin-left: 5px; }
.status-btn:hover { background: var(--chip); color: var(--text); }
.status-btn.err { color: var(--err); }
.status-btn.warn { color: var(--warn); }
.status-dot { width: 6px; height: 6px; border-radius: 50%; box-shadow: inset 0 0 0 1.5px var(--faint); }
.status-dot.on { background: var(--ok); box-shadow: none; }
.crumb-count {
  font-family: var(--mono);
  font-size: 10px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--chip);
  color: inherit;
}
.mono { font-family: var(--mono); }
.muted { color: var(--muted); }
.acc-sel { color: var(--acc); }

.scout-toast {
  position: fixed;
  bottom: 38px;
  right: 18px;
  left: auto;
  transform: none;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 7px 14px;
  border-radius: 999px;
  background: var(--surface);
  border: 1px solid var(--acc-border);
  color: var(--text);
  box-shadow: var(--shadow);
  font-size: 12.5px;
  z-index: 2600;
  pointer-events: none;
}
.toast-enter-active,
.toast-leave-active { transition: opacity 180ms var(--ease), transform 220ms var(--spring); }
.toast-enter-from,
.toast-leave-to { opacity: 0; transform: translateY(10px) scale(0.98); }
.spin { animation: spin 1s linear infinite; }
@keyframes spin { from { transform: rotate(0); } to { transform: rotate(360deg); } }
.stack-link {
  display: inline;
  padding: 0 3px;
  margin: 0 1px;
  border: none;
  border-radius: 3px;
  background: rgba(212, 162, 76, 0.16);
  color: var(--gold);
  font-family: inherit;
  font-size: inherit;
  text-decoration: underline;
  text-underline-offset: 2px;
  cursor: pointer;
}
.stack-link:hover {
  background: rgba(235, 111, 108, 0.25);
  color: var(--acc);
}
.os-drop-overlay {
  position: fixed;
  inset: 0;
  z-index: 4000;
  background: rgba(16, 13, 13, 0.84);
  backdrop-filter: blur(6px);
  display: flex;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}
.os-drop-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 28px 40px;
  border-radius: 14px;
  border: 2px dashed var(--acc);
  background: var(--surface);
  color: var(--text);
  box-shadow: var(--shadow);
}
.os-drop-card span {
  font-size: 12px;
  color: var(--muted);
}
.tree-skeleton { padding: 6px 0; }
.side-hint {
  margin: 4px 2px 0;
  font-size: 11px;
  line-height: 1.5;
  color: var(--muted);
  text-align: center;
}
.tree-skel-row {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 24px;
  padding-right: 12px;
}
</style>
