<script setup lang="ts">
import {recordTraces,replayRows} from '@/core/studio/liveTrace'
import {activityRequest,startActivity,scanCoverage,shopRequested,interaction,addActivity} from '@/composables/useResourceProject'
import type {Framework,Recipe} from '@/core/studio/interaction'
import { runHeadline } from '@/core/studio/simulation';
import { useScriptLayout } from '@/composables/useScriptLayout';
import { useResourceSimulator } from '@/composables/useResourceSimulator';
import { patchMapFile } from '@/core/studio/mapChanges';
import type { FileEdit } from '@/composables/useBackend';
import { saveDesign } from '@/core/workspace/studioSave';
import { MAX_BREAKPOINTS } from '@/core/editor/breakpoints';
import { useRecovery } from '@/core/editor/recovery';
import { usePlugins } from '@/core/workspace/plugins';
import { useLiveDebugger } from '@/core/workspace/live';
import { forgetDocument } from '@/core/editor/documents';
import { useWorkspaceWatch } from '@/core/workspace/watch';
import { refreshCheckpoints } from '@/composables/useCheckpointHistory';
import { useReview } from '@/core/workspace/useReview';
import { useWorkspaceIndex } from '@/core/workspace/useIndex';
import { defineAsyncComponent, computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  FolderOpen,
  Search,
  Files,
  GitBranch,
  AlertTriangle,
  AlertCircle,
  Info,
  X,
  Check,
  Save,
  Sparkles,
  PanelRight,
  PanelLeft,
  PanelLeftClose,
  PanelBottom,
  Maximize2,
  Columns2,
  Eye,
  Code2,
  ChevronRight,
  ChevronDown,
  ListTree,
  Plus,
  Play,
  Square,
  MonitorPlay,
  FilePlus,
  FolderPlus,
  PackagePlus,
  RefreshCw,
  Image as ImageIcon,
  FileCode2,
  Terminal,
  WrapText,
  Download,
  Send,
  Map as MapIcon,
  Workflow,
  Replace,
  ReplaceAll,
  Network,
  Package,
  Blocks,
  Radio,
  Settings as SettingsIcon,
  Diff as DiffIcon,
  Lightbulb,
  FileCog,
  AlignLeft,
  BookOpenText,
  Server,
  Pin,
  PinOff,
  FolderX,
  Link2,
  Unlink,
  ArrowUpRight,
} from 'lucide-vue-next';
import Scout, { type ScoutMood } from '@/components/scout/Scout.vue';
import WindowControls from '@/components/layout/WindowControls.vue';
import CodeMirrorEditor from '@/components/editor/CodeMirrorEditor.vue';
import { referenceStats as stats } from '@/composables/useReferenceCatalog';
import RedLookupPalette from '@/components/redlookup/RedLookupPalette.vue';
import RedLookupInspector from '@/components/redlookup/RedLookupInspector.vue';
import FileTreeNode from '@/components/layout/FileTreeNode.vue';
const ImagePreviewTab = defineAsyncComponent(() => import('@/components/viewer/ImagePreviewTab.vue'));
const NuiPreviewSandbox = defineAsyncComponent(() => import('@/components/nui/NuiPreviewSandbox.vue'));
import { nuiStudioState,nuiDesignWidgets } from '@/components/nui/nuiDesignerModel';
const NewResourceWizard = defineAsyncComponent(() => import('@/components/wizard/NewResourceWizard.vue'));
import ContextMenu, { type ContextMenuItem } from '@/components/layout/ContextMenu.vue';
import CommandPalette, { type IdeCommand, type QuickFileItem } from '@/components/layout/CommandPalette.vue';
import UpdatePrompt from '@/components/layout/UpdatePrompt.vue';
import ConfirmDialog from '@/components/layout/ConfirmDialog.vue';
import { askUser, confirmState } from '@/composables/useConfirm';
import { attachToScout } from '@/composables/useScoutAttach';
import { setBeforeAppUpdateInstall } from '@/composables/useAppUpdate';
import { checkForAppUpdate, startAppUpdateChecks } from '@/composables/useAppUpdate';
import {usePlayTests} from '@/composables/usePlayTests'
import ScriptHome from '@/components/workspace/ScriptHome.vue'
const ScoutAgentPanel = defineAsyncComponent(() => import('@/components/agent/ScoutAgentPanel.vue'));
const SettingsTab = defineAsyncComponent(() => import('@/components/settings/SettingsTab.vue'));
import type { SettingsSection } from '@/components/settings/SettingsTab.vue';
const DiffViewer = defineAsyncComponent(() => import('@/components/editor/DiffViewer.vue'));
const InlineAiEditBar = defineAsyncComponent(() => import('@/components/editor/InlineAiEditBar.vue'));
const VisualManifestEditor = defineAsyncComponent(() => import('@/components/editor/VisualManifestEditor.vue'));
const ResourceGraphTab = defineAsyncComponent(() => import('@/components/workspace/ResourceGraphTab.vue'));
const ResourceAssemblerTab = defineAsyncComponent(() => import('@/components/studio/ResourceAssemblerTab.vue'));
const ResourceStudioShell = defineAsyncComponent(() => import('@/components/studio/ResourceStudioShell.vue'));
import type { StudioViewMode } from '@/components/studio/ResourceStudioShell.vue';
import {
  buildScoutPartPrompt,
  resourceName,
  resourcePath,
  resourceIsExisting,
  bindExistingResource,
  resetStudioParts,
  markStudioClean, detachStudioDraft,
  hasUnsavedChanges as studioHasUnsavedChanges,
  isGeneratedFile, importStudioDesign,
  STUDIO_DESIGN_PATH,
  type ResourcePartId,
} from '@/composables/useResourceProject';
import { type MapFeature } from '@/components/map/mapStudioModel';
import { flowEdges, flowNodes, flowStudioState, sqlTables } from '@/components/flow/flowModel';
import { buildFlowFromResource, parseSqlTables, type SourcedFlowNode } from '@/components/flow/luaFlowImport';
const GitReleaseTab = defineAsyncComponent(() => import('@/components/release/GitReleaseTab.vue'));
import type { GitView } from '@/components/release/GitReleaseTab.vue';
const Rdr3WorldMapTab = defineAsyncComponent(() => import('@/components/map/Rdr3WorldMapTab.vue'));
import {
  countSpatialFeaturesInLua,
  blipSpriteName,
  findUseSites,
  mapFeatures,
  mapStudioState,
  parseSpatialFeaturesFromLua,
  snapshotMapHistory,
  type UseSite,
} from '@/components/map/mapStudioModel';
const RedmFlowBuilderTab = defineAsyncComponent(() => import('@/components/flow/RedmFlowBuilderTab.vue'));
const SimProfilerPanel = defineAsyncComponent(() => import('@/components/simulator/SimProfilerPanel.vue'));
import { getShortcutKeys, matchesShortcut } from '@/composables/useKeybindings';
const FrameworkSnippets=defineAsyncComponent(()=>import('@/components/workspace/FrameworkSnippets.vue'));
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
  type SymbolResolution,
} from '@/composables/useBackend';
import { initPreferencesSync, prefs } from '@/composables/usePreferences';
import { ctxShort, ctxTitle } from '@/composables/useContextBadge';
import {
  clearUnpinnedRecent,
  friendlyWorkspaceName,
  getLastWorkspacePath,
  getLinkedServer,
  linkServerForResource,
  parentPathHint,
  recentWorkspaces,
  recordRecentWorkspace,
  removeRecentWorkspace,
  setLastWorkspacePath,
  togglePinWorkspace,
  unlinkServerForResource,
  type WorkspaceKind,
} from '@/composables/useWorkspaces';

type TabKind = 'code' | 'image' | 'nui-preview' | 'map' | 'flow' | 'graph' | 'assembler' | 'git' | 'studio' | 'launcher' | 'settings';

interface OpenTab {
  id: string;
  kind: TabKind;
  path: string;
  name: string;
  content: string;
  savedContent: string;
  context: string;
  /** Line ending the file uses on disk. The editor works in "\n"; this is put back on save. */
  eol?: '\n' | '\r\n';
  dataUrl?: string;
  nuiResource?: string;
  settingsSection?: SettingsSection;
}

const PLAYGROUND_LUA = `-- Practice file. Nothing here is installed on your server.
-- Press F5 to load this example in the simulator.
RegisterCommand('whereami', function()
    local point = GetEntityCoords(PlayerPedId())
    print(point.x, point.y, point.z)
end, false)

print('Ready. Type /whereami in a private test session to see your position.')
`;

initPreferencesSync();

// Core data state
watch(stats, (next) => {
  if (next?.total) void inspectActiveTab();
});
const detectedServers = ref<DetectedServerPath[]>([]);
const workspaceRoot = ref<string | null>(null);
const {fileTree,analysis,indexedQuickFiles,scanning,refreshWorkspace,clearIndex}=useWorkspaceIndex(workspaceRoot);

// Multi-kind Tabs
function startTab():OpenTab {
  return {id:'launcher:home',kind:'launcher',path:'launcher:home',name:'Start',content:'',savedContent:'',context:'shared'}
}
const tabs = ref<OpenTab[]>([startTab()])
const activeTabId=ref(tabs.value[0].id)
function openPracticeExample(){
  const path='playground/client/welcome.lua'
  if(!tabs.value.some(t=>t.id===path))tabs.value.push({id:path,path,kind:'code',name:'welcome.lua',content:PLAYGROUND_LUA,savedContent:PLAYGROUND_LUA,context:'client'})
  activeTabId.value=path
}
const builtinDiagnostics = ref<Diagnostic[]>([]);
const pluginDiagnostics = shallowRef<Diagnostic[]>([]);
const activeDiagnostics = computed(()=>[...builtinDiagnostics.value,...pluginDiagnostics.value]);
const activeSymbols = ref<SymbolResolution[]>([]);
const cursorPos = ref<{ line: number; col: number; selectedLines: number; selectedChars: number; selectedText: string; selectionFrom?: number; selectionTo?: number }>({ line: 1, col: 1, selectedLines: 0, selectedChars: 0, selectedText: '' });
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
const ChangeReview = defineAsyncComponent(()=>import('@/components/workspace/ChangeReview.vue'));
const ToolsPanel = defineAsyncComponent(()=>import('@/components/workspace/ToolsPanel.vue'));
const activity=ref<string[]>([]);
const toolAction=shallowRef<{name:string}|null>(null);
const breakpoints=ref<Record<string,number[]>>({});
const emptyBreakpoints:number[]=[];
const mirrorLayout=ref(false);
const bottomTab = ref<'diagnostics' | 'simulator' | 'hmr' | 'tools'>('diagnostics');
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
const homePanel=ref(false)
const codePanel=ref(true)
const panelScope=computed(()=>tabs.value.find(t=>t.id===activeTabId.value)?.kind==='launcher'?homePanel:codePanel)
const bottomPanelOpen=computed({get:()=>panelScope.value.value,set:value=>{panelScope.value.value=value}})
const rightDockOpen = ref(true);
// Scout is the hero of the right dock; RedLookup takes over only when you actually inspect something.
const rightTab = ref<'inspector' | 'agent'>('agent');

// The rail carries text labels so nobody has to decode icons; Compact density drops them.
const railWidth = computed(() => (prefs.density === 'compact' ? 44 : 56));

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
        bottom: codePanel.value,
      };
    }
    leftSidebarOpen.value = false;
    rightDockOpen.value = false;
    // The bottom panel is about the open code file, so it has nothing to say on these screens.
    bottomPanelOpen.value = false;
  } else if (savedPanelsBeforeStudio) {
    leftSidebarOpen.value = savedPanelsBeforeStudio.left;
    rightDockOpen.value = savedPanelsBeforeStudio.right;
    codePanel.value = savedPanelsBeforeStudio.bottom;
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
    showToast(`Could not show what changed. ${friendlyError(err)}`);
  }
}

async function revertActiveCheckpointDiff() {
  if (!checkpointDiff.value) return;
  const cp = checkpointDiff.value;
  try {
    const restoredPath = await backend.revertCheckpoint(cp.id);
    checkpointDiff.value = null;
    void refreshCheckpoints();
    await reloadTabsFromDisk([restoredPath], 'Undoing the edit');
    await refreshWorkspace();
    showToast(`Put ${restoredPath.split(/[\\/]/).pop()} back the way it was.`);
  } catch (err) {
    showToast(`Could not undo this edit. ${friendlyError(err)}`);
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

/**
 * Blip, ped, prop and vehicle calls in each Lua file of the resource open in Studio. A position
 * set in config.lua and spawned in client.lua is then shown for what it is, not as a plain spot.
 */
const studioUseSites = new Map<string, UseSite[]>();

function useSitesKey(path: string): string {
  return path.replace(/\\/g, '/').toLowerCase();
}

function parseStudioLua(src: string, path: string, name: string) {
  studioUseSites.set(useSitesKey(path), findUseSites(src));
  return parseSpatialFeaturesFromLua(src, path, name, { useSites: [...studioUseSites.values()].flat() });
}

const activeLuaSpatialCount = computed(() => {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code' || !tab.path.toLowerCase().endsWith('.lua')) return 0;
  return countSpatialFeaturesInLua(tab.content);
});

const lastActiveCodeTab = ref<OpenTab | null>(null);
/** The HTML file that was showing most recently. The Interface preview follows it. */
const lastActiveHtmlTab = shallowRef<OpenTab | null>(null);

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
      showToast(
        `Showing ${parsed.length} ${parsed.length === 1 ? 'coordinate or zone' : 'coordinates and zones'} from ${tab.name} on the map.`
      );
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

const studioDiskRevision = ref(0);
const studioPreview=shallowRef<{root:string; edits:FileEdit[]; resolve:(ok:boolean)=>void} | null>(null);
function previewStudioChanges(edits:FileEdit[]){
  const root=workspaceRoot.value;
  if(!root || studioPreview.value || pendingReview.value) return Promise.resolve(false);
  return new Promise<boolean>(resolve=>{studioPreview.value={root,edits,resolve}});
}
function finishStudioPreview(ok:boolean){
  const pending=studioPreview.value;
  studioPreview.value=null;
  pending?.resolve(ok && pending.root===workspaceRoot.value);
}

async function handlePatchCodeFromMap(payload:{filePath:string}) {
  if(resourcePath.value && isInsidePath(payload.filePath,resourcePath.value)){
    await saveStudioResource();
    return;
  }
  try{
    if(tabs.value.some(t=>samePath(t.path,payload.filePath) && isUnsaved(t)))throw new Error('Save the open file before updating its locations.');
    const expected=await backend.readFile(payload.filePath);
    const items=JSON.parse(JSON.stringify(mapFeatures.value.filter(f=>f.source?.filePath===payload.filePath))) as MapFeature[];
    const content=patchMapFile(items,expected,expected);
    if(content===expected)return;
    const edits=[{path:payload.filePath,expected,content}];
    if(!await previewStudioChanges(edits))return;
    await backend.commitFiles(edits,true,workspaceRoot.value!);
    await reloadTabsFromDisk([payload.filePath],'Map');
    mapFeatures.value=mapFeatures.value.map(f=>items.find(x=>x.id===f.id)??f);
    studioDiskRevision.value++;
  }catch(error){ showToast(friendlyError(error),'error'); }
}

/** Re-reads the bound resource's Lua/SQL so Logic and Database always match the files on disk. */
async function refreshStudioLogicFromDisk() {
  if (!resourcePath.value || !workspaceRoot.value) return;
  const resource=resourcePath.value;
  try {
    const rPrefix = resourcePath.value.replace(/\\/g, '/').toLowerCase() + '/';
    const files = (await backend.listWorkspaceFiles(resource, 4000)).filter((f) => !isGeneratedFile(f.path) &&
      f.path.replace(/\\/g, '/').toLowerCase().startsWith(rPrefix)
    );
    const lua: Array<{ path: string; name: string; content: string }> = [];
    const sqlSrc: string[] = [];
    for (const f of files.slice(0, 40)) {
      const lower = f.name.toLowerCase();
      if (lower === 'fxmanifest.lua') continue;
      if (lower.endsWith('.lua') || lower.endsWith('.sql')) {
        try {
          const content = await backend.readFile(f.path);
          if (lower.endsWith('.lua')) lua.push({ path: f.path, name: f.name, content });
          sqlSrc.push(content);
        } catch {
          // skip unreadable
        }
      }
    }
    if (resourcePath.value!==resource || studioHasUnsavedChanges.value) return;
    const logic = buildFlowFromResource(lua);
    const handAdded = flowNodes.value.filter((n) => !(n as SourcedFlowNode).source);
    const keepIds = new Set(handAdded.map((n) => n.id));
    flowNodes.value = [...logic.nodes, ...handAdded];
    flowEdges.value = [...logic.edges, ...flowEdges.value.filter((e) => keepIds.has(e.from) || keepIds.has(e.to))];
    const tables = sqlSrc.flatMap((s) => parseSqlTables(s));
    sqlTables.value = [...tables, ...sqlTables.value.filter((t) => !t.fromSource && !tables.some((x) => x.name === t.name))];
    markStudioClean();
  } catch {
    // keep what is on screen
  }
}

const studioPreferredLine = ref<number | null>(null);

async function inspectLogicStep(payload:{filePath?:string;line?:number;id:string;side:'client'|'server';stop:boolean}){
  const rel=resourceIsExisting.value?'scout/'+payload.side+'.lua':payload.side+'/main.lua'
  const path=payload.filePath||studioResourceFiles.value.find(f=>f.relPath.replace(/\\/g,'/').toLowerCase()===rel)?.path
  if(!path||!resourcePath.value||!isInsidePath(path,resourcePath.value)){
    showToast('Save the resource and open its generated file to locate this step.')
    return
  }
  const current=tabs.value.find(t=>t.path===path)
  try{
    const code=current?.content??await backend.readFile(path)
    const line=payload.line||code.split('\n').findIndex(s=>s.trim()==='-- Scout step '+payload.id)+2
    if(!payload.line&&line<2){showToast('This step is missing from the file. Review and save the current design first.');return}
    if(!payload.stop){openFlowSource({filePath:path,line});return}
    await openFileByPath(path,line)
    if(activeTab.value?.path===path&&activeTab.value.content===code)toggleBreakpoint(line)
    else showToast('Reopen the current version before setting this breakpoint.')
  }catch(e){showToast(friendlyError(e),'error')}
}
function openTraceSource(payload:{filePath:string;line:number}){
  const normalize=(s:string)=>s.replace(/\\/g,'/').toLowerCase()
  const existing=studioResourceFiles.value.find(f=>normalize(f.path)===normalize(payload.filePath))
  if(existing)openFlowSource({filePath:existing.path,line:payload.line})
  else if(workspaceRoot.value&&isInsidePath(payload.filePath,workspaceRoot.value)&&
    !/(?:^|[\\/])\.\.(?:[\\/]|$)/.test(payload.filePath)&&/\.(?:lua|sql)$/i.test(payload.filePath)&&
    (!resourcePath.value||!isInsidePath(payload.filePath,resourcePath.value)))void openFileByPath(payload.filePath,payload.line)
  else showToast('Save the activity and reopen this resource to inspect the generated source.')
}
function openFlowSource(payload: { filePath: string; line: number }) {
  studioPreferredFile.value = payload.filePath;
  studioPreferredLine.value = payload.line;
  studioView.value = 'split';
}

// A source opened from Studio joins the normal document list on its first edit.
// Both views then share one draft, save path, recovery entry and close guard.
function studioDocument(path:string) {
  return tabs.value.find(t=>t.kind==='code' && samePath(path,t.path));
}
function editStudioDocument(path:string,content:string,disk:string) {
  const existing=studioDocument(path);
  if (existing) { existing.content=content; return; }
  const {text:savedContent,eol}=splitEol(disk);
  tabs.value.push({id:path,path,name:path.split(/[\\/]/).pop()!,kind:'code',context:'shared',content,savedContent,eol});
}

const activeBreadcrumbs = computed(() => {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return [];
  const norm = tab.path.replace(/\\/g, '/');
  const wsNorm = workspaceRoot.value ? workspaceRoot.value.replace(/\\/g, '/').replace(/\/$/, '') + '/' : '';
  const rel = wsNorm && norm.startsWith(wsNorm) ? norm.slice(wsNorm.length) : norm;
  const segs = rel.split('/').filter(Boolean);
  // Scratch files live under an internal folder name: show what they are instead.
  if (isScratch(tab) && segs[0] === 'playground') segs[0] = 'Scratch files';
  return segs.slice(-4);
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

/** Words for the small badge next to each entry in the outline. */
const SYMBOL_KIND_LABELS: Record<FileSymbol['kind'], string> = {
  fn: 'Function',
  net: 'Net event',
  evt: 'Event',
  nui: 'Interface',
  cmd: 'Command',
  exp: 'Export',
  thr: 'Thread',
};

const outlineOpen = ref(false);
const outlineFilter = ref('');
const outlineInputRef = ref<HTMLInputElement | null>(null);
const outlineTriggerRef = ref<HTMLButtonElement | null>(null);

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
      out.push({ kind: 'thr', label: `CreateThread (line ${lineNo})`, line: lineNo });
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
    (s) =>
      s.label.toLowerCase().includes(q) ||
      s.kind.toLowerCase().includes(q) ||
      SYMBOL_KIND_LABELS[s.kind].toLowerCase().includes(q)
  );
});

function toggleOutlineMenu() {
  if (outlineOpen.value) {
    closeOutlineMenu();
    return;
  }
  outlineOpen.value = true;
  outlineFilter.value = '';
  nextTick(() => outlineInputRef.value?.focus());
}

/** Close the outline and hand the keyboard back to the button that opened it. */
function closeOutlineMenu(returnFocus = true) {
  if (!outlineOpen.value) return;
  outlineOpen.value = false;
  if (returnFocus) outlineTriggerRef.value?.focus();
}

/** Escape closes the outline; Up and Down walk the list from the filter box. */
function onOutlineKeydown(ev: KeyboardEvent) {
  if (ev.key === 'Escape') {
    ev.preventDefault();
    ev.stopPropagation();
    closeOutlineMenu();
    return;
  }
  if (ev.key !== 'ArrowDown' && ev.key !== 'ArrowUp') return;
  const rows = Array.from((ev.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('.outline-row'));
  if (!rows.length) return;
  ev.preventDefault();
  const at = rows.indexOf(document.activeElement as HTMLElement);
  if (ev.key === 'ArrowDown') rows[Math.min(rows.length - 1, at + 1)].focus();
  else if (at <= 0) outlineInputRef.value?.focus();
  else rows[at - 1].focus();
}

function jumpToOutlineSymbol(sym: FileSymbol) {
  outlineOpen.value = false;
  codeViewMode.value = 'editor';
  checkpointDiff.value = null;
  nextTick(() => editorRef.value?.jumpToLine(sym.line));
}

function openNuiSplitSideBySide() {
  // "Preview" next to an HTML file means that file, not the designer's layout.
  nuiStudioState.designDirty = false;
  nuiStudioState.studioMode = 'preview';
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
    name: 'Interface Preview',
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
  // Everything below belongs to the file that was showing, not the one being switched to.
  builtinDiagnostics.value = [];
  activeSymbols.value = [];
  ghostText.value = null;
  inlineEditOpen.value = false;
  inlineEditDiff.value = null;
  cursorPos.value = { line: 1, col: 1, selectedLines: 0, selectedChars: 0, selectedText: '' };
  if (activeTab.value?.kind === 'code') {
    lastActiveCodeTab.value = activeTab.value;
  }
  if (activeTab.value && isHtmlCodeTab(activeTab.value)) {
    lastActiveHtmlTab.value = activeTab.value;
  }
  applyStudioFocus(activeTab.value?.kind);
});

// Modals & Inline Create Prompt
const paletteOpen = ref(false);
const wizardOpen = ref(false);
const inlineCreate = ref<{ dirPath: string; kind: 'file' | 'folder'; name: string } | null>(null);
const inlineCreateInput = ref<HTMLInputElement | null>(null);

// Phase 2 HMR & Simulator state
const autoHmrOnSave = ref(true);
const hmrStatus = ref<HmrStatus | null>(null);
const hmrLogs = ref<HmrLogLine[]>([]);
const fxCmdInput = ref('');
const { simResult, simulating, simMode, runSimulator:runLuaSimulator, askAboutRun, invalidate:invalidateSimulation } = useResourceSimulator({
  tabs, active:()=>activeTab.value, resource:()=>activeFileResource.value, selection:()=>cursorPos.value.selectedText,
  show:()=>{bottomTab.value='simulator';bottomPanelOpen.value=true},
  toast:message=>showToast(message),
  ask:question=>{pendingAgentPrompt.value=question;rightTab.value='agent';rightDockOpen.value=true}
});

// Toast & Mascot
const toastMsg = ref<string | null>(null);
const copiedPulse = ref(false);
const editorRef = ref<InstanceType<typeof CodeMirrorEditor> | null>(null);

const activeTab = computed(() => tabs.value.find((t) => t.id === activeTabId.value) ?? null);
/** The simulator runs Lua files only. */
const canSimulateActive = computed(() => {
  const tab = activeTab.value;
  return Boolean(tab && tab.kind === 'code' && tab.path.toLowerCase().endsWith('.lua'));
});
/** The kind of file being edited, for the status bar. Empty when there is nothing useful to say. */
const activeFileTypeLabel = computed(() => {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return '';
  const ext = (tab.name.split('.').pop() ?? '').toLowerCase();
  const known: Record<string, string> = {
    lua: 'Lua',
    html: 'HTML',
    htm: 'HTML',
    css: 'CSS',
    scss: 'SCSS',
    js: 'JavaScript',
    ts: 'TypeScript',
    vue: 'Vue',
    json: 'JSON',
    sql: 'SQL',
    md: 'Markdown',
    cfg: 'Config',
    yml: 'YAML',
    yaml: 'YAML',
    xml: 'XML',
    meta: 'XML',
    txt: 'Text',
  };
  return known[ext] ?? '';
});
/** True once the Live Reload helper resource is in the open folder, or is already connected. */
const hmrInstalled = computed(
  () =>
    Boolean(hmrStatus.value?.companion_connected) ||
    (analysis.value?.resources ?? []).some((r) => r.name === 'scout-hmr')
);
/** " (Ctrl+B)" for a tooltip, using the keys the user has chosen for that command. */
function keyHint(id: Parameters<typeof getShortcutKeys>[0]): string {
  const keys = getShortcutKeys(id);
  return keys ? ` (${keys})` : '';
}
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

const EVENT_GROUP_LIMIT = 100;

/** Plain words for what a line of code does with an event. */
const EVENT_KIND_LABELS: Record<string, string> = {
  register: 'Listens',
  rpc_register: 'Answers a callback',
  trigger_server: 'Sends to server',
  trigger_client: 'Sends to client',
  trigger_local: 'Sends locally',
  rpc_call: 'Calls a callback',
  export: 'Export',
};
function eventKindLabel(kind: string): string {
  return EVENT_KIND_LABELS[kind] ?? kind.replace(/_/g, ' ');
}
function eventGroupBadge(grp: EventGroup): { label: string; title: string } {
  if (grp.exports.length) {
    return { label: 'Export', title: 'A function this resource shares with other resources.' };
  }
  if (grp.paired) {
    return { label: 'Has listener', title: 'This event is sent, and something listens for it.' };
  }
  if (grp.listeners.length) {
    return {
      label: 'Listener only',
      title: 'Something listens for this event, but nothing in your folder sends it. Events sent by the game or a framework look like this.',
    };
  }
  return { label: 'No listener', title: 'This event is sent, but nothing in your folder listens for it.' };
}

const allEventGroups = computed<EventGroup[]>(() => {
  const all = analysis.value?.events ?? [];
  const q = eventFilter.value.trim().toLowerCase();
  const map = new Map<string, EventGroup>();

  for (const ev of all) {
    if (
      q &&
      !ev.name.toLowerCase().includes(q) &&
      !ev.resource.toLowerCase().includes(q) &&
      !ev.kind.toLowerCase().includes(q) &&
      !eventKindLabel(ev.kind).toLowerCase().includes(q)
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
  return out;
});
/** What the Events panel lists. A big server has thousands, so only the first ones are drawn. */
const groupedEvents = computed<EventGroup[]>(() => allEventGroups.value.slice(0, EVENT_GROUP_LIMIT));

function isHtmlCodeTab(t: OpenTab): boolean {
  return t.kind === 'code' && /\.html?$/i.test(t.path);
}

/**
 * The page shown in the Interface preview. The HTML file being edited wins, then the HTML file
 * edited most recently, then the scratch page the designer writes to, then any open HTML file.
 */
const boundResourceHtml = ref('');
/** Where `boundResourceHtml` was read from, so the preview can load the files next to it. */
const boundResourceHtmlPath = ref<string | null>(null);

const liveNuiPage = computed<{ html: string; path: string | null }>(() => {
  const fromTab = (t: OpenTab) => ({ html: t.content, path: t.path });
  const active = activeTab.value;
  if (active && isHtmlCodeTab(active)) return fromTab(active);
  const recent = lastActiveHtmlTab.value;
  if (recent && isHtmlCodeTab(recent) && tabs.value.includes(recent)) return fromTab(recent);
  if (boundResourceHtml.value) return { html: boundResourceHtml.value, path: boundResourceHtmlPath.value };
  const scratch = tabs.value.find((t) => t.kind === 'code' && t.path === 'playground/web/index.html');
  if (scratch) return fromTab(scratch);
  const any = tabs.value.find(isHtmlCodeTab);
  return any ? fromTab(any) : { html: '', path: null };
});
const liveNuiHtml = computed(() => liveNuiPage.value.html);
const liveNuiHtmlPath = computed(() => liveNuiPage.value.path);

let toastTimer: number | null = null;
const toastIsError = ref(false);
function dismissToast() {
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = null;
  toastMsg.value = null;
  copiedPulse.value = false;
}
/**
 * A short message in the corner. Something that went wrong stays until it is dismissed
 * (and is announced as an alert); everything else stays long enough to be read.
 */
function showToast(msg: string, kind?: 'info' | 'error') {
  // Never surface raw exception prefixes / IPC internals to users
  let clean = String(msg)
    .replace(/^(DesktopOnlyError|TypeError|Error):\s*/i, '')
    .replace(/:\s*(DesktopOnlyError|TypeError|Error):\s*/i, ': ');
  if (/reading 'invoke'|__TAURI_INTERNALS__/i.test(clean)) clean = 'This action needs the Scout IDE desktop app.';
  const isError = kind ? kind === 'error' : /^(could not|couldn't|cannot|can't)\b|\bfailed\b/i.test(clean);
  activity.value = [new Date().toLocaleTimeString()+' · '+clean,...activity.value].slice(0,100);
  toastMsg.value = clean;
  toastIsError.value = isError;
  copiedPulse.value = !isError;
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = null;
  if (isError) return;
  toastTimer = window.setTimeout(dismissToast, Math.min(9000, Math.max(3200, clean.length * 70)));
}

// ---------- Diagnostics & Inspection ----------
let inspectTimer: number | null = null;
let inspectSeq = 0;
async function inspectActiveTab() {
  const seq = ++inspectSeq;
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code' || !tab.path.toLowerCase().endsWith('.lua')) {
    builtinDiagnostics.value = [];
    activeSymbols.value = [];
    return;
  }
  try {
    const res = await backend.inspectLuaFile(tab.path, tab.content);
    // A slow answer for a file the user has since left must not show up on the new one.
    if (seq !== inspectSeq || activeTab.value?.id !== tab.id) return;
    builtinDiagnostics.value = res.diagnostics;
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
    showToast('Added the rdr3_warning line that RedM requires to fxmanifest.lua.');
  } else if (d.code === 'REDM002') {
    tab.content = `lua54 'yes'\n` + tab.content;
    showToast("Added lua54 'yes' to fxmanifest.lua.");
  } else if (d.code === 'PERF001') {
    tab.content = tab.content.replace(/GetHashKey\s*\(\s*['"]([^'"]+)['"]\s*\)/, '`$1`');
    showToast('Replaced GetHashKey with a backtick name, which is faster.');
  } else if (d.code === 'LEGACY001') {
    tab.content = tab.content.replace(
      /TriggerEvent\s*\(\s*['"]getCore['"][\s\S]*?end\)/,
      'local VORPcore = exports.vorp_core:GetCore()'
    );
    showToast('Switched to the current way of getting VORP Core.');
  } else if (d.code === 'LIFECYCLE001') {
    tab.content += `\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    -- Clean up prompts, blips and entities here\nend)\n`;
    showToast('Added a cleanup handler for when the resource stops.');
  }
}

// ---------- Workspace & File CRUD ----------
const workspaceKind = computed<WorkspaceKind | null>(() => {
  if (!workspaceRoot.value) return null;
  return analysis.value?.workspace_kind ?? 'folder';
});

const workspaceLabel = computed(() =>
  workspaceRoot.value ? friendlyWorkspaceName(workspaceRoot.value) : 'Open Folder'
);

const effectiveServerRoot = computed<string | null>(() => {
  if (!workspaceRoot.value) return null;
  if (workspaceKind.value === 'server') return workspaceRoot.value;
  if (workspaceKind.value === 'resource') {
    return analysis.value?.parent_server_root || getLinkedServer(workspaceRoot.value) || null;
  }
  return workspaceRoot.value;
});

const detectedServerList = computed(() => detectedServers.value.filter((d) => d.kind === 'server'));
const detectedScriptList = computed(() => detectedServers.value.filter((d) => d.kind === 'resource'));

const allAvailableServers = computed(() => {
  const seen = new Set<string>();
  const out: Array<{ label: string; path: string }> = [];
  const push = (label: string, path: string) => {
    const k = path.trim().replace(/[\\/]+$/, '').toLowerCase();
    if (!seen.has(k)) {
      seen.add(k);
      out.push({ label, path });
    }
  };
  for (const s of detectedServerList.value) push(s.label, s.path);
  for (const w of recentWorkspaces.value) {
    if (w.kind === 'server') push(w.name, w.path);
  }
  return out;
});

const hasUnpinnedRecent = computed(() => recentWorkspaces.value.some((w) => !w.pinned));

async function openWorkspace(rootPath: string, opts?: { silent?: boolean; keepNewDraft?:boolean }) {
  const prevRoot = workspaceRoot.value;
  const keepDraft=!!opts?.keepNewDraft||Boolean(resourcePath.value && isInsidePath(resourcePath.value,rootPath));
  if (prevRoot && !keepDraft && !samePath(rootPath,prevRoot) && !(await confirmDiscardStudio())) return;
  workspaceRoot.value = rootPath;
  try {
    await refreshWorkspace();
    if (workspaceRoot.value!==rootPath) return;
  } catch (err) {
    if (workspaceRoot.value!==rootPath) return;
    if (opts?.silent) {
      workspaceRoot.value = prevRoot;
      setLastWorkspacePath(null);
      return;
    }
    workspaceRoot.value = prevRoot;
    showToast(`Could not open that folder. ${friendlyError(err)}`);
    return;
  }

  const kind: WorkspaceKind = analysis.value?.workspace_kind ?? 'folder';
  const label = friendlyWorkspaceName(rootPath);
  recordRecentWorkspace(rootPath, kind, label);
  setLastWorkspacePath(rootPath);

  if (prevRoot && !keepDraft && !samePath(rootPath,prevRoot)) {
    resetStudioParts();
    resourcePath.value=null;
    resourceIsExisting.value=false;
    markStudioClean();
  }
  // Keep Resource Studio synced with the opened server or single script (never stuck on demo data)
  if (!studioHasUnsavedChanges.value && analysis.value?.resources.length) {
    const normRoot = rootPath.replace(/\\/g, '/').toLowerCase();
    const curRes = resourcePath.value?.replace(/\\/g, '/').toLowerCase() ?? '';
    if (!curRes || !curRes.startsWith(normRoot)) {
      const defRes = pickDefaultResource(analysis.value.resources);
      if (defRes) await bindStudioResource(defRes, true);
    }
  }

  if (!opts?.silent && analysis.value) {
    const count = analysis.value.resources.length;
    const frameworks = analysis.value.frameworks.map((f) => f.label).join(', ');
    if (kind === 'server') {
      showToast(
        `Opened server "${label}" (${count} ${count === 1 ? 'resource' : 'resources'}${frameworks ? `, ${frameworks}` : ''}).`
      );
    } else if (kind === 'resource') {
      const parentSrv = analysis.value.parent_server_root;
      showToast(
        `Opened script "${label}"${parentSrv ? ` (inside ${friendlyWorkspaceName(parentSrv)})` : ''}.`
      );
    } else {
      showToast(`Opened folder "${label}".`);
    }
  }
}

async function closeWorkspace() {
  const root = workspaceRoot.value;
  if (!root || studioSaving.value) return;
  const closing = tabs.value.filter(t => isInsidePath(t.path, root));
  if (!(await settleUnsavedWork(closing)) || !(await confirmDiscardStudio()) || root !== workspaceRoot.value) return;
  resetStudioParts();
  resourcePath.value = null;
  resourceIsExisting.value = false;
  markStudioClean();
  splitTabId.value = null;
  lastReplace.value = null;
  workspaceSearchHits.value = [];
  void nextTick(() => closing.forEach(t => forgetDocument(t.path)));
  const closedRoot = workspaceRoot.value.replace(/\\/g, '/').toLowerCase();
  workspaceRoot.value = null;
  clearIndex();
  setLastWorkspacePath(null);
  tabs.value = tabs.value.filter((t) => {
    if (t.path.startsWith('playground/') || t.kind === 'launcher' || t.kind === 'settings') return true;
    const norm = t.path.replace(/\\/g, '/').toLowerCase();
    return !isInsidePath(norm, closedRoot);
  });
  if (!tabs.value.length) tabs.value.push(startTab());
  if (!tabs.value.some((t) => t.id === activeTabId.value)) {
    activeTabId.value = tabs.value[0].id;
  }
  showToast('Closed the folder.');
}

async function pickLinkedServerForScript() {
  if (!workspaceRoot.value) return;
  if (!isTauriRuntime()) {
    showToast('Linking a server folder needs the Scout IDE desktop app.');
    return;
  }
  try {
    const picked = await backend.pickFolderDialog();
    if (picked) {
      linkServerForResource(workspaceRoot.value, picked);
      showToast(`Linked test server "${friendlyWorkspaceName(picked)}".`);
    }
  } catch (err) {
    showToast(`Could not link that server folder. ${friendlyError(err)}`);
  }
}

async function pickWorkspace() {
  if (!isTauriRuntime()) {
    showToast('Opening a folder needs the Scout IDE desktop app.');
    return;
  }
  try {
    const picked = await backend.pickFolderDialog();
    if (picked) await openWorkspace(picked);
  } catch (err) {
    showToast(`Could not open that folder. ${friendlyError(err)}`);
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

    const { text: content, eol } = splitEol(await backend.readFile(filePath));
    tabs.value.push({
      id: filePath,
      kind: 'code',
      path: filePath,
      name,
      content,
      savedContent: content,
      context: 'shared',
      eol,
    });
    activeTabId.value = filePath;
    if (jumpLine) {
      window.setTimeout(() => editorRef.value?.jumpToLine(jumpLine), 60);
    }
  } catch (err) {
    showToast(`Could not open ${name}. ${friendlyError(err)}`);
  }
}

/**
 * The editor works with "\n" line endings. Files that use Windows "\r\n" endings are
 * converted on the way in and converted back on the way out, so saving one small change
 * does not rewrite every line of the file.
 */
function splitEol(raw: string): { text: string; eol: '\n' | '\r\n' } {
  const crlf = (raw.match(/\r\n/g) ?? []).length;
  if (!crlf) return { text: raw, eol: '\n' };
  const lf = (raw.match(/\n/g) ?? []).length - crlf;
  return { text: raw.replace(/\r\n/g, '\n'), eol: crlf >= lf ? '\r\n' : '\n' };
}
function withEol(tab: OpenTab, text: string): string {
  return tab.eol === '\r\n' ? text.replace(/\r?\n/g, '\r\n') : text;
}
function samePath(a: string, b: string): boolean {
  return a.replace(/\\/g, '/').toLowerCase() === b.replace(/\\/g, '/').toLowerCase();
}
function isInsidePath(child: string, parent: string): boolean {
  const c = child.replace(/\\/g, '/').toLowerCase();
  const p = parent.replace(/\\/g, '/').toLowerCase().replace(/\/+$/, '');
  return c === p || c.startsWith(p + '/');
}

/**
 * Bring open tabs in line with the disk after something else changed files (Scout, an undo,
 * Replace All, a Git pull, another editor). Unsaved typing is never thrown away without asking.
 */
async function reloadTabsFromDisk(paths: string[], cause: string) {
  invalidateSimulation(paths);
  releaseChanges.value=[...paths];
  // In a browser there is no disk to read: an empty answer would look like "the file changed".
  if (!isTauriRuntime()) return;
  const conflicts: { tab: OpenTab; disk: string; eol: '\n' | '\r\n' }[] = [];
  for (const p of paths) {
    const tab = tabs.value.find((t) => t.kind === 'code' && !isScratch(t) && samePath(t.path, p));
    if (!tab) continue;
    let fresh: { text: string; eol: '\n' | '\r\n' };
    try {
      fresh = splitEol(await backend.readFile(tab.path));
    } catch {
      continue; // deleted or unreadable: leave the tab as it is
    }
    if (fresh.text === tab.savedContent) continue;
    if (tab.content === tab.savedContent || tab.content === fresh.text) {
      tab.content = fresh.text;
      tab.savedContent = fresh.text;
      tab.eol = fresh.eol;
    } else {
      conflicts.push({ tab, disk: fresh.text, eol: fresh.eol });
    }
  }
  if (!conflicts.length) return;

  const one = conflicts.length === 1;
  const names =
    conflicts.slice(0, 4).map((c) => c.tab.name).join(', ') +
    (conflicts.length > 4 ? ` and ${conflicts.length - 4} more` : '');
  const answer = await askUser({
    title: one ? `${conflicts[0].tab.name} changed on disk` : `${conflicts.length} open files changed on disk`,
    message: one
      ? `${cause} changed this file while you had unsaved changes in it. Keep what you typed, or load the new version?`
      : `${cause} changed ${names} while you had unsaved changes in them. Keep what you typed, or load the new versions?`,
    buttons: [
      { id: 'disk', label: one ? 'Load New Version' : 'Load New Versions', kind: 'danger' },
      { id: 'keep', label: 'Keep My Changes', kind: 'primary' },
    ],
  });
  for (const { tab, disk, eol } of conflicts) {
    if (answer === 'disk') tab.content = disk;
    // Either way the tab now knows what is on disk, so it stays marked unsaved when kept.
    tab.savedContent = disk;
    tab.eol = eol;
  }
}

/** When the user comes back to the window, pick up files changed outside (untouched tabs only). */
let focusRefreshTimer: number | null = null;
function onWindowFocus() {
  if (focusRefreshTimer) window.clearTimeout(focusRefreshTimer);
  focusRefreshTimer = window.setTimeout(async () => {
    if (!isTauriRuntime()) return;
    for (const tab of tabs.value) {
      if (tab.kind !== 'code' || isScratch(tab) || tab.content !== tab.savedContent) continue;
      try {
        const fresh = splitEol(await backend.readFile(tab.path));
        if (tab.content === tab.savedContent && fresh.text !== tab.savedContent) {
          tab.content = fresh.text;
          tab.savedContent = fresh.text;
          tab.eol = fresh.eol;
        }
      } catch {
        // deleted or unreadable: leave the tab as it is
      }
    }
  }, 250);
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
      showToast(`Created the folder ${trimmed}.`);
    } else {
      const starter = trimmed.endsWith('.lua') ? `-- ${trimmed}\n` : '';
      await backend.createFile(fullPath, starter);
      await openFileByPath(fullPath);
      showToast(`Created ${trimmed}.`);
    }
    await refreshWorkspace();
  } catch (err) {
    showToast(`Could not create ${trimmed}. ${friendlyError(err)}`);
  }
}

async function handleDeleteNode(node: FileNode) {
  const openInside = tabs.value.filter((t) => t.kind !== 'launcher' && t.kind !== 'settings' && isInsidePath(t.path, node.path));
  const unsavedInside = openInside.filter(isUnsaved).length;
  const answer = await askUser({
    title: `Delete ${node.name}?`,
    message:
      (node.is_dir
        ? 'This folder and everything in it will be moved to the Recycle Bin.'
        : 'This file will be moved to the Recycle Bin.') +
      (unsavedInside
        ? ` ${unsavedInside === 1 ? 'An open file' : `${unsavedInside} open files`} inside it ${unsavedInside === 1 ? 'has' : 'have'} unsaved changes that will be lost.`
        : ''),
    buttons: [
      { id: 'cancel', label: 'Cancel', kind: 'primary' },
      { id: 'delete', label: 'Move to Recycle Bin', kind: 'danger' },
    ],
  });
  if (answer !== 'delete') return;

  let permanent = false;
  try {
    await backend.deletePath(node.path);
  } catch (err) {
    // No Recycle Bin on some drives (network shares, some removable disks).
    const again = await askUser({
      title: `${node.name} could not go to the Recycle Bin`,
      message: `${friendlyError(err)}. You can delete it permanently instead. That cannot be undone.`,
      buttons: [
        { id: 'cancel', label: 'Cancel', kind: 'primary' },
        { id: 'delete', label: 'Delete Permanently', kind: 'danger' },
      ],
    });
    if (again !== 'delete') return;
    try {
      await backend.deletePath(node.path, true);
      permanent = true;
    } catch (err2) {
      showToast(`Could not delete ${node.name}. ${friendlyError(err2)}`);
      return;
    }
  }
  for (const tab of openInside) closeTab(tab.id);
  await refreshWorkspace();
  showToast(permanent ? `Deleted ${node.name}.` : `Moved ${node.name} to the Recycle Bin.`);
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
    showToast(`Renamed to ${trimmed}.`);
  } catch (err) {
    showToast(`Could not rename it to ${trimmed}. ${friendlyError(err)}`);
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
      { label: 'New Resource…', action: () => (wizardOpen.value = true) },
      { label: 'Open This Folder on Its Own', action: () => openWorkspace(node.path) },
      { separator: true }
    );
  } else {
    items.push({ label: 'Open in Tab', action: () => openFileByPath(node.path) });
    if (node.name.toLowerCase().endsWith('.lua')) {
      items.push({
        label: 'Run in Simulator',
        shortcut: getShortcutKeys('simulate'),
        action: async () => {
          await openFileByPath(node.path);
          runSimulator();
        },
      });
    }
    if (node.name.toLowerCase().endsWith('.html')) {
      items.push({
        label: 'Preview Interface',
        action: async () => {
          await openFileByPath(node.path);
          openNuiPreviewTab();
        },
      });
    }
    items.push({ separator: true });
  }
  items.push(
    {
      label: node.is_dir ? 'Attach Folder to Scout' : 'Attach to Scout',
      action: () => {
        rightTab.value = 'agent';
        rightDockOpen.value = true;
        attachToScout({ path: node.path, isDir: node.is_dir, name: node.name });
      },
    },
    { separator: true },
    { label: 'Rename', shortcut: 'F2', action: () => startInlineRename(node) },
    {
      label: 'Copy Path',
      action: () => {
        navigator.clipboard.writeText(node.path);
        showToast('Copied the path.');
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
    showToast(`Open a code file first, then press ${getShortcutKeys('inlineEdit')}.`);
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
  showToast(`Applied Scout's edit to ${activeTab.value.name}.`);
}

function openEditorContextMenu(payload: { x: number; y: number; selectedText: string }) {
  const hasSel = payload.selectedText.trim().length > 0;
  const items: ContextMenuItem[] = [
    { label: 'Go to Definition', shortcut: 'F12', action: () => {
      const tok = editorRef.value?.getTokenAtCursor();
      if (tok) handleGoToDefinition(tok);
    } },
    { label: 'Ask Scout to Edit…', shortcut: getShortcutKeys('inlineEdit'), action: () => openInlineAiEdit() },
    { separator: true },
    { label: 'Cut', shortcut: 'Ctrl+X', disabled: !hasSel, action: () => editorRef.value?.runCommand('cut') },
    { label: 'Copy', shortcut: 'Ctrl+C', disabled: !hasSel, action: () => editorRef.value?.runCommand('copy') },
    { label: 'Paste', shortcut: 'Ctrl+V', action: () => editorRef.value?.runCommand('paste') },
    { label: 'Select All', shortcut: 'Ctrl+A', action: () => editorRef.value?.runCommand('selectAll') },
    { separator: true },
    { label: 'Toggle Line Comment', shortcut: 'Ctrl+/', action: () => editorRef.value?.runCommand('comment') },
    { label: 'Tidy Code', shortcut: getShortcutKeys('format'), action: () => formatActiveTab() },
    { label: 'Suggest Next Lines', shortcut: 'Alt+\\', action: () => triggerInlineFim() },
    { label: 'Duplicate Line', shortcut: 'Shift+Alt+Down', action: () => editorRef.value?.runCommand('duplicate') },
    { label: 'Move Line Up', shortcut: 'Alt+Up', action: () => editorRef.value?.runCommand('moveUp') },
    { label: 'Move Line Down', shortcut: 'Alt+Down', action: () => editorRef.value?.runCommand('moveDown') },
    { label: 'Find & Replace', shortcut: 'Ctrl+F', action: () => editorRef.value?.runCommand('find') },
    { separator: true },
    {
      label: hasSel ? 'Ask Scout About Selection' : 'Ask Scout About This File',
      action: () => {
        rightDockOpen.value = true;
        rightTab.value = 'agent';
        pendingAgentPrompt.value = hasSel
          ? 'Explain this selected RedM code and review it for bugs, performance, security and native hashes.'
          : 'Review this file for RedM best practices, security, performance and cleanup when the resource stops.';
      },
    },
    {
      label: 'Search RedLookup',
      shortcut: getShortcutKeys('redlookup'),
      action: () => (paletteOpen.value = true),
    },
    {
      label: 'Show on Map',
      shortcut: getShortcutKeys('worldMap'),
      action: () => openActiveFileOnMap(),
    },
    {
      label: 'Run in Simulator',
      shortcut: getShortcutKeys('simulate'),
      disabled: !canSimulateActive.value,
      action: () => runSimulator(),
    },
  ];
  ctxMenu.value = { open: true, x: payload.x, y: payload.y, items };
}

function openTabContextMenu(ev: MouseEvent, tab: OpenTab) {
  ev.preventDefault();
  const items: ContextMenuItem[] = [
    {
      label: 'Open to the Side',
      shortcut: getShortcutKeys('splitEditor'),
      disabled: tab.kind === 'launcher' || tab.kind === 'settings',
      action: () => toggleSplitEditor(tab.id),
    },
    { separator: true },
    { label: 'Close Tab', action: () => requestCloseTabs([tab.id]) },
    {
      label: 'Close Other Tabs',
      action: () => requestCloseTabs(tabs.value.filter((t) => t.id !== tab.id).map((t) => t.id)),
    },
    {
      label: 'Close All Tabs',
      action: () => requestCloseTabs(tabs.value.map((t) => t.id)),
    },
    { separator: true },
    {
      label: 'Copy Path',
      // Only real files have a path worth copying (not scratch files, Settings or the Studio).
      disabled: tab.path.startsWith('playground/') || (tab.kind !== 'code' && tab.kind !== 'image'),
      action: () => {
        navigator.clipboard.writeText(tab.path);
        showToast('Copied the path.');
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

/** The Reload in Game button on a Scout reply: restart each changed script on the test server. */
async function reloadScoutChangesInGame(paths: string[]) {
  const linkedServer = workspaceKind.value === 'resource' ? effectiveServerRoot.value : null;
  const reloaded = new Set<string>();
  for (const path of paths) {
    try {
      const job = await backend.triggerHmrForFile(path, '', [], linkedServer);
      if (!job) continue;
      if (job.kind === 'rejected' || job.outcome === 'failed' || job.outcome === 'dropped') {
        showToast(job.error || `Could not reload ${job.resource}.`, 'error');
        return;
      }
      reloaded.add(job.resource);
    } catch (err) {
      showToast(`Could not reload the changes in game. ${friendlyError(err)}`, 'error');
      return;
    }
  }
  await pollHmrState();
  if (reloaded.size) showToast(`Reloading ${[...reloaded].join(', ')} in game.`);
  else showToast('None of these files belong to a script, so there is nothing to reload.');
}

async function handleAgentEditedFiles(paths: string[], quiet = false) {
  if (!paths.length) return;
  await reloadTabsFromDisk(paths, 'Scout');
  await refreshWorkspace();
  if (!quiet) showToast(`Scout changed ${paths.length} ${paths.length === 1 ? 'file' : 'files'}.`);
}

// Multi-kind tab helpers
let untitledCount = 1;
function openUntitledLuaTab() {
  let id: string;
  do {
    id = `untitled-${untitledCount++}.lua`;
  } while (tabs.value.some(t => t.id === id));
  tabs.value.push({
    id,
    kind: 'code',
    path: `playground/client/${id}`,
    name: id,
    content: `-- ${id}: a scratch file. Press Ctrl+K to look things up, F5 to run it in the simulator.\n`,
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

const SYSTEM_RESOURCE_NAMES = new Set([
  'mapmanager',
  'spawnmanager',
  'basic-gamemode',
  'redm-map-one',
  'chat',
  'chat-theme-example',
  'chat-theme-gtao',
  'hardcap',
  'sessionmanager',
  'sessionmanager-rdr3',
  'playernames',
  'player-data',
  'baseevents',
  'rconlog',
  'runcode',
  'fivem',
  'fivem-map-hipster',
  'fivem-map-skater',
  'example-loadscreen',
  'scout-hmr',
  'scout_e2e',
]);

function pickDefaultResource(list: ResourceInfo[]): ResourceInfo | null {
  if (!list.length) return null;
  const custom = list.find((r) => !SYSTEM_RESOURCE_NAMES.has(r.name.toLowerCase()));
  return custom ?? list[0];
}

const activeFileResource = computed<ResourceInfo | null>(() => {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code' || tab.path.startsWith('playground/') || !analysis.value?.resources.length) {
    return null;
  }
  const fp = tab.path.replace(/\\/g, '/').toLowerCase();
  return (
    analysis.value.resources
      .filter((r) => fp.startsWith(r.path.replace(/\\/g, '/').toLowerCase() + '/'))
      .sort((a, b) => b.path.length - a.path.length)[0] ?? null
  );
});

const studioResourceFiles = computed(() => {
  if (!resourcePath.value) return [];
  const base = resourcePath.value.replace(/\\/g, '/').replace(/\/+$/, '');
  const baseLower = base.toLowerCase() + '/';
  const rank = (rel: string) => {
    const l = rel.toLowerCase();
    if (l === 'fxmanifest.lua' || l === '__resource.lua') return 0;
    if (l.startsWith('client/')) return 1;
    if (l.startsWith('server/')) return 2;
    if (l.startsWith('shared/') || l.includes('config')) return 3;
    if (l.endsWith('.html') || l.startsWith('html/') || l.startsWith('web/')) return 4;
    return 5;
  };
  return indexedQuickFiles.value
    .filter((f) => f.path.replace(/\\/g, '/').toLowerCase().startsWith(baseLower))
    .map((f) => {
      const norm = f.path.replace(/\\/g, '/');
      const relPath = norm.slice(base.length + 1);
      return { name: f.name, path: f.path, relPath, context: f.context };
    })
    .sort((a, b) => rank(a.relPath) - rank(b.relPath) || a.relPath.localeCompare(b.relPath));
});

const projectView = ref<'resources' | 'files'>('resources');
const expandedResourcePaths = ref<Set<string>>(new Set());
const showSystemResources = ref(false);
const studioPreferredFile = ref<string | null>(null);
const studioAllResources = ref(false);

const inVisualStudio = computed(
  () => activeTab.value?.kind === 'studio' && studioView.value === 'visual'
);

// applyStudioFocus owns transitions between tabs. A second restore here
// would overwrite the code layout when switching out of Visual mode.
watch(studioView, (mode) => {
  if (mode === 'visual' && activeTab.value?.kind === 'studio' && leftView.value === 'explorer') {
    leftSidebarOpen.value = false;
  }
}, { flush: 'sync' });

function toggleSidePanel() {
  if (inVisualStudio.value && !leftSidebarOpen.value) {
    studioView.value = 'split';
    leftView.value = 'explorer';
  }
  leftSidebarOpen.value = !leftSidebarOpen.value;
}

const customServerResources = computed(() =>
  (analysis.value?.resources ?? []).filter((r) => !SYSTEM_RESOURCE_NAMES.has(r.name.toLowerCase()))
);
const systemServerResources = computed(() =>
  (analysis.value?.resources ?? []).filter((r) => SYSTEM_RESOURCE_NAMES.has(r.name.toLowerCase()))
);

function toggleResourceExpanded(resPath: string) {
  const next = new Set(expandedResourcePaths.value);
  if (next.has(resPath)) next.delete(resPath);
  else next.add(resPath);
  expandedResourcePaths.value = next;
}

function filesForResource(resPath: string) {
  const base = resPath.replace(/\\/g, '/').replace(/\/+$/, '');
  const baseLower = base.toLowerCase() + '/';
  return indexedQuickFiles.value
    .filter((f) => f.path.replace(/\\/g, '/').toLowerCase().startsWith(baseLower))
    .map((f) => ({
      name: f.name,
      path: f.path,
      relPath: f.path.replace(/\\/g, '/').slice(base.length + 1),
      context: f.context,
    }))
    .sort((a, b) => a.relPath.localeCompare(b.relPath));
}

function openFileOrSyncStudio(filePath: string) {
  if (activeTab.value?.kind === 'studio' && resourcePath.value) {
    const rPrefix = resourcePath.value.replace(/\\/g, '/').toLowerCase() + '/';
    if (filePath.replace(/\\/g, '/').toLowerCase().startsWith(rPrefix)) {
      studioPreferredFile.value = filePath;
      if (studioView.value === 'visual') studioView.value = 'split';
      return;
    }
  }
  void openFileByPath(filePath);
}

function openResourceInStudio(r: ResourceInfo, mode: StudioViewMode = 'visual') {
  studioAllResources.value = false;
  if (resourcePath.value !== r.path) {
    void bindStudioResource(r, true);
  }
  studioView.value = mode;
  openStudio();
}

async function selectAllResourcesInStudio() {
  studioAllResources.value = true;
  studioPart.value = 'map';
  await loadAllServerMapFeatures();
}

function openActiveFileInStudio(mode: StudioViewMode = 'visual') {
  const res = activeFileResource.value;
  const tab = activeTab.value;
  if (!res || !tab) return;
  const lower = tab.name.toLowerCase();
  let targetPart: ResourcePartId = 'logic';
  if (lower === 'fxmanifest.lua' || lower === '__resource.lua') targetPart = 'overview';
  else if (lower.endsWith('.html') || lower.endsWith('.css')) targetPart = 'interface';
  else if (lower.endsWith('.sql')) targetPart = 'database';
  else if (activeLuaSpatialCount.value > 0) targetPart = 'map';
  studioPreferredFile.value = tab.path;
  studioView.value = mode;
  if (resourcePath.value !== res.path) {
    void bindStudioResource(res, true);
  }
  openStudio(targetPart);
}

async function loadAllServerMapFeatures() {
  if (!workspaceRoot.value || !analysis.value?.resources.length) return;
  const customResources = analysis.value.resources.filter(
    (r) => !SYSTEM_RESOURCE_NAMES.has(r.name.toLowerCase())
  );
  const targets = customResources.length ? customResources : analysis.value.resources.slice(0, 12);
  let all: MapFeature[] = [];
  try {
    const files = await backend.listWorkspaceFiles(workspaceRoot.value, 4000);
    for (const r of targets) {
      const rPrefix = r.path.replace(/\\/g, '/').toLowerCase() + '/';
      const luaFiles = files
        .filter((f) => {
          const p = f.path.replace(/\\/g, '/').toLowerCase();
          return p.startsWith(rPrefix) && p.endsWith('.lua') && !p.endsWith('/fxmanifest.lua');
        })
        .slice(0, 15);
      const sources: Array<{ path: string; name: string; src: string }> = [];
      for (const f of luaFiles) {
        try {
          sources.push({ path: f.path, name: f.name, src: await backend.readFile(f.path) });
        } catch {
          // skip unreadable
        }
      }
      const useSites = sources.flatMap((s) => findUseSites(s.src));
      for (const s of sources) {
        const parsed = parseSpatialFeaturesFromLua(s.src, s.path, s.name, { useSites }).map((feat) => {
          if (feat.kind === 'blip') return { ...feat, label: `${feat.label} (${r.name})` };
          return { ...feat, name: `${feat.name} (${r.name})` };
        });
        all = all.concat(parsed);
      }
    }
    mapFeatures.value = all;
    markStudioClean();
    showToast(
      all.length
        ? `Loaded ${all.length} ${all.length === 1 ? 'blip or zone' : 'blips and zones'} from ${targets.length} server ${targets.length === 1 ? 'script' : 'scripts'}.`
        : 'No blips or zones with fixed coordinates were found in your server scripts.'
    );
  } catch (err) {
    showToast(`Could not read your server scripts. ${friendlyError(err)}`);
  }
}

function openStudio(part?: ResourcePartId) {
  if (part) studioPart.value = part;
  // Auto-bind to the active file's resource, or the first custom resource in the open server/script.
  if (!resourcePath.value && !studioHasUnsavedChanges.value && analysis.value?.resources.length) {
    const fp = lastActiveCodeTab.value?.path ?? '';
    const owner = fp
      ? analysis.value.resources
          .filter((r) => fp.replace(/\\/g, '/').toLowerCase().startsWith(r.path.replace(/\\/g, '/').toLowerCase() + '/'))
          .sort((a, b) => b.path.length - a.path.length)[0]
      : null;
    const target = owner ?? pickDefaultResource(analysis.value.resources);
    if (target) void bindStudioResource(target, true);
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
const lastStudioCheckpoint = ref<string | null>(null)
watch([resourcePath,studioDiskRevision],async ([base],_,onCleanup)=>{
  lastStudioCheckpoint.value=null
  if (!base) return
  let cancelled=false
  onCleanup(()=>{cancelled=true})
  const list=await backend.listCheckpoints().catch(()=>[])
  if(!cancelled)lastStudioCheckpoint.value=list.find(c=>c.tool==='studio'&&!c.undone&&isInsidePath(c.path,base))?.id??null
},{immediate:true})
async function undoStudioSave(){
  const path=resourcePath.value
  const checkpoint=lastStudioCheckpoint.value
  if(!path||!checkpoint||studioSaving.value)return
  if(studioHasUnsavedChanges.value||tabs.value.some(t=>isInsidePath(t.path,path)&&isUnsaved(t))){
    showToast('Save or discard the open edits in this script before restoring its previous version.','error')
    return
  }
  studioSaving.value=true
  let restored=false
  try{
    const paths=await backend.undoStudio(path,checkpoint)
    restored=true
    studioDiskRevision.value++
    const remaining:string[]=[]
    for(const file of paths){
      const tab=tabs.value.find(t=>samePath(t.path,file))
      if(!tab||isUnsaved(tab))continue
      if((await backend.readOptional(file))===null)closeTab(tab.id)
      else remaining.push(file)
    }
    await reloadTabsFromDisk(remaining,'Restore')
    await refreshWorkspace()
    if(resourcePath.value!==path||studioHasUnsavedChanges.value)return
    const resource=analysis.value?.resources.find(r=>samePath(r.path,path))
    if(resource)await bindStudioResource(resource,true,true)
    else if(await backend.readOptional(path+'/fxmanifest.lua')===null)detachStudioDraft()
    else throw new Error('Reopen the script to reload the restored files.')
    showToast(`Restored ${paths.length} file${paths.length===1?'':'s'}. ${resource?'Reload the script before playing.':'Your design is back in drafts.'}`)
  }catch(err){
    showToast((restored?'Files were restored. Refresh the workspace. ':'Could not undo that save. ')+friendlyError(err),'error')
  }finally{studioSaving.value=false}
}

/** Before Resource Studio drops what is on screen: offer to save it. False means "stay". */
async function confirmDiscardStudio(): Promise<boolean> {
  if (!studioHasUnsavedChanges.value) return true;
  const answer = await askUser({
    title: `Save your work on ${resourceName.value}?`,
    message: 'Resource Studio has changes that are not saved yet. If you do not save them, they are lost.',
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'discard', label: "Don't Save", kind: 'danger' },
      { id: 'save', label: 'Save', kind: 'primary' },
    ],
  });
  if (answer === 'save') return saveStudioResource();
  return answer === 'discard';
}

const practiceOrigins=ref(new Map<string,{root:string,resource:string}>())
const practiceOriginal=computed(()=>resourcePath.value?practiceOrigins.value.get(resourcePath.value.replace(/\\/g,'/').toLowerCase()):undefined)

async function switchPractice(root:string,script:string){
  await openWorkspace(root)
  if(!workspaceRoot.value||!samePath(workspaceRoot.value,root))return false
  const found=analysis.value?.resources.find(r=>samePath(r.path,script))
  if(!found)return false
  if(!resourcePath.value||!samePath(resourcePath.value,script))await bindStudioResource(found,true,true)
  if(!resourcePath.value||!samePath(resourcePath.value,script))return false
  studioAllResources.value=false
  openStudio('overview')
  return true
}
async function returnFromPractice(){
  const original=practiceOriginal.value
  if(!original||studioSaving.value)return
  if(await switchPractice(original.root,original.resource))showToast('Back in the original. The practice copy is still available in recent folders.')
}
async function copyForPractice(){
  const path=resourcePath.value
  const root=workspaceRoot.value
  if(!root||!path||studioSaving.value)return
  const changed=()=>root!==workspaceRoot.value||path!==resourcePath.value||studioHasUnsavedChanges.value||tabs.value.some(t=>isInsidePath(t.path,path)&&isUnsaved(t))
  if(changed()){
    showToast('Save or discard changes to this script before copying the files on disk.','info')
    return
  }
  studioSaving.value=true
  try{
    const parent=await backend.pickFolderDialog()
    if(!parent||changed())return
    const report=await backend.auditRelease(path)
    const answer=await askUser({
      title:'Make a local practice copy?',
      message:`Copy ${report.included.length} saved files and the Studio design for ${report.resource_name} to a new folder in ${parent}.\n\nLeaves out Git history, chats, environment files and other package exclusions (${report.excluded.length}). Custom code and any database references stay intact. Use a separate test database before playing. No startup changes.`,
      buttons:[{id:'cancel',label:'Cancel'},{id:'copy',label:'Copy and open',kind:'primary'}]
    })
    if(answer!=='copy'||changed())return
    const copy=await backend.practiceCopy(path,parent,report.digest)
    practiceOrigins.value.set(copy.replace(/\\/g,'/').toLowerCase(),{root,resource:path})
    if(changed()||!(await switchPractice(copy,copy)))showToast('Practice copy saved at '+copy)
    else showToast('Editing a practice copy. Use the script menu to return to the original.')
  }catch(e){showToast('Could not open a practice copy. '+friendlyError(e),'error')}
  finally{studioSaving.value=false}
}

function studioFeatureKey(f: MapFeature): string {
  const name = f.kind === 'blip' ? f.label : f.name;
  const where = f.kind === 'polyzone' ? f.points.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(';') : `${f.x.toFixed(1)},${f.y.toFixed(1)}`;
  return `${f.kind}|${name}|${where}`;
}

async function bindStudioResource(r: ResourceInfo, silent = false, fullScan=false) {
  if (silent ? studioHasUnsavedChanges.value : !(await confirmDiscardStudio())) return;
  const sep = r.path.includes('\\') ? '\\' : '/';
  resetStudioParts();
  bindExistingResource({ name: r.name, path: r.path, dependencies: r.dependencies });
  // Bring back what was built here before (logic, tables, interface, prompts, map).
  let designLoaded = false;
  const coverage=scanCoverage.value
  coverage.active=true
  const current=()=>resourcePath.value===r.path && scanCoverage.value===coverage
  try {
    const raw=await backend.readOptional([r.path, ...STUDIO_DESIGN_PATH].join(sep));
    if (!current()) return;
    if (raw!==null) {
      designLoaded=importStudioDesign(raw);
      if (!designLoaded) coverage.designIssue='Studio cannot open this version of .scout/studio.json. Check the file in Code or restore a working copy.'
    }
  } catch (e) {
    if (!current()) return;
    coverage.designIssue='Could not read .scout/studio.json. '+friendlyError(e)
  }
  const savedFeatures = designLoaded ? [...mapFeatures.value] : [];
  boundResourceHtml.value = '';
  boundResourceHtmlPath.value = null;
  // Pull this resource's real blips, zones & HTML UI into Studio — visual studio edits the same files as code.
  let imported: MapFeature[] = [];
  let importedLogic: ReturnType<typeof buildFlowFromResource> | null = null;
  let importedTables: ReturnType<typeof parseSqlTables> = [];
  if (workspaceRoot.value) {
    try {
      const files = await backend.listWorkspaceFiles(r.path, fullScan?20000:4000);
      if (!current()) return;
      const rPrefix = r.path.replace(/\\/g, '/').toLowerCase() + '/';
      const resFiles = files.filter((f) => f.path.replace(/\\/g, '/').toLowerCase().startsWith(rPrefix));
      coverage.indexLimit=files.length>=(fullScan?20000:4000)
      const allLua = resFiles
        .filter((f) => !isGeneratedFile(f.path) && f.name.toLowerCase().endsWith('.lua') && f.name.toLowerCase() !== 'fxmanifest.lua')
      coverage.total=allLua.length
      const luaFiles=fullScan?allLua:allLua.slice(0,30)
      coverage.skippedByLimit=allLua.slice(luaFiles.length).map(f=>f.path)
      const luaContents: Array<{ path: string; name: string; content: string }> = [];
      for (const f of luaFiles) {
        try {
          if(!current())return
          const content = await backend.readFile(f.path)
          luaContents.push({path:f.path,name:f.name,content})
          coverage.inspected.push(f.path)
          coverage.prompts+=(content.match(/\b(?:UiPromptRegisterBegin|PromptRegisterBegin|RegisterPrompt|Uiprompt:new)\s*\(/gi)??[]).length
        } catch {
          coverage.skipped.push(f.path)
        }
      }
      // Every file's calls first, so each position is read knowing how the whole resource uses it.
      if (!current()) return;
      studioUseSites.clear();
      for (const l of luaContents) studioUseSites.set(useSitesKey(l.path), findUseSites(l.content));
      const useSites = [...studioUseSites.values()].flat();
      for (const l of luaContents) {
        imported = imported.concat(parseSpatialFeaturesFromLua(l.content, l.path, l.name, { useSites }));
      }
      // Logic & Database come straight from the script's real code, so every part is live-linked.
      const sqlSources = [...luaContents.map((l) => l.content)];
      const sqlFiles=resFiles.filter((f) => !isGeneratedFile(f.path) && f.name.toLowerCase().endsWith('.sql'))
      coverage.sqlTotal=sqlFiles.length
      if(!fullScan)coverage.skippedByLimit.push(...sqlFiles.slice(10).map(f=>f.path))
      for (const sf of fullScan?sqlFiles:sqlFiles.slice(0,10)) {
        if (!current()) return;
        try {
          sqlSources.push(await backend.readFile(sf.path));
          coverage.sql.push(sf.path)
        } catch {
          coverage.skipped.push(sf.path)
        }
      }
      if(!current())return
      importedLogic = buildFlowFromResource(luaContents);
      importedTables = sqlSources.flatMap((s) => parseSqlTables(s));
      const htmlFile =
        resFiles.find((f) => /(?:^|[\\/])index\.html$/i.test(f.path)) ??
        resFiles.find((f) => f.name.toLowerCase().endsWith('.html'));
      if (htmlFile) {
        try {
          const html=await backend.readFile(htmlFile.path);
          if (!current()) return;
          coverage.menu=htmlFile.path
          boundResourceHtml.value = html;
          boundResourceHtmlPath.value = htmlFile.path;
          nuiStudioState.studioMode = 'preview';
          // Show the resource's own page, not the designer's starter layout.
          nuiStudioState.designDirty = false;
          nuiReloadNonce.value++;
        } catch {
          coverage.skipped.push(htmlFile.path)
        }
      }
    } catch (e) {
      coverage.failure='Could not finish inspecting the script. '+friendlyError(e)
    }
  }
  if (!current()) return;
  if (designLoaded) {
    // The code is the truth: everything read from it comes fresh, so a saved copy of a blip that
    // has since moved or gone never lingers. Only what was placed in Studio itself is kept.
    // Icons saved under names RDR3 does not have are corrected as they load.
    const placed = savedFeatures
      .filter((f) => !f.source)
      .map((f) => (f.kind === 'blip' ? { ...f, sprite: blipSpriteName(f.sprite) } : f));
    // Preserve references to source-backed locations across a fresh import.
    for(const point of imported){
      const candidates=savedFeatures.filter(p=>p.source&&point.source&&samePath(p.source.filePath,point.source.filePath)&&p.kind===point.kind&&
        p.source.rawSnippet===point.source.rawSnippet)
      if(candidates.length===1&&imported.filter(other=>other.source?.rawSnippet===point.source?.rawSnippet&&other.source?.filePath===point.source?.filePath).length===1)point.id=candidates[0].id
    }
    const seen = new Set(imported.map(studioFeatureKey));
    mapFeatures.value = [...imported, ...placed.filter((f) => !seen.has(studioFeatureKey(f)))];
  } else {
    mapFeatures.value = imported;
  }
  if (importedLogic) {
    // The code is the truth: steps read from it always come fresh; only steps you added by hand are kept.
    const handAdded = designLoaded ? flowNodes.value.filter((n) => !(n as SourcedFlowNode).source) : [];
    const keepIds = new Set(handAdded.map((n) => n.id));
    const handEdges = designLoaded ? flowEdges.value.filter((e) => keepIds.has(e.from) || keepIds.has(e.to)) : [];
    flowNodes.value = [...importedLogic.nodes, ...handAdded];
    flowEdges.value = [...importedLogic.edges, ...handEdges];
  }
  if (importedTables.length) {
    const handTables = designLoaded ? sqlTables.value.filter((t) => !t.fromSource) : [];
    sqlTables.value = [...importedTables, ...handTables.filter((t) => !importedTables.some((it) => it.name === t.name))];
  }
  // What was just loaded is the starting point, not unsaved work.
  markStudioClean();
  coverage.active=false
  if (coverage.designIssue||coverage.failure) {
    showToast(coverage.designIssue||coverage.failure,'error')
  } else if (!silent || imported.length || designLoaded) {
    showToast(
      designLoaded
        ? `Editing ${r.name}. Your saved Studio work is loaded.`
        : imported.length
          ? `Editing ${r.name}. Loaded ${imported.length} ${imported.length === 1 ? 'blip or zone' : 'blips and zones'} from its code.`
          : `Editing ${r.name}.`
    );
  }
}

/** Save the resource being built in Resource Studio. Returns true when everything was written. */
async function saveStudioResource(): Promise<boolean> {
  if (resourcePath.value && workspaceRoot.value && !isInsidePath(resourcePath.value,workspaceRoot.value)) {
    showToast('Reopen the original workspace before saving the recovered resource.', 'error');
    return false;
  }
  if (!workspaceRoot.value||(!resourcePath.value&&workspaceKind.value==='resource')) {
    if(!isTauriRuntime()){showToast('Use the desktop app to choose a destination for your design.');return false}
    const picked=await backend.pickFolderDialog()
    if(!picked)return false
    const destination=await backend.scanWorkspace(picked)
    if(destination.workspace_kind==='resource'){showToast('Choose a parent folder or server. Each script needs its own folder.','error');return false}
    await openWorkspace(picked,{keepNewDraft:true})
    if(!workspaceRoot.value||!samePath(workspaceRoot.value,picked))return false
  }
  const sep = workspaceRoot.value.includes('\\') ? '\\' : '/';
  if (!resourcePath.value && !/^[a-zA-Z0-9_-]+$/.test(resourceName.value)) {
    showToast('Use letters, digits, underscores or dashes in the resource name.', 'error');
    return false;
  }
  const base = resourcePath.value ?? [workspaceRoot.value,...(workspaceKind.value==='server' ? ['resources','[local]']:[]), resourceName.value].join(sep);
  if (!resourcePath.value) {
    const clash = analysis.value?.resources.find((r) => r.path === base || r.name === resourceName.value);
    if (clash) {
      showToast(`A resource named ${resourceName.value} already exists. Pick it from the resource menu to edit it, or choose another name.`);
      return false;
    }
  }
  if (studioSaving.value) return false;
  studioSaving.value = true;
  try {
    const paths = await saveDesign(base, sep, {
      read: path => backend.readOptional(path),
      dirty: path => tabs.value.some(t => samePath(t.path, path) && isUnsaved(t)),
      approve: async paths => (await askUser({
        title: 'Replace files edited outside Studio?',
        message: `Saving will overwrite manual changes in ${paths.join(', ')}.`,
        buttons: [{ id: 'cancel', label: 'Cancel', kind: 'primary' }, { id: 'replace', label: 'Replace', kind: 'danger' }],
      })) === 'replace',
      preview: previewStudioChanges,
      verifyWrites: true,
      commit: edits => backend.commitFiles(edits, true, workspaceRoot.value!),
    });
    if (!paths) return false;
    if (!paths.length) {
      showToast('Already up to date. No files changed.')
      return !studioHasUnsavedChanges.value
    }
    lastStudioSavePath.value = base;
    studioDiskRevision.value++;
    await reloadTabsFromDisk(paths, 'Resource Studio');
    await refreshWorkspace().catch(e => showToast(friendlyError(e), 'error'));
    const target = paths.find(path => /\.(lua|html|js|css)$/i.test(path));
    if (autoHmrOnSave.value && hmrStatus.value?.companion_connected && target) {
      try {
        const job = await backend.triggerHmrForFile(target, '', [], workspaceKind.value === 'resource' ? effectiveServerRoot.value : null);
        if (job?.error) throw new Error(job.error);
        await pollHmrState();
      } catch (err) {
        showToast(`Saved. Live Reload failed. ${friendlyError(err)}`, 'error');
        return !studioHasUnsavedChanges.value;
      }
    }
    showToast(`Saved ${paths.length} files in ${resourceName.value}.`);
    return !studioHasUnsavedChanges.value;
  } catch (err) {
    showToast(`Could not save ${resourceName.value}. ${friendlyError(err)}`, 'error');
    return false;
  } finally {
    studioSaving.value = false;
  }
}
const lastStudioSavePath = ref<string | null>(null);

/** Git pulled new commits: every open file may have changed underneath its tab. */
async function handleGitPulled() {
  await reloadTabsFromDisk(
    tabs.value.filter((t) => t.kind === 'code' && !isScratch(t)).map((t) => t.path),
    'The pull'
  );
  await refreshWorkspace();
}

/** Closing the app or restarting for an update: nothing unsaved is dropped without asking. */
async function settleBeforeExit(): Promise<boolean> {
  if (pendingReview.value) {
    showToast('Finish or discard the current proposal before closing.');
    return false;
  }
  if (studioSaving.value || !(await settleUnsavedWork(tabs.value)) || !(await confirmDiscardStudio()) || !(await recovery.close())) return false;
  await plugins.shutdown();
  return true;
}

const agentAllScripts=ref(false)
const agentTarget=computed(()=>activeTab.value?.kind==='studio'?
  analysis.value?.resources.find(r=>resourcePath.value&&samePath(r.path,resourcePath.value))??null:activeFileResource.value)
const agentScope=computed(()=>agentAllScripts.value?null:agentTarget.value)
const agentDraft=computed(()=>activeTab.value?.kind==='studio'&&!resourcePath.value?resourceName.value:null)
watch([workspaceRoot,()=>agentTarget.value?.path,agentDraft],()=>{agentAllScripts.value=false})
const agentBuffers=computed(()=>tabs.value.filter(t=>t.kind==='code'&&agentScope.value&&isInsidePath(t.path,agentScope.value.path)))
const {latest:studioTestResults,playRequest,testing:testingActivity}=usePlayTests()
const canTestActivity=computed(()=>activeTab.value?.kind==='studio'&&!!interaction.value)
async function runSimulator(action?:Parameters<typeof runLuaSimulator>[0]){
  if(!canTestActivity.value||action)return runLuaSimulator(action)
  activityRequest.value++
  studioView.value='visual'
  studioPart.value='overview'
  await nextTick()
  playRequest.value++
}
const agentVisual=computed(()=>{
  if(activeTab.value?.kind!=='studio'||agentAllScripts.value||!rightDockOpen.value)return ''
  const evidence=studioTestResults.value.slice(-4).map(({id,product,passed,summary,revision})=>({id,product,passed,summary,revision}))
  const replay=resourcePath.value?replayRows(resourceName.value).slice(-20):[]
  const trace=replay.length?'\nTest server observations, verify revision and wallet independently\n'+JSON.stringify(replay):''
  return trace+buildScoutPartPrompt(studioPart.value).split('\nMy question:')[0]+(evidence.length?'\nSimulated actions with mocks\n'+JSON.stringify(evidence):'')
})
const liveEvidence=computed(()=>{
  const status=liveStatus.value
  if(!status?.id||!status.path||!agentScope.value||!isInsidePath(status.path,agentScope.value.path))return ''
  return 'Debugger · '+status.phase+' · '+status.path+(status.pause?' at line '+status.pause.line:'')
})
function askScoutAboutPart(part: ResourcePartId, source?: 'play' | 'live') {
  agentAllScripts.value=false
  pendingAgentPrompt.value = source==='play' ? 'Explain the selected play test and what to try next.'
    : source==='live' ? 'Explain the selected live replay and the first failed step.'
    : 'Explain this '+part+' selection, its connections and what still needs testing.';
  rightTab.value = 'agent';
  rightDockOpen.value = true;
}

function openStudioFiles(files: Array<{ path: string; name: string; content: string; context: string }>) {
  for (const f of files) openGeneratedFileTab(f);
  showToast(`Opened ${files.length} scratch ${files.length === 1 ? 'file' : 'files'}. Save the resource to write them to your folder.`);
}

function openNuiPreviewTab() {
  openStudio('interface');
}

function handleSyncVisualNuiHtml(html: string) {
  const id = 'playground/web/index.html';
  // Only ever the scratch page. An index.html the user opened from their own resource is never touched.
  const existing = tabs.value.find((t) => t.kind === 'code' && t.path === id);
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
  showToast('Opened the interface as a scratch file, web/index.html.');
}

function handleGenerateVisualNuiLua(luaCode: string) {
  const id = 'playground/client/nui_bridge.lua';
  const existing = tabs.value.find((t) => t.kind === 'code' && t.path === id);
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
  showToast('Opened client/nui_bridge.lua as a scratch file. It is the Lua that drives this interface.');
}

async function homeChange(r:ResourceInfo) {
  if(!resourcePath.value||!samePath(resourcePath.value,r.path))await bindStudioResource(r)
  if(resourcePath.value&&samePath(resourcePath.value,r.path)){
    studioAllResources.value=false
    studioView.value='visual'
    openStudio('overview')
  }
}
async function homeFix(r:ResourceInfo){
  try{
    const files=await backend.listWorkspaceFiles(r.path,5000)
    const lua=files.find(f=>/\.lua$/i.test(f.path)&&!/(?:fxmanifest|__resource)\.lua$/i.test(f.path))
    if(!lua){showToast('No Lua file found for '+r.name+'. Choose another script or inspect its files.');return}
    await openFileByPath(lua.path)
    await nextTick()
    if(activeFileResource.value?.path!==r.path)return
    simMode.value='resource'
    await runSimulator()
  }catch(e){showToast(friendlyError(e),'error')}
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
  const existing = tabs.value.find((t) => t.kind === 'code' && t.path === id);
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

function openFlowStudioTab() {
  openStudio('logic');
}

function openGeneratedFileTab(payload: { path: string; name: string; content: string; context: string }) {
  const existing = tabs.value.find((t) => t.path === payload.path);
  if (existing) {
    activeTabId.value = existing.id;
    // A real file from the user's folder is never replaced from here. Pick up what is on disk
    // instead, which asks first when the tab has unsaved changes.
    if (existing.kind === 'code' && /^([A-Za-z]:[\\/]|[\\/])/.test(existing.path)) {
      void reloadTabsFromDisk([existing.path], 'Resource Studio');
    } else {
      existing.content = payload.content;
    }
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
  dbDriver?: import('@/core/studio/drivers').DbDriver;
  includeNui?: boolean;
  includeNuiBridge?: boolean;
  includeFlow?: boolean;
}) {
  // Only ever the scratch manifest. A real fxmanifest.lua the user has open is never rewritten from here.
  const isScratchManifest = (t: OpenTab) => t.kind === 'code' && t.path === 'playground/fxmanifest.lua';
  let manifestTab = tabs.value.find(isScratchManifest);
  if (!manifestTab) {
    openStarterManifestTab();
    manifestTab = tabs.value.find(isScratchManifest);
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
    if (src.includes("'"+entry+"'")||src.includes('"'+entry+'"')) return;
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
  } else if (opts.dbDriver === 'feather-mysql') {
    ensureInBlock('server_scripts', '@feather-mysql/lib/DB.lua');
    ensureInBlock('dependencies','feather-mysql');
  } else if (opts.dbDriver === 'feathersql') {
    ensureInBlock('dependencies', 'feather-sql');
  }

  manifestTab.content = src;
  activeTabId.value = manifestTab.id;
  codeViewMode.value = 'manifest';
  showToast('Updated the scratch fxmanifest.lua to load the new files.');
}

function handleWireAllNui(payload: { html: string; lua: string }) {
  handleSyncVisualNuiHtml(payload.html);
  handleGenerateVisualNuiLua(payload.lua);
  wireManifestAutomatically({ includeNui: true, includeNuiBridge: true });
  showToast('Opened web/index.html, client/nui_bridge.lua and fxmanifest.lua as scratch files.');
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
  const [removed] = tabs.value.splice(idx, 1);
  if (removed.kind === 'code') void nextTick(() => forgetDocument(removed.path));
  if (splitTabId.value === id) {
    splitTabId.value = null;
    splitDiffMode.value = false;
  }
  if (activeTabId.value === id) {
    activeTabId.value = tabs.value[Math.max(0, idx - 1)]?.id ?? '';
  }
}

watch(shopRequested,async()=>{
  try{
    if(interaction.value?.recipe!=='shop'){
      if(!interaction.value && !nuiDesignWidgets.value.length && !flowNodes.value.some(n=>n.kind==='trigger_nui')){
        addActivity('shop')
      }else{
        const answer=await askUser({
          title:'Start a connected shop?',
          message:'The shop uses its own menu and purchase handler. Start a separate draft to keep the current files intact.',
          buttons:[{id:'cancel',label:'Keep editing'},{id:'shop',label:'New shop draft',kind:'primary'}]
        })
        if(answer!=='shop'||!(await confirmDiscardStudio()))return
        startActivity(resourceName.value+'-shop','shop','standalone')
      }
    }
    studioView.value='visual'
    studioAllResources.value=false
    openStudio('overview')
  }catch(e){showToast(friendlyError(e),'error')}
})

async function beginActivity(request:{name:string;recipe:Recipe;framework:Framework}){
  if(!(await confirmDiscardStudio()))return
  startActivity(request.name,request.recipe,request.framework)
  studioAllResources.value=false
  studioPreferredFile.value=null
  studioView.value='visual'
  openStudio('overview')
}

async function handleResourceCreated(res: ScaffoldResult) {
  await refreshWorkspace();
  await openFileByPath(res.entry_file);
  const made = res.created_files.length;
  const name = res.resource_dir.split(/[\\/]/).pop() ?? '';
  const startsWithServer = res.added_to_server_cfg ? ` Added "ensure ${name}" to server.cfg, so it starts with your server.` : '';
  showToast(
    `Created ${made} ${made === 1 ? 'file' : 'files'}.${startsWithServer} Press ${getShortcutKeys('simulate')} to try it in the simulator.`
  );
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
      'scout-1',
      ctx.prefix,
      ctx.suffix,
      tab.path
    );
    if (completion.trim()) {
      ghostText.value = completion;
      showToast('Suggestion ready. Press Tab to accept or Esc to dismiss.');
    } else {
      showToast('No suggestion this time.');
    }
  } catch {
    showToast('Start the built-in model in Settings, then Models, to get suggestions.');
  }
}

async function formatActiveTab() {
  const tab = activeTab.value;
  if (!tab || tab.kind !== 'code') return;
  const before = tab.content;
  try {
    const formatted = await backend.formatDocument(tab.path, before, 4);
    if (tab.content !== before) return; // typed while it ran: leave the newer text alone
    if (formatted !== before) {
      tab.content = formatted;
      showToast(`Tidied up ${tab.name}.`);
    } else {
      showToast(`${tab.name} is already tidy.`);
    }
  } catch (err) {
    showToast(`Could not tidy up ${tab.name}. ${friendlyError(err)}`);
  }
}

const unsavedTabCount = computed(
  () => tabs.value.filter((t) => t.kind === 'code' && t.content !== t.savedContent).length
);

function isUnsaved(tab: OpenTab) {
  return tab.kind === 'code' && tab.content !== tab.savedContent;
}
/** Scratch files live in memory only: there is nowhere to save them. */
function isScratch(tab: OpenTab) {
  return tab.path.startsWith('playground/');
}

/**
 * Before these tabs go away, ask what to do with unsaved work.
 * Returns true when it is safe to close them (saved, or the user chose to discard).
 */
async function settleUnsavedWork(closing: OpenTab[]): Promise<boolean> {
  const unsaved = closing.filter(isUnsaved);
  if (!unsaved.length) return true;
  const files = unsaved.filter((t) => !isScratch(t));
  const scratch = unsaved.filter(isScratch);

  if (scratch.length && (files.length || scratch.length > 1)) {
    for (const tab of scratch) if (!(await settleUnsavedWork([tab]))) return false;
    return settleUnsavedWork(files);
  }
  if (!files.length) {
    const one = scratch.length === 1;
    const canSaveAs = one && isTauriRuntime();
    const answer = await askUser({
      title: one ? `Close ${scratch[0].name}?` : `Close ${scratch.length} scratch files?`,
      message: one
        ? 'This is a scratch file. It is not saved anywhere, so what you typed will be lost.'
        : 'Scratch files are not saved anywhere, so what you typed will be lost. To keep one, cancel and press Ctrl+S in it.',
      buttons: canSaveAs
        ? [
            { id: 'cancel', label: 'Cancel' },
            { id: 'discard', label: 'Close Anyway', kind: 'danger' },
            { id: 'save', label: 'Save As…', kind: 'primary' },
          ]
        : [
            { id: 'cancel', label: 'Cancel', kind: 'primary' },
            { id: 'discard', label: 'Close Anyway', kind: 'danger' },
          ],
    });
    if (answer === 'save') return saveScratchAs(scratch[0]);
    return answer === 'discard';
  }

  const one = files.length === 1;
  const names = files.slice(0, 4).map((t) => t.name).join(', ') + (files.length > 4 ? ` and ${files.length - 4} more` : '');
  const answer = await askUser({
    title: one ? `Save changes to ${files[0].name}?` : `Save changes to ${files.length} files?`,
    message:
      (one ? '' : `${names}. `) +
      "Your changes will be lost if you don't save them." +
      (scratch.length ? ' Scratch files are not kept either way.' : ''),
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'discard', label: "Don't Save", kind: 'danger' },
      { id: 'save', label: one ? 'Save' : 'Save All', kind: 'primary' },
    ],
  });
  if (answer === 'discard') return true;
  if (answer !== 'save') return false;
  for (const tab of files) {
    if (!(await saveTab(tab, { quiet: true })) || isUnsaved(tab)) return false;
  }
  return true;
}

/** Close tabs the way a person asks for it: unsaved work gets a say first. */
async function requestCloseTabs(ids: string[]) {
  const closing = tabs.value.filter((t) => ids.includes(t.id));
  if (!closing.length || !(await settleUnsavedWork(closing))) return;
  for (const tab of closing) closeTab(tab.id);
}

function warnBeforeBrowserUnload(ev: BeforeUnloadEvent) {
  if (unsavedTabCount.value > 0 || studioHasUnsavedChanges.value) ev.preventDefault();
}

/** Save every real file with unsaved changes (used before restarting for an update). */
async function saveAllTabs() {
  let saved = 0;
  let failed = 0;
  for (const tab of tabs.value) {
    if (!isUnsaved(tab) || isScratch(tab)) continue;
    if (await saveTab(tab, { quiet: true })) saved++;
    else failed++;
  }
  const scratchLeft = tabs.value.filter((t) => isUnsaved(t) && isScratch(t)).length;
  const scratchNote = scratchLeft
    ? ` ${scratchLeft === 1 ? 'One scratch file is' : `${scratchLeft} scratch files are`} not saved anywhere yet.`
    : '';
  if (failed) showToast(`Could not save ${failed} ${failed === 1 ? 'file' : 'files'}.${scratchNote}`, 'error');
  else if (saved) showToast(`Saved ${saved} ${saved === 1 ? 'file' : 'files'}.${scratchNote}`);
  else if (scratchNote) showToast(scratchNote.trim());
}

/** A scratch file has no place on disk yet: ask where it should go, then it becomes a real file. */
async function saveScratchAs(tab: OpenTab): Promise<boolean> {
  if (!isTauriRuntime()) {
    showToast('Saving a scratch file needs the Scout IDE desktop app.');
    return false;
  }
  let target: string | null;
  try {
    target = await backend.pickSavePath(tab.name, workspaceRoot.value);
  } catch (err) {
    showToast(`Could not open the save window. ${friendlyError(err)}`);
    return false;
  }
  if (!target) return false;
  const text = tab.content;
  try {
    const other = tabs.value.find(t => t !== tab && t.kind === 'code' && samePath(t.path, target!));
    if (other && isUnsaved(other)) {
      showToast('This file already has unsaved changes in another tab. Save those changes first.', 'error');
      return false;
    }
    await backend.saveFile(target, text, await backend.readOptional(target));
  } catch (err) {
    showToast(`Could not save to ${target}. ${friendlyError(err)}`);
    return false;
  }
  // The file may already be open in another tab: this tab takes its place.
  for (const other of tabs.value.filter((t) => t !== tab && t.kind === 'code' && samePath(t.path, target!))) {
    closeTab(other.id);
  }
  const oldId = tab.id;
  tab.id = target;
  tab.path = target;
  tab.name = target.split(/[\\/]/).pop() || target;
  tab.savedContent = text;
  tab.eol = '\n';
  if (activeTabId.value === oldId) activeTabId.value = target;
  if (splitTabId.value === oldId) splitTabId.value = target;
  await refreshWorkspace();
  showToast(`Saved ${tab.name}.`);
  return true;
}

/**
 * Save one tab. Returns true when the file on disk now matches what was in the editor when
 * the save started. Text typed while the save is running stays marked unsaved.
 */
async function saveTab(tab: OpenTab | null | undefined, opts: { quiet?: boolean } = {}): Promise<boolean> {
  if (!tab || tab.kind !== 'code') return false;
  if (isScratch(tab)) return saveScratchAs(tab);
  if (liveStatus.value?.path===tab.path) {
    showToast('Detach the live debugger before saving the attached script.', 'error');
    return false;
  }

  let text = tab.content;
  if (prefs.formatOnSave) {
    try {
      const formatted = await backend.formatDocument(tab.path, text, 4);
      // Only tidy up if nothing was typed while it ran.
      if (tab.content === text && formatted !== text) {
        tab.content = formatted;
        text = formatted;
      }
    } catch {
      // Could not tidy: save it as typed.
    }
  }

  let expected: string | null = null;
  // Has something else changed the file since it was opened? (Git, another editor, server tools.)
  // Only the desktop app can read the disk; in a browser there is nothing to compare with.
  if (isTauriRuntime()) {
    try {
      expected = await backend.readOptional(tab.path);
      if (expected === null) {
        const answer = await askUser({ title: 'File removed', message: `${tab.name} is missing. Recreate it?`,
          buttons: [{id:'cancel',label:'Cancel'}, {id:'create',label:'Recreate',kind:'primary'}] });
        if (answer !== 'create') return false;
      }
      const disk = expected === null ? tab.savedContent : splitEol(expected).text;
      if (disk !== tab.savedContent && disk !== text) {
        const answer = await askUser({
          title: `${tab.name} changed on disk`,
          message:
            'Something else changed this file after you opened it, such as Git, another editor or your server tools. Saving now replaces those changes with yours.',
          buttons: [
            { id: 'cancel', label: 'Cancel' },
            { id: 'disk', label: 'Load New Version', kind: 'danger' },
            { id: 'mine', label: 'Save Mine', kind: 'primary' },
          ],
        });
        if (answer === 'disk') {
          tab.content = disk;
          tab.savedContent = disk;
          return false;
        }
        if (answer !== 'mine') return false;
      }
    } catch (error) {
      showToast(friendlyError(error), 'error');
      return false;
    }
  }

  try {
    await backend.saveFile(tab.path, withEol(tab, text), expected);
    tab.savedContent = text;
    plugins.saved({ ...tab, content: text });
    nuiReloadNonce.value++;
    // Live 2-way sync: keep Studio's Map & Interface synced when hand-editing files in the bound resource
    if (resourcePath.value) {
      const rPrefix = resourcePath.value.replace(/\\/g, '/').toLowerCase() + '/';
      const tNorm = tab.path.replace(/\\/g, '/').toLowerCase();
      if (tNorm.startsWith(rPrefix)) {
        if (isGeneratedFile(tab.path)) studioDiskRevision.value++;
        if (tNorm.endsWith('.html')) {
          boundResourceHtml.value = text;
          boundResourceHtmlPath.value = tab.path;
        } else if (tNorm.endsWith('.lua') && !isGeneratedFile(tab.path) && !studioHasUnsavedChanges.value) {
          const kept = mapFeatures.value.filter(
            (f) => f.source?.filePath.replace(/\\/g, '/').toLowerCase() !== tNorm
          );
          const fresh = parseStudioLua(text, tab.path, tab.name);
          mapFeatures.value = [...kept, ...fresh];
          void refreshStudioLogicFromDisk();
          markStudioClean();
        }
      }
    }
  } catch (err) {
    showToast(`Could not save ${tab.name}. ${friendlyError(err)}`);
    return false;
  }

  // Live Reload: any file of a script except docs, SQL and Scout's own .scout/ files.
  const savedPath = tab.path.replace(/\\/g, '/').toLowerCase();
  const liveReloadFile =
    !savedPath.includes('/.scout/') && !/\.(sql|md|txt)$/.test(savedPath);
  if (autoHmrOnSave.value && liveReloadFile) {
    try {
      // A single-script folder linked to a test server: the server is told where the script is.
      const linkedServer = workspaceKind.value === 'resource' ? effectiveServerRoot.value : null;
      const job = await backend.triggerHmrForFile(tab.path, text, [], linkedServer);
      if (job) {
        if (job.kind === 'rejected' || job.outcome === 'failed' || job.outcome === 'dropped') {
          const reason = job.error || `Could not reload ${job.resource}.`;
          showToast(`${reason} Your file is saved.`, 'error');
        } else if (!opts.quiet) {
          showToast(
            job.outcome === 'queued'
              ? `Saved. ${job.resource} reloads when your server connects.`
              : `Saved. ${job.resource} is reloading in game.`
          );
        }
        await pollHmrState();
        return true;
      }
    } catch (err) {
      // The file is saved; Live Reload not reaching the server is not a save failure.
      showToast(`Could not reload ${tab.name} in game. ${friendlyError(err)} Your file is saved.`, 'error');
      return true;
    }
  }
  if (!opts.quiet) showToast(`Saved ${tab.name}.`);
  return true;
}

async function saveActiveTab() {
  if (activeTab.value?.kind === 'studio') {
    await saveStudioResource();
    return;
  }
  await saveTab(activeTab.value);
}

// ---------- Tier 4 Lua 5.4 Simulator & FXServer Controls ----------
// Which page of Git & Release is showing. Lives here so Settings can deep-link straight to "Connect GitHub".
const gitView = ref<GitView>('git');
const releaseTarget = ref<string|null>(null)
const releaseChanges = shallowRef<string[]>([])
const releaseDirty = computed(()=>[
  ...tabs.value.filter(isUnsaved).map(t=>t.path),
  ...(resourcePath.value && studioHasUnsavedChanges.value ? [resourcePath.value] : [])
])
function openGitSetup(view: GitView = 'setup') {
  gitView.value = view === 'scripts' ? 'scripts' : 'setup';
  openGitReleaseTab();
}

// "Set Up Its Own Repository" on the Ship screen: open that script as its own workspace, on GitHub setup.
async function openScriptAsGitWorkspace(path: string) {
  await openWorkspace(path);
  if (workspaceRoot.value === path) openGitSetup('setup');
}

async function openShip() {
  if (activeTab.value?.kind === 'studio' && !resourcePath.value) {
    // A draft has no package path. Review its first save before choosing a target.
    if (!await saveStudioResource() || !resourcePath.value) return
  }
  gitView.value = 'release'
  openGitReleaseTab()
}

function openGitReleaseTab() {
  if(activeTab.value?.kind!=='git'){
    releaseTarget.value=activeTab.value?.kind==='studio'?resourcePath.value:activeFileResource.value?.path??null
  }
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

async function simulateCustomSnippet(payload: { name: string; content: string }) {
  simulating.value = true;
  bottomPanelOpen.value = true;
  bottomTab.value = 'simulator';
  try {
    simResult.value = await backend.simulateLua(payload.name, payload.content);
    showToast(
      simResult.value.ok
        ? `${payload.name} ran with no errors.`
        : `${payload.name} stopped on a Lua error. See the Simulator panel.`
    );
  } catch (err) {
    showToast(`Could not run ${payload.name} in the simulator. ${friendlyError(err)}`);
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
    showToast(`Opened the listener for ${token} in ${target.resource}, line ${target.line}.`);
    return;
  }
  const anyEvent = events.find((e) => e.name === token);
  if (anyEvent) {
    await openFileByPath(anyEvent.file_path, anyEvent.line);
    showToast(`Opened ${token} in ${anyEvent.resource}, line ${anyEvent.line}.`);
    return;
  }

  // 2. RedM exports['resource-name'] jump -> open that resource's fxmanifest.lua
  const matchingRes = (analysis.value?.resources ?? []).find(
    (r) => r.name.toLowerCase() === token.toLowerCase()
  );
  if (matchingRes) {
    const sep = matchingRes.path.includes('\\') ? '\\' : '/';
    await openFileByPath(`${matchingRes.path}${sep}fxmanifest.lua`, 1);
    showToast(`Opened the manifest of ${matchingRes.name}.`);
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
      showToast(`Went to ${ident} on line ${idx + 1}.`);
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
      showToast(`Went to the function ${cleanIdent} on line ${localIdx + 1}.`);
      return;
    }

    const indexed=analysis.value?.symbols?.find(s=>s.kind==='function' && (s.name===token || s.name.split(/[.:]/).pop()===cleanIdent));
    if (indexed) {
      await openFileByPath(indexed.file_path,indexed.line);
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
          showToast(`Opened ${cleanIdent} in ${hits[0].file_name}, line ${hits[0].line}.`);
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
      showToast(`Found ${token} in RedLookup.`);
      return;
    }
  } catch {
    // ignore
  }
  showToast(`No definition found for ${token}.`);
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
  showToast('Open your server folder first.');
}

async function restartResourceFromGraph(resourceName: string) {
  try {
    await backend.sendFxServerCmd(`ensure ${resourceName}`);
    showToast(`Asked the server to restart ${resourceName}.`);
  } catch (err) {
    showToast(`Could not restart ${resourceName}. ${friendlyError(err)}`);
  }
}

// The last Live Reload line already looked at, so each reload problem pops up once.
let lastSeenHmrLine = '';
async function pollHmrState() {
  const [st, logs] = await Promise.all([backend.getHmrStatus(), backend.getHmrLogs()]);
  hmrStatus.value = st;
  const key = (l: HmrLogLine) => `${l.timestamp}|${l.source}|${l.message}`;
  if (lastSeenHmrLine) {
    let i = logs.length - 1;
    while (i >= 0 && key(logs[i]) !== lastSeenHmrLine) i--;
    // A reload that went wrong after the "Saved" toast (a broken file, a script that would not
    // start) gets its own error toast, so it is not missed in the console.
    const fresh = i >= 0 ? logs.slice(i + 1) : [];
    const problem = fresh.find(
      (l) => l.level === 'error' && l.source !== 'fxserver' && /^(Reloaded|Could not)\b/.test(l.message)
    );
    if (problem) showToast(problem.message, 'error');
  }
  if (logs.length) lastSeenHmrLine = key(logs[logs.length - 1]);
  hmrLogs.value = logs;
  recordTraces(logs,effectiveServerRoot.value||workspaceRoot.value||'')
}

async function installScoutHmr() {
  const serverRoot = effectiveServerRoot.value;
  if (workspaceKind.value === 'resource' && !serverRoot) {
    showToast('Link a test server first (in the folder menu) to use Live Reload for this script.');
    wsMenuOpen.value = true;
    return;
  }
  if (!serverRoot) {
    showToast('Open your server folder first.');
    return;
  }
  try {
    const msg = await backend.installScoutHmr(serverRoot);
    showToast(msg);
    bottomTab.value = 'hmr';
    await Promise.all([refreshWorkspace(), pollHmrState()]);
  } catch (err) {
    showToast(`Could not set up Live Reload. ${friendlyError(err)}`);
  }
}

async function toggleFxServer() {
  const serverRoot = effectiveServerRoot.value;
  if (workspaceKind.value === 'resource' && !serverRoot) {
    showToast('Link a test server first (in the folder menu) to start the server for this script.');
    wsMenuOpen.value = true;
    return;
  }
  if (!serverRoot) {
    showToast('Open your server folder first.');
    return;
  }
  bottomTab.value = 'hmr';
  const stopping = Boolean(hmrStatus.value?.fxserver_running);
  try {
    if (stopping) {
      await backend.stopFxServer();
      showToast('Server stopped.');
    } else {
      const answer = await backend.startFxServer(serverRoot);
      showToast(
        /already running/i.test(answer)
          ? 'The server is already running.'
          : 'Server started. Its output is in the Server Console.'
      );
    }
    await pollHmrState();
  } catch (err) {
    showToast(`Could not ${stopping ? 'stop' : 'start'} the server. ${friendlyError(err)}`);
  }
}

async function launchRedmClient() {
  bottomTab.value = 'hmr';
  try {
    // RedM can stop for good on an early loading step, or sit at a menu after the server it
    // was on stopped. Offer a fresh start instead of saying "already open" about either.
    const redm = await backend.redmState();
    const frozen = redm.open && redm.frozen_for_secs != null;
    const lost = redm.open && !frozen && redm.left_server && hmrStatus.value?.fxserver_running;
    if (frozen || lost) {
      const minutes = Math.max(1, Math.floor((redm.frozen_for_secs ?? 0) / 60));
      const answer = await askUser({
        title: frozen ? 'RedM looks frozen' : 'RedM lost your server',
        message: frozen
          ? `RedM has not loaded anything for ${minutes} ${minutes === 1 ? 'minute' : 'minutes'} and has not joined a server. Restart it? Scout IDE closes RedM and opens it again on your server.`
          : 'RedM was on your server, then the connection dropped. Restart it? Scout IDE closes RedM and opens it again, and it joins your server once loaded.',
        buttons: [
          { id: 'restart', label: 'Restart RedM', kind: 'primary' },
          { id: 'cancel', label: frozen ? 'Keep Waiting' : 'Not Now', kind: 'plain' },
        ],
      });
      if (answer !== 'restart') return;
      showToast('Restarting RedM…');
      showToast(await backend.restartRedm());
    } else {
      showToast(await backend.launchRedm());
    }
    await pollHmrState();
  } catch (err) {
    showToast(`Could not launch RedM. ${friendlyError(err)}`);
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
    const raw = friendlyError(err);
    // Commands can only be sent to a server that was started from here.
    const msg = /not running/i.test(raw) ? 'The server is not running. Press Start Server first.' : raw;
    hmrLogs.value = [
      ...hmrLogs.value,
      { timestamp: new Date().toLocaleTimeString(), level: 'warn', source: 'scout', message: msg } as HmrLogLine,
    ];
    showToast(`Could not send the command. ${msg}`);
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

/** The most matches a search in the folder brings back. */
const SEARCH_HIT_LIMIT = 180;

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
        SEARCH_HIT_LIMIT,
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

/** The last Replace All on disk, kept so it can be undone in one click. */
const lastReplace = ref<{ ids: string[]; files: number; query: string } | null>(null);
const replacing = ref(false);

async function undoLastReplace() {
  const last = lastReplace.value;
  if (!last) return;
  try {
    const { restored, failed } = await backend.revertCheckpoints(last.ids);
    lastReplace.value = failed.length ? { ...last, ids: failed.map(([id]) => id), files: failed.length } : null;
    await reloadTabsFromDisk(restored, 'Undoing the replace');
    if (failed.length) showToast(`Restored ${restored.length} files. ${failed.length} still pending. ${failed[0][1]}`, 'error');
    else showToast(`Restored ${restored.length} files.`);
    await runGlobalSearch();
  } catch (err) {
    showToast(`Could not undo the replace. ${friendlyError(err)}`);
  }
}

async function runGlobalReplace(targetFilePath?: string) {
  const q = workspaceSearchQuery.value.trim();
  if (!q || replacing.value) return;

  if (workspaceRoot.value) {
    // Replace works on the files on disk, so unsaved typing has to be saved first.
    const unsaved = tabs.value.filter(
      (t) => isUnsaved(t) && !isScratch(t) && (!targetFilePath || samePath(t.path, targetFilePath))
    );
    const fileName = targetFilePath?.split(/[\\/]/).pop();
    const shown = workspaceSearchHits.value.filter((h) => !targetFilePath || samePath(h.file_path, targetFilePath));
    const shownFiles = new Set(shown.map((h) => h.file_path)).size;
    const answer = await askUser({
      title: targetFilePath ? `Replace in ${fileName}?` : 'Replace in all files?',
      message:
        `Every "${q}" becomes "${workspaceReplaceText.value}"` +
        (targetFilePath
          ? ` in ${fileName}.`
          : ` in every matching file in your folder, not only the ${shown.length} ${shown.length === 1 ? 'match' : 'matches'} in ${shownFiles} ${shownFiles === 1 ? 'file' : 'files'} listed.`) +
        ' You can undo it afterwards.' +
        (unsaved.length
          ? ` Your unsaved changes in ${unsaved.length === 1 ? unsaved[0].name : `${unsaved.length} open files`} will be saved first.`
          : ''),
      buttons: [
        { id: 'cancel', label: 'Cancel' },
        { id: 'replace', label: unsaved.length ? 'Save and Replace' : 'Replace', kind: 'primary' },
      ],
    });
    if (answer !== 'replace') return;

    replacing.value = true;
    try {
      for (const tab of unsaved) {
        if (!(await saveTab(tab, { quiet: true }))) return;
      }
      const res = await backend.replaceWorkspaceText(
        workspaceRoot.value,
        q,
        workspaceReplaceText.value,
        workspaceSearchCase.value,
        workspaceSearchRegex.value,
        workspaceSearchGlob.value,
        targetFilePath
      );
      await reloadTabsFromDisk(res.changed_paths, 'Replace');
      lastReplace.value = res.checkpoint_ids.length
        ? { ids: res.checkpoint_ids, files: res.files_changed, query: q }
        : null;
      const done = `Replaced ${res.replacements} ${res.replacements === 1 ? 'match' : 'matches'} in ${res.files_changed} ${res.files_changed === 1 ? 'file' : 'files'}.`;
      if (res.failed.length) {
        const names = res.failed.slice(0, 5).map((f) => f.path.split(/[\\/]/).pop()).join(', ');
        showToast(
          `${done} ${res.failed.length === 1 ? 'One file' : `${res.failed.length} files`} could not be changed and ${res.failed.length === 1 ? 'was' : 'were'} left as ${res.failed.length === 1 ? 'it was' : 'they were'}: ${names}${res.failed.length > 5 ? ' and more' : ''}. ${res.failed[0].reason}`,
          'error'
        );
      } else if (!res.files_changed) {
        showToast('Nothing to replace.');
      } else {
        showToast(done);
      }
      await runGlobalSearch();
    } catch (err) {
      showToast(`Could not replace. ${friendlyError(err)}`);
    } finally {
      replacing.value = false;
    }
    return;
  }

  // Open-buffer multi-tab replace when working in playground mode
  const re = buildSearchRegex(q);
  if (!re) {
    showToast('That search pattern is not valid. Check the brackets and backslashes.');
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
  showToast(
    `Replaced ${totalCount} ${totalCount === 1 ? 'match' : 'matches'} in ${filesCount} open ${filesCount === 1 ? 'file' : 'files'}. Press Ctrl+Z in a file to undo.`
  );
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
      sidebarWidth.value = Math.min(480, Math.max(200, origLeft + (mirrorLayout.value ? -1 : 1) * (e.clientX - startX)));
    } else if (pane === 'right') {
      rightDockWidth.value = Math.min(520, Math.max(240, origRight - (mirrorLayout.value ? -1 : 1) * (e.clientX - startX)));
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
  showToast('Inserted at your cursor.');
}

function handleSelectSymbol(entry: RedLookupEntry) {
  selectedEntry.value = entry;
  rightDockOpen.value = true;
  rightTab.value = 'inspector';
}

const cmdPaletteOpen = ref(false);
const cmdPaletteMode = ref<'commands' | 'files'>('commands');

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

const { pendingReview, finishReview, commitReview, review } = useReview(
  workspaceRoot,
  tabs,
  async paths => {
    await reloadTabsFromDisk(paths, 'Review');
    for (const path of paths) {
      const tab = tabs.value.find(t => t.kind === 'code' && samePath(t.path, path));
      if (tab) plugins.saved({ ...tab, content: tab.savedContent });
    }
    await refreshWorkspace();
  },
  text => showToast(text, 'error')
);
useWorkspaceWatch(workspaceRoot, async paths => {
  await reloadTabsFromDisk(paths, 'An external change');
  studioDiskRevision.value++;
  await refreshWorkspace();
}, e => showToast('File watcher · ' + friendlyError(e), 'error'));
function showTools(name = 'Symbols') {
  bottomPanelOpen.value = true;
  bottomHeight.value = Math.max(bottomHeight.value, name === 'Plugins' || name === 'Live Debug' ? 320 : 260);
  bottomTab.value = 'tools';
  toolAction.value = { name };
}
const { status: liveStatus, currentLine: liveLine, shortcut: liveShortcut } = useLiveDebugger(
  workspaceRoot, activeTab, breakpoints, tabs, (path, line) => {
    codeViewMode.value = 'editor';
    showTools('Live Debug');
    if (line) void openFileByPath(path, line);
  }
);
const plugins = usePlugins(
  workspaceRoot, activeTab, cursorPos, liveStatus, pluginDiagnostics, review, () => showTools('Plugins'), showToast
);
function toggleBreakpoint(line=cursorPos.value.line) {
  const tab=activeTab.value;
  if (!tab || !tab.path.toLowerCase().endsWith('.lua')) return showToast('Open a Lua file first.');
  const lines=new Set(breakpoints.value[tab.path]);
  if (!lines.delete(line)) {
    if (lines.size >= MAX_BREAKPOINTS) return showToast('A file supports up to 128 breakpoints.');
    lines.add(line);
  }
  breakpoints.value[tab.path]=[...lines].sort((a,b)=>a-b);
  if (liveStatus.value?.id) showTools('Live Debug');
  else if (bottomTab.value!=='tools' || !bottomPanelOpen.value) showTools('Debug');
}
const layoutColumns=computed(()=>{
  const explorer=leftSidebarOpen.value ? sidebarWidth.value+railWidth.value-44 : railWidth.value;
  const side=`${explorer}px`;
  const dock=`${rightDockOpen.value ? rightDockWidth.value : 0}px`;
  const left=leftSidebarOpen.value?'4px':'0px';
  const right=rightDockOpen.value?'4px':'0px';
  return (mirrorLayout.value ? [dock,right,'minmax(0,1fr)',left,side] : [side,left,'minmax(0,1fr)',right,dock]).join(' ');
});
function preset(mode:string) {
  leftSidebarOpen.value=mode!=='Compact';
  rightDockOpen.value=mode==='Scout';
  bottomPanelOpen.value=mode==='Debug';
  if (mode==='Debug') showTools('Debug');
  if (mode==='Scout') rightTab.value='agent';
}
const ideCommands = computed<IdeCommand[]>(() => [
  ...plugins.commands.value,
  ...['Symbols','History','Activity','Debug','Live Debug','References','Rename','Terminal','Plugins'].map(name=>({
    id:'tools-'+name,category:'Workspace',label:name==='References'?'Find Lua References':name==='Rename'?'Rename Lua Symbol':name==='Terminal'?'Open or Restart Terminal':'Show '+name,run:()=>showTools(name),
  })),
  ...['Compact','Code','Debug','Scout'].map(name=>({id:'layout-'+name,category:'View',label:name+' Layout',run:()=>preset(name)})),
  {id:'mirror',category:'View',label:'Swap Side Panels',run:()=>{mirrorLayout.value=!mirrorLayout.value;}},
  {id:'breakpoint',category:'Editor',label:'Toggle Lua Breakpoint',shortcut:'F9',run:toggleBreakpoint},
  { id: 'format', category: 'Editor', label: 'Tidy Code', shortcut: getShortcutKeys('format'), run: () => formatActiveTab() },
  {
    id: 'toggle-format-save',
    category: 'Editor',
    label: prefs.formatOnSave ? 'Turn Off Tidy Code on Save' : 'Turn On Tidy Code on Save',
    run: () => {
      prefs.formatOnSave = !prefs.formatOnSave;
      showToast(`Tidy code on save is ${prefs.formatOnSave ? 'on' : 'off'}.`);
    },
  },
  { id: 'fim', category: 'Scout', label: 'Suggest Next Lines', shortcut: 'Alt+\\', run: () => triggerInlineFim() },
  {
    id: 'open-agent',
    category: 'Scout',
    label: 'Open Scout',
    run: () => {
      rightDockOpen.value = true;
      rightTab.value = 'agent';
    },
  },
  { id: 'sim', category: 'RedM', label: 'Run in Simulator', shortcut: getShortcutKeys('simulate'), run: () => runSimulator() },
  { id: 'world-map', category: 'RedM', label: 'Resource Studio: Map & Zones', shortcut: getShortcutKeys('worldMap'), run: () => openWorldMapTab() },
  { id: 'redlookup', category: 'RedLookup', label: 'Search RedLookup', shortcut: getShortcutKeys('redlookup'), run: () => (paletteOpen.value = true) },
  { id: 'new-res', category: 'RedM', label: 'New Resource…', run: () => (wizardOpen.value = true) },
  { id: 'nui', category: 'RedM', label: 'Resource Studio: Interface', shortcut: getShortcutKeys('nuiStudio'), run: () => openNuiPreviewTab() },
  { id: 'flow-studio', category: 'RedM', label: 'Resource Studio: Logic', shortcut: getShortcutKeys('flowStudio'), run: () => openFlowStudioTab() },
  { id: 'global-replace', category: 'Editor', label: 'Replace in All Files', shortcut: getShortcutKeys('globalReplace'), run: () => { leftSidebarOpen.value = true; leftView.value = 'search'; showReplaceRow.value = true; } },
  { id: 'shortcuts', category: 'Settings', label: 'Edit Keyboard Shortcuts', run: () => openSettingsTab('shortcuts') },
  { id: 'scratch', category: 'File', label: 'New Scratch File', run: () => openUntitledLuaTab() },
  { id: 'open-folder', category: 'File', label: 'Open Server or Script Folder…', shortcut: getShortcutKeys('openFolder'), run: () => pickWorkspace() },
  ...(workspaceRoot.value
    ? [{ id: 'close-folder', category: 'File', label: 'Close Folder', run: () => closeWorkspace() }]
    : []),
  ...(analysis.value?.parent_server_root
    ? [
        {
          id: 'switch-parent-server',
          category: 'File',
          label: `Switch to Parent Server (${friendlyWorkspaceName(analysis.value.parent_server_root)})`,
          run: () => openWorkspace(analysis.value!.parent_server_root!),
        },
      ]
    : []),
  ...recentWorkspaces.value.slice(0, 6).map((w) => ({
    id: `recent-${w.path}`,
    category: 'Recent',
    label: `Open ${w.name} (${w.kind === 'server' ? 'Server' : w.kind === 'resource' ? 'Script' : 'Folder'})`,
    run: () => openWorkspace(w.path),
  })),
  {
    id: 'hmr-install',
    category: 'Live Reload',
    label: hmrInstalled.value ? 'Add the Live Reload Helper Again' : 'Set Up Live Reload',
    run: () => installScoutHmr(),
  },
  {
    id: 'fx-toggle',
    category: 'Server',
    label: hmrStatus.value?.fxserver_running ? 'Stop Server' : 'Start Server',
    run: () => toggleFxServer(),
  },
  {
    id: 'launch-redm',
    category: 'Server',
    label: 'Launch RedM',
    run: () => launchRedmClient(),
  },
  {
    id: 'hmr-auto',
    category: 'Live Reload',
    label: autoHmrOnSave.value ? 'Pause Live Reload on Save' : 'Turn On Live Reload on Save',
    run: () => {
      autoHmrOnSave.value = !autoHmrOnSave.value;
      showToast(`Live Reload on save is ${autoHmrOnSave.value ? 'on' : 'paused'}.`);
    },
  },
  {
    id: 'luals',
    category: 'RedLookup',
    label: 'Create Definitions File for Native Autocomplete',
    run: async () => {
      if (!workspaceRoot.value) {
        showToast('Open your server folder first.');
        return;
      }
      try {
        await backend.generateLuaLsDefs(workspaceRoot.value);
        showToast('Definitions file created in your server folder.');
      } catch (err) {
        showToast(`Could not create the definitions file. ${friendlyError(err)}`);
      }
    },
  },
  {
    id: 'theme',
    category: 'View',
    label: prefs.theme === 'dark' ? 'Switch to the Light Theme' : 'Switch to the Dark Theme',
    run: () => {
      prefs.theme = prefs.theme === 'dark' ? 'light' : 'dark';
    },
  },
  {
    id: 'wrap',
    category: 'View',
    label: wordWrap.value ? 'Turn Off Word Wrap' : 'Turn On Word Wrap',
    run: () => {
      wordWrap.value = !wordWrap.value;
    },
  },
  { id: 'diff', category: 'Editor', label: 'Show Changes in This File', shortcut: getShortcutKeys('visualDiff'), run: () => { if (activeTab.value?.kind === 'code') codeViewMode.value = codeViewMode.value === 'diff' ? 'editor' : 'diff'; } },
  { id: 'outline', category: 'Editor', label: 'Go to Function in This File', shortcut: getShortcutKeys('symbolOutline'), run: () => { if (activeTab.value?.kind === 'code') toggleOutlineMenu(); } },
  { id: 'split', category: 'Editor', label: splitTabId.value ? 'Close Split Editor' : 'Split Editor', shortcut: getShortcutKeys('splitEditor'), run: () => toggleSplitEditor() },
  { id: 'nui-split', category: 'RedM', label: 'Preview This Interface Side by Side', run: () => openNuiSplitSideBySide() },
  { id: 'zen', category: 'View', label: isZenMode.value ? 'Exit Focus Mode' : 'Enter Focus Mode', shortcut: getShortcutKeys('zenMode'), run: () => toggleZenMode() },
  { id: 'toggle-left', category: 'View', label: 'Show or Hide the Side Panel', shortcut: getShortcutKeys('toggleSidebar'), run: toggleSidePanel },
  { id: 'toggle-bottom', category: 'View', label: 'Show or Hide the Bottom Panel', shortcut: getShortcutKeys('toggleConsole'), run: () => (bottomPanelOpen.value = !bottomPanelOpen.value) },
  { id: 'settings-ai', category: 'Settings', label: 'Open Settings', shortcut: getShortcutKeys('openSettings'), run: () => openSettingsTab() },
  { id: 'settings-models', category: 'Settings', label: 'Set Up Models for Scout', run: () => openSettingsTab('ai') },
  { id: 'git-setup', category: 'Settings', label: 'Connect GitHub', run: () => openGitSetup() },
  { id: 'check-updates', category: 'Settings', label: 'Check for Updates', run: () => { openSettingsTab('updates'); checkForAppUpdate(); } },
]);

function onGlobalKeydown(ev: KeyboardEvent) {
  if (pendingReview.value || studioPreview.value || confirmState.open) return;
  if (liveShortcut(ev)) return;
  if (ev.key === 'F9' && !ev.repeat && !ev.altKey && !ev.ctrlKey && !ev.shiftKey && !ev.metaKey && !cmdPaletteOpen.value && !paletteOpen.value) {
    ev.preventDefault();
    toggleBreakpoint();
    return;
  }
  if (matchesShortcut(ev, 'openFolder')) {
    ev.preventDefault();
    pickWorkspace();
  } else if (matchesShortcut(ev, 'openSettings')) {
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
    toggleSidePanel();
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
const wsTriggerRef = ref<HTMLButtonElement | null>(null);
const wsMenuRef = ref<HTMLElement | null>(null);

function toggleWsMenu() {
  if (wsMenuOpen.value) {
    closeWsMenu();
    return;
  }
  wsMenuOpen.value = true;
  nextTick(() => wsMenuRef.value?.querySelector<HTMLElement>('[role="menuitem"]')?.focus());
}

/** Close the folder menu and hand the keyboard back to the button that opened it. */
function closeWsMenu(returnFocus = true) {
  if (!wsMenuOpen.value) return;
  wsMenuOpen.value = false;
  if (returnFocus) wsTriggerRef.value?.focus();
}

/** After a row is removed from the folder menu, keep the keyboard inside the menu. */
function refocusWsMenu() {
  nextTick(() => {
    const menu = wsMenuRef.value;
    if (menu && !menu.contains(document.activeElement)) {
      menu.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
    }
  });
}

function onWsMenuKeydown(ev: KeyboardEvent) {
  if (!wsMenuOpen.value) return;
  if (ev.key === 'Escape') {
    ev.preventDefault();
    ev.stopPropagation();
    closeWsMenu();
    return;
  }
  if (ev.key === 'Tab') {
    closeWsMenu(false);
    return;
  }
  const items = Array.from(wsMenuRef.value?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
  if (!items.length) return;
  const at = items.indexOf(document.activeElement as HTMLElement);
  let next = -1;
  if (ev.key === 'ArrowDown') next = (at + 1) % items.length;
  else if (ev.key === 'ArrowUp') next = (at - 1 + items.length) % items.length;
  else if (ev.key === 'Home') next = 0;
  else if (ev.key === 'End') next = items.length - 1;
  if (next === -1) return;
  ev.preventDefault();
  items[next].focus();
}

// ---------- Keyboard access to the tab strip ----------
function tabA11yName(tab: OpenTab): string {
  return isUnsaved(tab) ? `${tab.name}, unsaved changes` : tab.name;
}

function tabElement(id: string): HTMLElement | null {
  const all = Array.from(document.querySelectorAll<HTMLElement>('.tab-strip [role="tab"]'));
  return all.find((el) => el.dataset.tabId === id) ?? null;
}

function onTabClick(ev: MouseEvent, tab: OpenTab) {
  activeTabId.value = tab.id;
  // A mouse click hands the keyboard to what the tab shows, as it always did: the editor takes
  // it when nothing else has focus. Keyboard users stay on the tab strip (see onTabKeydown).
  (ev.currentTarget as HTMLElement | null)?.blur();
}

/**
 * Left, Right, Home and End move along the tabs. Enter or Space shows the tab that has focus.
 * Delete or Ctrl+W closes it.
 */
function onTabKeydown(ev: KeyboardEvent, tab: OpenTab) {
  if (ev.target !== ev.currentTarget) return; // a key pressed on the close button inside the tab
  const list = tabs.value;
  const idx = list.findIndex((t) => t.id === tab.id);
  if (idx === -1) return;
  const plain = !ev.ctrlKey && !ev.metaKey && !ev.altKey && !ev.shiftKey;

  let next = -1;
  if (plain && ev.key === 'ArrowRight') next = (idx + 1) % list.length;
  else if (plain && ev.key === 'ArrowLeft') next = (idx - 1 + list.length) % list.length;
  else if (plain && ev.key === 'Home') next = 0;
  else if (plain && ev.key === 'End') next = list.length - 1;
  if (next !== -1) {
    ev.preventDefault();
    tabElement(list[next].id)?.focus();
    return;
  }

  if (plain && (ev.key === 'Enter' || ev.key === ' ')) {
    ev.preventDefault();
    activeTabId.value = tab.id;
    return;
  }

  const closeKey =
    (plain && ev.key === 'Delete') ||
    ((ev.ctrlKey || ev.metaKey) && !ev.altKey && !ev.shiftKey && ev.key.toLowerCase() === 'w');
  if (!closeKey) return;
  ev.preventDefault();
  void requestCloseTabs([tab.id]).then(() => {
    // The closed tab took the focus with it: put it on the tab that is showing now.
    if (!tabs.value.some((t) => t.id === tab.id)) nextTick(() => tabElement(activeTabId.value)?.focus());
  });
}

/** Left and Right move between the tabs of a small tab row and switch to the one landed on. */
function onTabRowKeydown(ev: KeyboardEvent) {
  if (ev.key !== 'ArrowRight' && ev.key !== 'ArrowLeft') return;
  if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.shiftKey) return;
  const row = Array.from((ev.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('[role="tab"]'));
  const at = row.indexOf(document.activeElement as HTMLElement);
  if (at === -1) return;
  ev.preventDefault();
  const next = row[(at + (ev.key === 'ArrowRight' ? 1 : -1) + row.length) % row.length];
  next.focus();
  next.click();
}

/** Who wrote a line in the Server Console, in plain words. */
function logSourceLabel(source: string): string {
  const labels: Record<string, string> = {
    fxserver: 'Server',
    server: 'Server',
    client: 'Client',
    'scout-hmr': 'Live Reload',
    ide: 'Scout IDE',
    scout: 'Scout IDE',
    you: 'You',
  };
  return labels[source] ?? source;
}

function severityLabel(severity: Diagnostic['severity']): string {
  return severity === 'error' ? 'Error' : severity === 'warning' ? 'Warning' : 'Tip';
}
const booting = ref(true);
const bootMessage = ref('Starting Scout IDE…');

let hmrPollInterval: number | null = null;
let unlistenRedlookup: UnlistenFn | null = null;
let unlistenOpenFolder: UnlistenFn | null = null;
let unlistenDragDrop: UnlistenFn | null = null;
let unlistenCloseRequested: UnlistenFn | null = null;
const osDragHover = ref(false);
const recovery = useRecovery(tabs, activeTabId, splitTabId, workspaceRoot, breakpoints, text => showToast(text, text.startsWith('Recovered') ? 'info' : 'error'));
const LAYOUT_STORAGE_KEY = 'scout_ide_layout_v1';
useScriptLayout(() => activeFileResource.value?.path, {
  sidebarWidth, rightDockWidth, bottomHeight, mirror: mirrorLayout,
  left:leftSidebarOpen, right:rightDockOpen, bottom:codePanel, rightTab, bottomTab,
});
const agentOpened = ref(false);
watch(() => rightDockOpen.value && rightTab.value === 'agent', visible => {
  if (visible) agentOpened.value = true
}, { flush: 'post' });


function saveLayoutState() {
  try {
    localStorage.setItem(
      LAYOUT_STORAGE_KEY,
      JSON.stringify({
        sidebarWidth: sidebarWidth.value,
        rightDockWidth: rightDockWidth.value,
        bottomHeight: bottomHeight.value,
        lastWorkspace: workspaceRoot.value,
        mirror: mirrorLayout.value,
        panels:savedPanelsBeforeStudio
          ? [savedPanelsBeforeStudio.left,savedPanelsBeforeStudio.right,savedPanelsBeforeStudio.bottom]
          : [leftSidebarOpen.value,rightDockOpen.value,codePanel.value],
      })
    );
  } catch {
    // ignore
  }
}

watch([sidebarWidth, rightDockWidth, bottomHeight, workspaceRoot,mirrorLayout,leftSidebarOpen,rightDockOpen,bottomPanelOpen], () => {
  saveLayoutState();
});

onMounted(async () => {
  startAppUpdateChecks();

  // Never lose unsaved work to the close button, Alt+F4, or a browser reload.
  if (isTauriRuntime()) {
    try {
      unlistenCloseRequested = await getCurrentWindow().onCloseRequested(async (event) => {
        if (!(await settleBeforeExit())) event.preventDefault();
      });
    } catch {
      // Without the listener the window still closes normally.
    }
  } else {
    window.addEventListener('beforeunload', warnBeforeBrowserUnload);
  }
  // Installing an update restarts the app: unsaved work gets the same question first.
  setBeforeAppUpdateInstall(settleBeforeExit);
  window.addEventListener('focus', onWindowFocus);

  window.addEventListener('keydown', onGlobalKeydown);
  window.addEventListener('click', onGlobalClick);
  if (window.innerWidth<1120) rightDockOpen.value=false;
  // Restore persisted panel geometry
  try {
    const saved = JSON.parse(localStorage.getItem(LAYOUT_STORAGE_KEY) || 'null');
    if (saved) {
      mirrorLayout.value=saved.mirror===true;
      if (Array.isArray(saved.panels) && saved.panels.length===3 && saved.panels.every((p:unknown)=>typeof p==='boolean')) {
        [leftSidebarOpen.value,rightDockOpen.value,codePanel.value]=saved.panels;
      }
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
      showToast(`RedLookup data is ready (${ev.payload.total.toLocaleString()} entries).`);
    });
    // Scout IDE was started again with a folder (for example from Explorer): open it here.
    unlistenOpenFolder = await listen<string>('scout-open-folder', (ev) => {
      if (ev.payload) void openWorkspace(ev.payload);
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
  bootMessage.value = 'Loading RedLookup data…';
  const [st, servers] = await Promise.all([
    backend.getRedLookupStats().catch(() => null),
    backend.discoverLocalWorkspaces().catch(() => []),
  ]);
  if (st && !stats.value) stats.value = st;
  detectedServers.value = servers;
  // A folder named when Scout IDE was started wins over reopening the last one.
  const launchFolder = await backend.launchFolder().catch(() => null);
  if (launchFolder) {
    await openWorkspace(launchFolder);
  } else if (isTauriRuntime() && prefs.reopenLastWorkspace && !workspaceRoot.value) {
    const last = getLastWorkspacePath();
    if (last) {
      await openWorkspace(last, { silent: true });
    }
  }
  bootMessage.value = st?.total ? `RedLookup data is ready (${st.total.toLocaleString()} entries)` : 'Ready';
  const elapsed = performance.now() - bootStart;
  window.setTimeout(() => (booting.value = false), Math.max(0, 650 - elapsed));
  await recovery.restore(prefs.reopenLastWorkspace).catch(err => showToast(friendlyError(err), 'error'));
  await pollHmrState().catch(() => undefined);
  hmrPollInterval = window.setInterval(() => pollHmrState().catch(() => undefined), 2500);
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKeydown);
  window.removeEventListener('click', onGlobalClick);
  unlistenRedlookup?.();
  unlistenOpenFolder?.();
  unlistenDragDrop?.();
  unlistenCloseRequested?.();
  window.removeEventListener('beforeunload', warnBeforeBrowserUnload);
  window.removeEventListener('focus', onWindowFocus);
  setBeforeAppUpdateInstall(null);
  if (hmrPollInterval) window.clearInterval(hmrPollInterval);
});
</script>

<template>
  <div class="workbench">
    <ChangeReview v-if="studioPreview" preview-only :root="studioPreview.root" source="Studio" :edits="studioPreview.edits" :commit="commitReview" @accept="finishStudioPreview(true)" @done="finishStudioPreview(false)" />
    <ChangeReview v-if="pendingReview" :proof="pendingReview.guard?.proof" :recheck="pendingReview.guard?.recheck" :root="pendingReview.root" :source="pendingReview.source" :edits="pendingReview.edits" :commit="commitReview" @done="finishReview" />
    <!-- Native OS Drag-and-Drop Overlay -->
    <div v-if="osDragHover" class="os-drop-overlay">
      <div class="os-drop-card">
        <FolderOpen :size="28" class="acc-icon" />
        <strong>Drop to open</strong>
        <span>A folder opens as your server folder. A file opens in a tab.</span>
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
        <span class="tb-mascot" data-tauri-drag-region title="Scout IDE by BCC Scripts">
          <Scout
            v-if="prefs.scoutVisibility !== 'hidden'"
            :size="22"
            :mood="prefs.scoutVisibility === 'lively' ? scoutMood : 'idle'"
          />
        </span>

        <div class="ws-anchor" @click.stop @keydown="onWsMenuKeydown">
          <button
            ref="wsTriggerRef"
            class="ws-switch"
            :class="{ open: wsMenuOpen }"
            :title="workspaceRoot ? `Switch folder. Open now: ${workspaceRoot}` : 'Open a server or script folder'"
            aria-haspopup="menu"
            :aria-expanded="wsMenuOpen"
            @click="toggleWsMenu"
          >
            <Server v-if="workspaceKind === 'server'" :size="13" />
            <Package v-else-if="workspaceKind === 'resource'" :size="13" />
            <FolderOpen v-else :size="13" />
            <span class="ws-name">{{ workspaceLabel }}</span>
            <span
              v-if="workspaceKind === 'server' || workspaceKind === 'resource'"
              class="ws-kind-tag"
              :class="workspaceKind"
            >{{ workspaceKind === 'server' ? 'Server' : 'Script' }}</span>
            <ChevronDown :size="12" class="ws-chev" />
          </button>
          <Transition name="pop">
            <div v-if="wsMenuOpen" ref="wsMenuRef" class="ws-menu" role="menu" aria-label="Folder">
              <button class="ws-item primary" role="menuitem" @click="closeWsMenu(); pickWorkspace()">
                <FolderOpen :size="14" />
                <span>Open Folder…</span>
                <span class="ws-kbd">{{ getShortcutKeys('openFolder') }}</span>
              </button>
              <button class="ws-item" role="menuitem" @click="closeWsMenu(); wizardOpen = true">
                <FolderPlus :size="14" />
                <span>New Resource…</span>
              </button>
              <button
                v-if="workspaceKind === 'resource' && analysis?.parent_server_root"
                class="ws-item"
                role="menuitem"
                :title="analysis.parent_server_root"
                @click="closeWsMenu(); openWorkspace(analysis.parent_server_root)"
              >
                <ArrowUpRight :size="14" />
                <span>Switch to Parent Server</span>
                <span class="ws-cur">{{ friendlyWorkspaceName(analysis.parent_server_root) }}</span>
              </button>
              <button
                v-if="workspaceRoot"
                class="ws-item"
                role="menuitem"
                @click="closeWsMenu(); closeWorkspace()"
              >
                <FolderX :size="14" />
                <span>Close Folder</span>
              </button>

              <!-- Linked Test Server when developing a single script -->
              <template v-if="workspaceKind === 'resource' && workspaceRoot">
                <div class="ws-sec" role="presentation">Test Server</div>
                <div v-if="analysis?.parent_server_root" class="ws-link-box auto">
                  <Link2 :size="13" />
                  <div class="ws-item-main">
                    <span class="ws-item-name">{{ friendlyWorkspaceName(analysis.parent_server_root) }}</span>
                    <span class="ws-item-sub">Auto-linked parent server</span>
                  </div>
                </div>
                <div v-else-if="effectiveServerRoot" class="ws-link-box">
                  <Link2 :size="13" />
                  <div class="ws-item-main">
                    <span class="ws-item-name">{{ friendlyWorkspaceName(effectiveServerRoot) }}</span>
                    <span class="ws-item-sub">{{ parentPathHint(effectiveServerRoot) }}</span>
                  </div>
                  <button
                    class="ws-act-btn"
                    role="menuitem"
                    title="Unlink test server"
                    aria-label="Unlink test server"
                    @click.stop="unlinkServerForResource(workspaceRoot!); refocusWsMenu()"
                  >
                    <Unlink :size="12" />
                  </button>
                </div>
                <template v-else>
                  <div v-if="allAvailableServers.length" class="ws-sub-hint">
                    Pick the server to test this script on. Start Server and Live Reload use it.
                  </div>
                  <button
                    v-for="srv in allAvailableServers"
                    :key="srv.path"
                    class="ws-item"
                    role="menuitem"
                    :title="srv.path"
                    @click="linkServerForResource(workspaceRoot!, srv.path); showToast(`Linked ${srv.label} as the test server.`); refocusWsMenu()"
                  >
                    <Link2 :size="13" />
                    <div class="ws-item-main">
                      <span class="ws-item-name">{{ srv.label }}</span>
                      <span class="ws-item-sub">{{ parentPathHint(srv.path) }}</span>
                    </div>
                  </button>
                  <button class="ws-item" role="menuitem" @click="closeWsMenu(); pickLinkedServerForScript()">
                    <FolderOpen :size="13" />
                    <span>Link Server Folder…</span>
                  </button>
                </template>
              </template>

              <!-- Recently Opened -->
              <template v-if="recentWorkspaces.length">
                <div class="ws-sec-row" role="presentation">
                  <span>Recent</span>
                  <button
                    v-if="hasUnpinnedRecent"
                    class="ws-clear-btn"
                    role="menuitem"
                    title="Clear recent folders that are not pinned"
                    @click.stop="clearUnpinnedRecent(); refocusWsMenu()"
                  >
                    Clear
                  </button>
                </div>
                <div
                  v-for="item in recentWorkspaces"
                  :key="item.path"
                  class="ws-row-wrap"
                  :class="{ current: item.path === workspaceRoot }"
                >
                  <button
                    class="ws-item"
                    role="menuitem"
                    :aria-current="item.path === workspaceRoot ? 'true' : undefined"
                    :title="item.path"
                    @click="closeWsMenu(); openWorkspace(item.path)"
                  >
                    <Server v-if="item.kind === 'server'" :size="14" />
                    <Package v-else-if="item.kind === 'resource'" :size="14" />
                    <FolderOpen v-else :size="14" />
                    <div class="ws-item-main">
                      <span class="ws-item-name">{{ item.name }}</span>
                      <span class="ws-item-sub">{{ parentPathHint(item.path) }}</span>
                    </div>
                    <span v-if="item.kind !== 'folder'" class="ws-row-kind">
                      {{ item.kind === 'server' ? 'Server' : 'Script' }}
                    </span>
                  </button>
                  <div class="ws-row-actions">
                    <button
                      class="ws-act-btn"
                      :class="{ pinned: item.pinned }"
                      role="menuitem"
                      :title="item.pinned ? 'Unpin' : 'Pin to top'"
                      :aria-label="item.pinned ? `Unpin ${item.name}` : `Pin ${item.name} to the top`"
                      @click.stop="togglePinWorkspace(item.path)"
                    >
                      <PinOff v-if="item.pinned" :size="12" />
                      <Pin v-else :size="12" />
                    </button>
                    <button
                      class="ws-act-btn"
                      role="menuitem"
                      title="Remove from Recent"
                      :aria-label="`Remove ${item.name} from Recent`"
                      @click.stop="removeRecentWorkspace(item.path); refocusWsMenu()"
                    >
                      <X :size="12" />
                    </button>
                  </div>
                </div>
              </template>

              <!-- Detected Servers -->
              <template v-if="detectedServerList.length">
                <div class="ws-sec" role="presentation">Detected Servers</div>
                <button
                  v-for="srv in detectedServerList"
                  :key="srv.path"
                  class="ws-item"
                  role="menuitem"
                  :class="{ current: srv.path === workspaceRoot }"
                  :aria-current="srv.path === workspaceRoot ? 'true' : undefined"
                  :title="srv.path"
                  @click="closeWsMenu(); openWorkspace(srv.path)"
                >
                  <Server :size="14" />
                  <div class="ws-item-main">
                    <span class="ws-item-name">{{ srv.label }}</span>
                    <span class="ws-item-sub">{{ parentPathHint(srv.path) }}</span>
                  </div>
                  <span v-if="srv.path === workspaceRoot" class="ws-cur">Current</span>
                </button>
              </template>

              <!-- Detected Standalone Scripts -->
              <template v-if="detectedScriptList.length">
                <div class="ws-sec" role="presentation">Detected Scripts</div>
                <button
                  v-for="scr in detectedScriptList"
                  :key="scr.path"
                  class="ws-item"
                  role="menuitem"
                  :class="{ current: scr.path === workspaceRoot }"
                  :aria-current="scr.path === workspaceRoot ? 'true' : undefined"
                  :title="scr.path"
                  @click="closeWsMenu(); openWorkspace(scr.path)"
                >
                  <Package :size="14" />
                  <div class="ws-item-main">
                    <span class="ws-item-name">{{ scr.label }}</span>
                    <span class="ws-item-sub">{{ parentPathHint(scr.path) }}</span>
                  </div>
                  <span v-if="scr.path === workspaceRoot" class="ws-cur">Current</span>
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
            :title="[fw.version_hint,...fw.resources].filter(Boolean).join(', ')"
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
        :title="`Search natives and assets${keyHint('redlookup')}. Go to a file${keyHint('quickOpen')}. Run a command${keyHint('commandPalette')}.`"
        @click="paletteOpen = true"
      >
        <Search :size="13" />
        <span class="cc-label">Search natives, assets and files</span>
        <span v-if="stats" class="cc-count">{{ stats.total.toLocaleString() }}</span>
        <span class="kbd">{{ getShortcutKeys('redlookup').split('+').join(' ') }}</span>
      </button>

      <div class="tb-right" data-tauri-drag-region>
        <button
          class="run-btn"
          :class="{ busy: simulating }"
          :disabled="simulating || (canTestActivity ? testingActivity : !canSimulateActive)"
          :aria-busy="simulating || testingActivity"
          :aria-label="simulating || testingActivity ? 'Running' : canTestActivity?'Run activity test':'Run in Simulator'"
          :title="canTestActivity ? 'Run the selected local play test.'+keyHint('simulate') :
            canSimulateActive
              ? `Run the selected simulation scope locally.${keyHint('simulate')}`
              : 'Open a Lua file to run it in the simulator.'
          "
          @click="runSimulator()"
        >
          <RefreshCw v-if="simulating" :size="12" class="spin" />
          <Play v-else :size="12" />
          <span class="run-label">{{ simulating || testingActivity ? 'Running' : canTestActivity?'Run activity test':'Run in Simulator' }}</span>
        </button>

        <!-- Shown once the helper resource is on the server: before that there is nothing to switch on or off. -->
        <button
          v-if="hmrInstalled"
          class="hmr-pill"
          :class="{
            connected: autoHmrOnSave && hmrStatus?.companion_connected,
            waiting: autoHmrOnSave && !hmrStatus?.companion_connected,
            off: !autoHmrOnSave,
          }"
          :aria-pressed="autoHmrOnSave"
          :title="
            !autoHmrOnSave
              ? 'Live Reload is paused. Click to reload your resource in game every time you save.'
              : hmrStatus?.companion_connected
                ? 'Live Reload is on and your server is connected. Every save reloads the resource in game. Click to pause.'
                : 'Live Reload is on, but your server is not connected yet. Start your server to connect. Click to pause.'
          "
          @click="autoHmrOnSave = !autoHmrOnSave"
        >
          <span class="hmr-dot"></span>
          <span v-if="!autoHmrOnSave">Live Reload: Off</span>
          <span v-else-if="hmrStatus?.companion_connected">Live Reload: On</span>
          <span v-else>Live Reload: Waiting<span class="hmr-tail"> for Server</span></span>
        </button>

        <div class="seg" role="group" aria-label="Layout">
          <button
            :class="{ active: leftSidebarOpen }"
            aria-label="Side panel"
            :aria-pressed="leftSidebarOpen"
            :title="`Side panel${keyHint('toggleSidebar')}`"
            @click="toggleSidePanel"
          >
            <PanelLeft :size="14" />
          </button>
          <button
            :class="{ active: bottomPanelOpen }"
            aria-label="Bottom panel"
            :aria-pressed="bottomPanelOpen"
            :title="`Bottom panel: Problems, Simulator and Server Console${keyHint('toggleConsole')}`"
            @click="bottomPanelOpen = !bottomPanelOpen"
          >
            <PanelBottom :size="14" />
          </button>
          <button
            :class="{ active: rightDockOpen }"
            aria-label="Scout and RedLookup panel"
            :aria-pressed="rightDockOpen"
            title="Right panel: Scout and RedLookup"
            @click="rightDockOpen = !rightDockOpen"
          >
            <PanelRight :size="14" />
          </button>
          <span class="seg-div"></span>
          <button
            :class="{ active: isZenMode }"
            aria-label="Focus mode"
            :aria-pressed="isZenMode"
            :title="`Focus mode: hide every panel${keyHint('zenMode')}`"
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
      :class="{ resizing: draggingPane !== null, mirror:mirrorLayout }"
      :style="{
        '--rail-w': `${railWidth}px`,
        gridTemplateColumns: layoutColumns,
      }"
    >
      <!-- Left Activity Rail + Independently Collapsible Explorer/Side Drawer -->
      <aside class="sidebar" :class="{ collapsed: !leftSidebarOpen }">
        <!-- Rail: side panels on top, full workspaces in the middle, Settings pinned at the bottom.
             Every destination has a word under it; one icon means one thing across the whole app. -->
        <nav class="rail" aria-label="Main navigation">
          <button
            :class="{ active: leftSidebarOpen && leftView === 'explorer' && !inVisualStudio }"
            aria-label="Project"
            :aria-pressed="leftSidebarOpen && leftView === 'explorer' && !inVisualStudio"
            :title="inVisualStudio ? 'Switch to Code/Split to browse Project files' : 'Project: your resources and files'"
            @click="inVisualStudio ? (studioView = 'split', selectLeftRailView('explorer')) : selectLeftRailView('explorer')"
          >
            <Files :size="18" />
            <span class="rail-label">Project</span>
          </button>
          <button
            :class="{ active: leftSidebarOpen && leftView === 'search' }"
            aria-label="Search"
            :aria-pressed="leftSidebarOpen && leftView === 'search'"
            :title="`Search and replace in your files${keyHint('globalSearch')}`"
            @click="selectLeftRailView('search')"
          >
            <Search :size="18" />
            <span class="rail-label">Search</span>
          </button>
          <button
            :class="{ active: (leftSidebarOpen && leftView === 'events') || activeTab?.kind === 'graph' }"
            aria-label="Inspect"
            :aria-pressed="(leftSidebarOpen && leftView === 'events') || activeTab?.kind === 'graph'"
            title="Inspect: events, exports, and resource dependency graph"
            @click="selectLeftRailView('events')"
          >
            <Radio :size="18" />
            <span class="rail-label">Inspect</span>
          </button>
          <button
            :class="{ active: activeTab?.kind === 'git' }"
            aria-label="Ship"
            :aria-current="activeTab?.kind === 'git' ? 'page' : undefined"
            title="Ship: Git, escrow check, and release zip packager"
            @click="openShip"
          >
            <GitBranch :size="18" />
            <span class="rail-label">Ship</span>
          </button>
          <div class="rail-spacer"></div>
          <button
            :class="{ active: activeTab?.kind === 'settings' }"
            aria-label="Settings"
            :aria-current="activeTab?.kind === 'settings' ? 'page' : undefined"
            :title="`Settings${keyHint('openSettings')}`"
            @click="openSettingsTab()"
          >
            <SettingsIcon :size="18" />
            <span class="rail-label">Settings</span>
          </button>
        </nav>

        <!-- Fixed min-width: while the panel animates open, content is clipped instead of re-wrapping word by word -->
        <div v-if="leftSidebarOpen && (!inVisualStudio || leftView !== 'explorer')" class="side-panel" :style="{ minWidth: `${sidebarWidth - 45}px` }">
          <!-- Unified Project View (Resources + Files) -->
          <template v-if="leftView === 'explorer'">
            <div class="side-head">
              <span>Project</span>
              <div class="side-head-actions">
                <button
                  v-if="workspaceRoot && workspaceKind === 'server'"
                  class="mini-btn"
                  title="New resource: a new script from a starter"
                  aria-label="New resource"
                  @click="wizardOpen = true"
                >
                  <PackagePlus :size="13" />
                </button>
                <button
                  v-if="workspaceRoot"
                  class="mini-btn"
                  title="New file"
                  aria-label="New file"
                  @click="startInlineCreate(workspaceRoot, 'file')"
                >
                  <FilePlus :size="13" />
                </button>
                <button
                  v-if="workspaceRoot"
                  class="mini-btn"
                  title="New folder"
                  aria-label="New folder"
                  @click="startInlineCreate(workspaceRoot, 'folder')"
                >
                  <FolderPlus :size="13" />
                </button>
                <button
                  v-if="workspaceRoot"
                  class="mini-btn"
                  title="Refresh the file list"
                  aria-label="Refresh the file list"
                  :aria-busy="scanning"
                  @click="refreshWorkspace"
                >
                  <RefreshCw :size="13" :class="{ spin: scanning }" />
                </button>
                <button
                  class="mini-btn"
                  :title="`Hide the side panel${keyHint('toggleSidebar')}`"
                  aria-label="Hide the side panel"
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
                aria-label="New name"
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
                :placeholder="inlineCreate.kind === 'file' ? 'For example: client.lua' : 'For example: utils'"
                :aria-label="inlineCreate.kind === 'file' ? 'Name of the new file' : 'Name of the new folder'"
                @keydown.enter="commitInlineCreate"
                @keydown.esc="inlineCreate = null"
              />
              <div class="ic-btns">
                <button class="ic-ok" @click="commitInlineCreate">Create</button>
                <button class="ic-cancel" @click="inlineCreate = null">Cancel</button>
              </div>
            </div>

            <div v-if="!workspaceRoot" class="side-welcome">
              <Scout v-if="prefs.scoutVisibility === 'lively' && activeTab?.kind!=='launcher'" :size="40" mood="idle" />
              <p class="side-hint">Open your server folder to see your files here, or start a new resource.</p>
              <button class="btn-primary full" @click="pickWorkspace">
                <FolderOpen :size="14" /> Open Folder
              </button>
              <button class="btn-ghost full" @click="wizardOpen = true">
                <Plus :size="14" /> New Resource
              </button>
              <button class="btn-ghost full" @click="openStudio('overview')">
                <Blocks :size="14" /> Open Resource Studio
              </button>

              <button class="btn-ghost full" @click="showTools('Debug')">Try Lua debugger playback</button>
              <p class="side-hint">Select a Lua line and press F9 to add a breakpoint. Open Tools for history, symbols, and the terminal.</p>
              <div v-if="recentWorkspaces.length" class="detected-list">
                <div class="sub-head">Recent</div>
                <button
                  v-for="w in recentWorkspaces.slice(0, 6)"
                  :key="w.path"
                  class="detected-btn"
                  :title="w.path"
                  @click="openWorkspace(w.path)"
                >
                  <div class="detected-top">
                    <span class="mono">{{ w.name }}</span>
                    <span class="ws-row-kind">{{ w.kind === 'server' ? 'Server' : w.kind === 'resource' ? 'Script' : 'Folder' }}</span>
                  </div>
                  <span class="detected-path">{{ parentPathHint(w.path) }}</span>
                </button>
              </div>

              <div v-if="detectedServerList.length" class="detected-list">
                <div class="sub-head">Detected Servers</div>
                <button
                  v-for="srv in detectedServerList"
                  :key="srv.path"
                  class="detected-btn"
                  :title="srv.path"
                  @click="openWorkspace(srv.path)"
                >
                  <span class="mono">{{ srv.label }}</span>
                  <span class="detected-path">{{ parentPathHint(srv.path) }}</span>
                </button>
              </div>

              <div v-if="detectedScriptList.length" class="detected-list">
                <div class="sub-head">Detected Scripts</div>
                <button
                  v-for="scr in detectedScriptList"
                  :key="scr.path"
                  class="detected-btn"
                  :title="scr.path"
                  @click="openWorkspace(scr.path)"
                >
                  <span class="mono">{{ scr.label }}</span>
                  <span class="detected-path">{{ parentPathHint(scr.path) }}</span>
                </button>
              </div>
            </div>

            <div v-else class="tree-scroll">
              <div v-if="scanning" class="scout-progress"></div>

              <!-- Unified Project Mode Toggle when viewing a multi-resource Server -->
              <div
                v-if="workspaceKind === 'server' && (analysis?.resources.length ?? 0) > 0"
                class="proj-seg"
                role="tablist"
                aria-label="Project view"
              >
                <button
                  type="button"
                  role="tab"
                  :aria-selected="projectView === 'resources'"
                  :class="{ active: projectView === 'resources' }"
                  @click="projectView = 'resources'"
                >
                  <Package :size="12" /> Scripts ({{ customServerResources.length }})
                </button>
                <button
                  type="button"
                  role="tab"
                  :aria-selected="projectView === 'files'"
                  :class="{ active: projectView === 'files' }"
                  @click="projectView = 'files'"
                >
                  <Files :size="12" /> All Files
                </button>
              </div>

              <!-- Quick Visual / Split bar when working directly inside a Single Script workspace -->
              <div
                v-else-if="workspaceKind === 'resource' && analysis?.resources[0]"
                class="proj-script-bar"
              >
                <button
                  type="button"
                  class="proj-mode-btn"
                  @click="openResourceInStudio(analysis.resources[0], 'visual')"
                >
                  <Eye :size="12" /> Visual
                </button>
                <button
                  type="button"
                  class="proj-mode-btn"
                  @click="openResourceInStudio(analysis.resources[0], 'split')"
                >
                  <Columns2 :size="12" /> Split
                </button>
              </div>

              <!-- Scripts-first Resource Browser (Server mode) -->
              <template v-if="workspaceKind === 'server' && projectView === 'resources' && (analysis?.resources.length ?? 0) > 0">
                <div class="proj-res-list">
                  <div
                    v-for="r in customServerResources"
                    :key="r.path"
                    class="proj-res-group"
                  >
                    <div
                      class="proj-res-row"
                      :class="{ active: resourcePath === r.path && activeTab?.kind === 'studio' }"
                    >
                      <button
                        type="button"
                        class="proj-res-main"
                        :title="r.path"
                        :aria-expanded="expandedResourcePaths.has(r.path)"
                        @click="toggleResourceExpanded(r.path)"
                      >
                        <ChevronDown v-if="expandedResourcePaths.has(r.path)" :size="12" />
                        <ChevronRight v-else :size="12" />
                        <Package :size="13" class="proj-res-ico" />
                        <span class="proj-res-name">{{ r.name }}</span>
                      </button>
                      <button
                        type="button"
                        class="proj-vis-btn"
                        :title="`Open ${r.name} in Resource Studio`"
                        @click.stop="openResourceInStudio(r, 'visual')"
                      >
                        <Eye :size="11" /> Visual
                      </button>
                    </div>
                    <div v-if="expandedResourcePaths.has(r.path)" class="proj-res-files">
                      <button
                        v-for="rf in filesForResource(r.path)"
                        :key="rf.path"
                        type="button"
                        class="proj-file-btn"
                        :class="{ active: activeTab?.path === rf.path || studioPreferredFile === rf.path }"
                        :title="rf.path"
                        @click="openFileOrSyncStudio(rf.path)"
                      >
                        <FileCode2 :size="12" />
                        <span class="proj-file-rel">{{ rf.relPath }}</span>
                      </button>
                    </div>
                  </div>

                  <button
                    v-if="systemServerResources.length"
                    type="button"
                    class="proj-sys-toggle"
                    :aria-expanded="showSystemResources"
                    @click="showSystemResources = !showSystemResources"
                  >
                    <ChevronDown v-if="showSystemResources" :size="11" />
                    <ChevronRight v-else :size="11" />
                    <span>Default / System ({{ systemServerResources.length }})</span>
                  </button>
                  <template v-if="showSystemResources">
                    <div
                      v-for="r in systemServerResources"
                      :key="r.path"
                      class="proj-res-group sys"
                    >
                      <div class="proj-res-row">
                        <button
                          type="button"
                          class="proj-res-main"
                          :title="r.path"
                          :aria-expanded="expandedResourcePaths.has(r.path)"
                          @click="toggleResourceExpanded(r.path)"
                        >
                          <ChevronDown v-if="expandedResourcePaths.has(r.path)" :size="12" />
                          <ChevronRight v-else :size="12" />
                          <Package :size="12" />
                          <span class="proj-res-name">{{ r.name }}</span>
                        </button>
                        <button
                          type="button"
                          class="proj-vis-btn"
                          :title="`Open ${r.name} in Resource Studio`"
                          :aria-label="`Open ${r.name} in Resource Studio`"
                          @click.stop="openResourceInStudio(r, 'visual')"
                        >
                          <Eye :size="11" />
                        </button>
                      </div>
                      <div v-if="expandedResourcePaths.has(r.path)" class="proj-res-files">
                        <button
                          v-for="rf in filesForResource(r.path)"
                          :key="rf.path"
                          type="button"
                          class="proj-file-btn"
                          @click="openFileOrSyncStudio(rf.path)"
                        >
                          <FileCode2 :size="12" />
                          <span class="proj-file-rel">{{ rf.relPath }}</span>
                        </button>
                      </div>
                    </div>
                  </template>
                </div>
              </template>

              <!-- Raw Folder Tree -->
              <template v-else>
                <div v-if="scanning && fileTree.length === 0" class="tree-skeleton" role="status" aria-label="Loading your files">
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
                <div v-if="!scanning && fileTree.length === 0" class="side-empty">
                  This folder is empty. Use the New file button above, or start a new resource.
                </div>
              </template>
            </div>
          </template>

          <!-- Global Workspace Search & Multi-File Replace -->
          <template v-else-if="leftView === 'search'">
            <div class="side-head">
              <span>Search and replace</span>
              <div class="side-head-actions">
                <span
                  class="muted mono"
                  :title="`${workspaceSearchHits.length} ${workspaceSearchHits.length === 1 ? 'match' : 'matches'}`"
                >{{ workspaceSearchHits.length }}</span>
                <button
                  class="mini-btn"
                  :class="{ active: showReplaceRow }"
                  :title="`Replace${keyHint('globalReplace')}`"
                  aria-label="Replace"
                  :aria-pressed="showReplaceRow"
                  @click="showReplaceRow = !showReplaceRow"
                >
                  <Replace :size="13" />
                </button>
              </div>
            </div>
            <div class="side-search search-stack">
              <div class="search-input-row">
                <input
                  v-model="workspaceSearchQuery"
                  :placeholder="workspaceRoot ? 'Search your files…' : 'Search open tabs…'"
                  :aria-label="workspaceRoot ? 'Search your files' : 'Search open tabs'"
                />
                <button
                  class="sr-flag"
                  :class="{ active: workspaceSearchCase }"
                  title="Match case"
                  aria-label="Match case"
                  :aria-pressed="workspaceSearchCase"
                  @click="workspaceSearchCase = !workspaceSearchCase"
                >
                  Aa
                </button>
                <button
                  class="sr-flag"
                  :class="{ active: workspaceSearchRegex }"
                  title="Use a regular expression"
                  aria-label="Use a regular expression"
                  :aria-pressed="workspaceSearchRegex"
                  @click="workspaceSearchRegex = !workspaceSearchRegex"
                >
                  .*
                </button>
              </div>
              <div v-if="showReplaceRow" class="search-input-row">
                <input
                  v-model="workspaceReplaceText"
                  placeholder="Replace with…"
                  aria-label="Replace with"
                  @keydown.enter="runGlobalReplace()"
                />
                <button
                  class="sr-replace-all"
                  :disabled="workspaceSearchHits.length === 0 || replacing"
                  title="Replace in all files"
                  aria-label="Replace in all files"
                  @click="runGlobalReplace()"
                >
                  <ReplaceAll :size="13" />
                </button>
              </div>
              <div v-if="lastReplace" class="search-undo-row" role="status">
                <span>Replaced in {{ lastReplace.files }} {{ lastReplace.files === 1 ? 'file' : 'files' }}.</span>
                <button class="search-undo-btn" @click="undoLastReplace">Undo Replace</button>
                <button class="search-undo-x" aria-label="Hide this message" @click="lastReplace = null"><X :size="12" /></button>
              </div>
              <input
                v-model="workspaceSearchGlob"
                class="glob-in"
                placeholder="Only in these files, for example: *.lua, client/"
                aria-label="Only search in these files"
              />
            </div>
            <div class="event-list">
              <div v-if="searchingWorkspace" class="side-empty" role="status">Searching…</div>
              <div v-else-if="workspaceSearchQuery.length < 2" class="side-empty">
                {{
                  workspaceRoot
                    ? 'Type at least 2 characters to search your files.'
                    : 'Type at least 2 characters to search your open tabs. Open your server folder to search every file.'
                }}
              </div>
              <div v-else-if="workspaceSearchHits.length === 0" class="side-empty">
                No matches for "{{ workspaceSearchQuery }}".
              </div>
              <div
                v-else-if="workspaceRoot && workspaceSearchHits.length >= SEARCH_HIT_LIMIT"
                class="side-empty"
              >
                Showing the first {{ SEARCH_HIT_LIMIT }} matches. Type more to narrow it down.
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

          <!-- Inspect: Events, Exports & Dependency Graph -->
          <template v-else-if="leftView === 'events'">
            <div class="side-head">
              <span>Inspect</span>
              <button
                type="button"
                class="mini-btn-text"
                title="Open visual resource dependency graph"
                @click="openResourceGraphTab"
              >
                <Network :size="12" /> Graph
              </button>
            </div>
            <div class="side-search">
              <input v-model="eventFilter" placeholder="Filter events and exports…" aria-label="Filter events and exports" />
            </div>
            <div class="event-list">
              <div v-if="!analysis" class="side-empty">
                Open your server folder to see every event, who sends it and who listens for it.
              </div>
              <div v-else-if="analysis.events.length === 0" class="side-empty">
                No events or exports found in this folder yet.
              </div>
              <div v-else-if="groupedEvents.length === 0" class="side-empty">
                Nothing matches "{{ eventFilter }}".
              </div>
              <div v-else-if="allEventGroups.length > groupedEvents.length" class="side-empty">
                Showing the first {{ groupedEvents.length }} of {{ allEventGroups.length.toLocaleString() }}. Type to narrow it down.
              </div>
              <div v-for="grp in groupedEvents" :key="grp.name" class="ev-group-card">
                <div class="ev-group-head">
                  <span class="ev-name mono">{{ grp.name }}</span>
                  <span
                    class="pair-badge"
                    :class="grp.paired ? 'paired' : 'orphan'"
                    :title="eventGroupBadge(grp).title"
                  >
                    {{ eventGroupBadge(grp).label }}
                  </span>
                </div>
                <div class="ev-group-links">
                  <button
                    v-for="(ev, li) in [...grp.listeners, ...grp.emitters, ...grp.exports]"
                    :key="`${ev.file_path}:${ev.line}:${li}`"
                    class="ev-link-row"
                    :title="`Open ${ev.resource}, line ${ev.line}`"
                    @click="openFileByPath(ev.file_path, ev.line)"
                  >
                    <span class="ev-kind">{{ eventKindLabel(ev.kind) }}</span>
                    <span class="muted mono">{{ ev.resource }}:{{ ev.line }}</span>
                  </button>
                </div>
              </div>
            </div>
          </template>

          <!-- RedM Framework Snippets -->
          <template v-else-if="leftView === 'snippets'">
            <div class="side-head">
              <span>Snippets</span>
            </div>
            <FrameworkSnippets :frameworks="analysis?.frameworks??[]" @insert="insertSnippet" />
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
            <!-- Left, Right, Home and End move along the tabs; Enter shows one; Delete or Ctrl+W closes it. -->
            <div class="tab-strip" role="tablist" aria-label="Open tabs">
              <div
                v-for="tab in tabs"
                :key="tab.id"
                class="tab"
                role="tab"
                aria-keyshortcuts="Delete Control+w"
                aria-description="Press Delete to close this tab."
                :aria-selected="tab.id === activeTabId"
                :aria-label="tabA11yName(tab)"
                :tabindex="tab.id === activeTabId ? 0 : -1"
                :data-tab-id="tab.id"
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
                @click="onTabClick($event, tab)"
                @keydown="onTabKeydown($event, tab)"
                @auxclick.middle.prevent="requestCloseTabs([tab.id])"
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
                  role="img"
                  aria-label="unsaved changes"
                  title="Unsaved changes"
                ></span>
                <!-- One accessible control per tab. The pointer shortcut and
                     the tab's Delete command perform the same close action. -->
                <span class="tab-close" aria-hidden="true" title="Close (Delete)"
                  @click.stop="requestCloseTabs([tab.id])">
                  <X :size="12" />
                </span>
              </div>
            </div>
            <button class="new-tab-btn" title="New tab" aria-label="New tab" @click="openNewTabLauncher">
              <Plus :size="14" />
            </button>
          </div>

          <div class="tabbar-tools">
            <button
              v-if="activeTab?.kind === 'code'"
              class="mini-tool"
              :class="{ active: Boolean(splitTab) }"
              :title="`Split editor${keyHint('splitEditor')}`"
              aria-label="Split editor"
              :aria-pressed="Boolean(splitTab)"
              @click="toggleSplitEditor()"
            >
              <Columns2 :size="13" />
            </button>
            <button
              v-if="activeTab?.kind === 'code'"
              class="mini-tool"
              :title="`Tidy code${keyHint('format')}`"
              aria-label="Tidy code"
              @click="formatActiveTab"
            >
              <AlignLeft :size="13" />
            </button>
            <button
              v-if="activeTab?.kind === 'code'"
              class="mini-tool"
              :class="{ active: wordWrap }"
              title="Wrap long lines"
              aria-label="Wrap long lines"
              :aria-pressed="wordWrap"
              @click="wordWrap = !wordWrap"
            >
              <WrapText :size="13" />
            </button>
            <button v-if="activeTab?.kind === 'code'" class="save-btn" :title="`Save${keyHint('save')}`" @click="saveActiveTab">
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
                <ChevronRight v-if="sidx > 0" :size="11" class="crumb-sep path-sep" />
                <span class="crumb-seg" :class="{ current: sidx === activeBreadcrumbs.length - 1 }">{{ seg }}</span>
              </template>
              <span class="crumb-ctx" :class="`ctx-${activeTab.context}`">{{ ctxTitle(activeTab.context) }}</span>

              <!-- Interactive Lua / RedM Symbol Outline Jump Dropdown (Ctrl+Shift+O) -->
              <template v-if="activeFileSymbols.length > 0">
                <ChevronRight :size="11" class="crumb-sep" />
                <div class="outline-anchor" @click.stop>
                  <button
                    ref="outlineTriggerRef"
                    class="outline-trigger"
                    :class="{ active: outlineOpen }"
                    :title="`Jump to a function, event or thread in this file${keyHint('symbolOutline')}`"
                    aria-haspopup="dialog"
                    :aria-expanded="outlineOpen"
                    @click="toggleOutlineMenu"
                  >
                    <ListTree :size="11" />
                    <span v-if="currentEnclosingSymbol" class="sym-kind" :class="`sk-${currentEnclosingSymbol.kind}`">
                      {{ SYMBOL_KIND_LABELS[currentEnclosingSymbol.kind] }}
                    </span>
                    <span class="outline-label">{{ currentEnclosingSymbol?.label ?? 'Outline' }}</span>
                    <span class="outline-count">{{ activeFileSymbols.length }}</span>
                    <ChevronDown :size="11" />
                  </button>

                  <!-- Escape closes it and puts the keyboard back on the button above. -->
                  <div
                    v-if="outlineOpen"
                    class="outline-popover"
                    role="dialog"
                    aria-label="Jump to a place in this file"
                    @keydown="onOutlineKeydown"
                  >
                    <input
                      ref="outlineInputRef"
                      v-model="outlineFilter"
                      class="outline-search"
                      placeholder="Filter functions and events…"
                      aria-label="Filter the functions and events in this file"
                      @keydown.enter="filteredFileSymbols[0] && jumpToOutlineSymbol(filteredFileSymbols[0])"
                    />
                    <div class="outline-list">
                      <div v-if="filteredFileSymbols.length === 0" class="outline-empty">
                        Nothing matches "{{ outlineFilter }}".
                      </div>
                      <button
                        v-for="sym in filteredFileSymbols"
                        :key="`${sym.kind}:${sym.label}:${sym.line}`"
                        class="outline-row"
                        :class="{ current: currentEnclosingSymbol?.line === sym.line }"
                        :aria-current="currentEnclosingSymbol?.line === sym.line ? 'true' : undefined"
                        @click="jumpToOutlineSymbol(sym)"
                      >
                        <span class="sym-kind" :class="`sk-${sym.kind}`">{{ SYMBOL_KIND_LABELS[sym.kind] }}</span>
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
              <div v-if="activeFileResource" class="medium-seg" role="group" aria-label="View mode">
                <button type="button" class="active" aria-pressed="true" title="You are editing this file as code">
                  <Code2 :size="11" /> <span>Code</span>
                </button>
                <button
                  type="button"
                  :title="`View ${activeFileResource.name} visually alongside this file`"
                  @click="openActiveFileInStudio('split')"
                >
                  <Columns2 :size="11" /> <span>Split</span>
                </button>
                <button
                  type="button"
                  :title="`Switch to visual view for ${activeFileResource.name}`"
                  @click="openActiveFileInStudio('visual')"
                >
                  <Eye :size="11" /> <span>Visual</span>
                </button>
              </div>
              <button
                class="crumb-pill"
                :class="{ active: inlineEditOpen }"
                :aria-pressed="inlineEditOpen"
                :title="`Tell Scout what to change in this file or selection${keyHint('inlineEdit')}`"
                @click="openInlineAiEdit"
              >
                <Sparkles :size="11" />
                <span>Ask Scout</span>
              </button>
              <button
                class="crumb-pill"
                :class="{ active: codeViewMode === 'diff', dirty: activeTab.content !== activeTab.savedContent }"
                aria-label="Changes"
                :aria-pressed="codeViewMode === 'diff'"
                :title="`${activeTab.content !== activeTab.savedContent ? 'This file has unsaved changes. ' : ''}Compare with the last saved version${keyHint('visualDiff')}`"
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
            :selection-from="cursorPos.selectionFrom"
            :selection-to="cursorPos.selectionTo"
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
              original-label="Now"
              :modified-label="`Scout's suggestion: ${inlineEditDiff.instruction.slice(0, 48)}`"
              @close="inlineEditDiff = null"
              @revert="inlineEditDiff = null; inlineEditOpen = false"
            />
          </div>

          <div v-else-if="checkpointDiff" class="code-surface">
            <DiffViewer
              :file-name="checkpointDiff.path.split(/[\\/]/).pop() || checkpointDiff.path"
              :original="checkpointDiff.before_content"
              :modified="checkpointDiff.after_content"
              original-label="Before this change"
              modified-label="Current file on disk"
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
                @revert="activeTab.content = activeTab.savedContent; codeViewMode = 'editor'; showToast(`Put ${activeTab.name} back to the saved version. Press Ctrl+Z to get your changes back.`)"
              />
              <!-- One editor per file (the key): undo history never crosses from one file into another. -->
              <CodeMirrorEditor
                v-else
                :key="activeTab.id"
                :live-line="liveLine"
                :breakpoints="breakpoints[activeTab.path] ?? emptyBreakpoints"
                @breakpoint="toggleBreakpoint"
                @breakpoints-moved="(path, lines) => breakpoints[path] = lines"
                ref="editorRef"
                v-model="activeTab.content"
                :file-path="activeTab.path"
                :workspace-root="workspaceRoot"
                :diagnostics="activeDiagnostics"
                :symbols="activeSymbols"
                :word-wrap="wordWrap"
                :ghost-text="ghostText"
                @save="saveTab(activeTab)"
                @format="formatActiveTab"
                @trigger-fim="triggerInlineFim"
                @accept-ghost="ghostText = null"
                @dismiss-ghost="ghostText = null"
                @select-symbol="handleSelectSymbol"
                @cursor-change="cursorPos = $event; recovery.schedule()"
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
                    aria-label="File shown on this side"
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
                    title="Compare with the last saved version"
                    @click="splitDiffMode = !splitDiffMode"
                  >
                    {{ splitDiffMode ? 'Back to Editor' : 'Changes' }}
                  </button>
                  <button
                    class="split-close-btn"
                    title="Close split view"
                    aria-label="Close split view"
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
                  @revert="splitTab.content = splitTab.savedContent; splitDiffMode = false; showToast(`Put ${splitTab.name} back to the saved version. Press Ctrl+Z to get your changes back.`)"
                />
                <CodeMirrorEditor
                  v-else-if="splitTab.kind === 'code'"
                  :key="splitTab.id"
                  v-model="splitTab.content"
                  :file-path="splitTab.path"
                  :workspace-root="workspaceRoot"
                  :diagnostics="[]"
                  :symbols="splitTab.id === activeTab.id ? activeSymbols : []"
                  :word-wrap="wordWrap"
                  @save="saveTab(splitTab)"
                  @select-symbol="handleSelectSymbol"
                />
                <NuiPreviewSandbox
                  v-else-if="splitTab.kind === 'nui-preview'"
                  :resource-name="splitTab.nuiResource ?? 'scout_preview'"
                  :html-content="liveNuiHtml"
                  :html-path="liveNuiHtmlPath"
                  :workspace-root="workspaceRoot"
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
            :html-path="liveNuiHtmlPath"
            :workspace-root="workspaceRoot"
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
            :resource-files="studioResourceFiles"
            :preferred-file-path="studioPreferredFile"
            :preferred-line="studioPreferredLine"
            :all-resources-mode="studioAllResources"
            :disk-revision="studioDiskRevision"
            :workspace-root="workspaceRoot"
            :saving="studioSaving"
            :can-undo="!!lastStudioCheckpoint" @undo="undoStudioSave"
            :confirm-discard="confirmDiscardStudio"
            @ask-scout="askScoutAboutPart"
            @open-files="openStudioFiles"
            @jump="openTraceSource"
            @open-disk-file="openFileByPath($event)"
            :disk-tab="studioDocument" @edit-disk-file="editStudioDocument"
            @save-disk-file="saveTab(studioDocument($event))"
            @select-symbol="selectedEntry = $event; rightTab = 'inspector'; rightDockOpen = true"
            @select-all-resources="selectAllResourcesInStudio"
            :has-original="!!practiceOriginal" @practice="copyForPractice" @original="returnFromPractice"
            @scan="bindStudioResource($event,false,true)"
            @bind="studioAllResources = false; bindStudioResource($event)"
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
              @jump-to-code="openFlowSource"
              @patch-code-feature="handlePatchCodeFromMap"
              @toast="showToast"
            />
            <RedmFlowBuilderTab
              v-else-if="studioPart === 'logic' || studioPart === 'database'"
              embedded
              :resource-name="resourceName || 'scout_resource'"
              @open-source="openFlowSource"
              @debug-step="inspectLogicStep"
              @open-generated-file="openGeneratedFileTab"
              @wire-manifest="wireManifestAutomatically({ dbDriver: $event.dbDriver, includeNui: $event.includeNui, includeFlow: true })"
              @toast="showToast"
            />
            <NuiPreviewSandbox
              v-else
              :resource-name="resourceName || 'scout_resource'"
              :html-content="liveNuiHtml"
              :html-path="liveNuiHtmlPath"
              :workspace-root="workspaceRoot"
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
            :server-running="hmrStatus ? hmrStatus.fxserver_running : undefined"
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
            :preferred-target="releaseTarget"
            :changed-paths="releaseChanges"
            :dirty-paths="releaseDirty"
            :workspace-root="workspaceRoot"
            :resources="analysis?.resources ?? []"
            @open-file="openFileByPath"
            @pulled="handleGitPulled"
            @open-workspace="openScriptAsGitWorkspace"
            @toast="showToast"
          />

          <SettingsTab
            v-else-if="activeTab?.kind === 'settings'"
            :initial-section="activeTab.settingsSection ?? 'setup'"
            :resources="analysis?.resources"
            :stats="stats"
            :workspace-root="workspaceRoot"
            :auto-hmr-on-save="autoHmrOnSave"
            :hmr-status="hmrStatus"
            :hmr-installed="hmrInstalled"
            @open-git-setup="openGitSetup"
            @open-folder="pickWorkspace"
            @stats-updated="stats = $event"
            @toggle-auto-hmr="autoHmrOnSave = $event"
            @install-hmr="installScoutHmr"
            @toast="showToast"
          />

          <ScriptHome v-else :workspace="workspaceRoot" :resources="analysis?.resources||[]" :selected="resourcePath"
            :frameworks="analysis?.frameworks.map(f=>f.label)??[]" :recent="recentWorkspaces" :draft="studioHasUnsavedChanges?resourceName:null"
            @open="pickWorkspace" @change="homeChange" @fix="homeFix" @create="wizardOpen=true"
            @recent="openWorkspace($event)" @example="openPracticeExample" @lookup="paletteOpen=true"
            @studio="openStudio" @scratch="openUntitledLuaTab" @manifest="openStarterManifestTab" />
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
            <div class="bottom-tabs" role="tablist" aria-label="Bottom panel" @keydown="onTabRowKeydown">
              <button
                role="tab"
                :aria-selected="bottomTab === 'diagnostics'"
                :tabindex="bottomTab === 'diagnostics' ? 0 : -1"
                :class="{ active: bottomTab === 'diagnostics' }"
                title="Problems Scout found in this file"
                @click="bottomTab = 'diagnostics'"
              >
                <AlertCircle :size="11" /> Problems
                <span v-if="activeDiagnostics.length" class="pill-count" :class="{ err: errorCount > 0 }">{{ activeDiagnostics.length }}</span>
              </button>
              <button
                role="tab"
                :aria-selected="bottomTab === 'simulator'"
                :tabindex="bottomTab === 'simulator' ? 0 : -1"
                :class="{ active: bottomTab === 'simulator' }"
                title="What happened when this file ran in the simulator"
                @click="bottomTab = 'simulator'"
              >
                <Play :size="11" /> Simulator
              </button>
              <button
                role="tab"
                :aria-selected="bottomTab === 'hmr'"
                :tabindex="bottomTab === 'hmr' ? 0 : -1"
                :class="{ active: bottomTab === 'hmr' }"
                title="Your server's output and the Live Reload log"
                @click="bottomTab = 'hmr'"
              >
                <Terminal :size="11" /> Server Console
                <span
                  v-if="hmrStatus?.companion_connected"
                  class="live-dot"
                  role="img"
                  aria-label="server connected"
                  title="Server connected"
                ></span>
              </button>
              <button role="tab" :aria-selected="bottomTab==='tools'" :tabindex="bottomTab==='tools'?0:-1"
                :class="{active:bottomTab==='tools'}" @click="toolAction ? bottomTab='tools' : showTools()">Tools</button>
            </div>

            <div class="spacer"></div>

            <template v-if="bottomTab === 'diagnostics'">
              <span class="diag-count err" :title="`${errorCount} ${errorCount === 1 ? 'error' : 'errors'}`">
                <AlertCircle :size="12" aria-hidden="true" /> {{ errorCount }}
                <span class="sr-only">{{ errorCount === 1 ? 'error' : 'errors' }}</span>
              </span>
              <span class="diag-count warn" :title="`${warnCount} ${warnCount === 1 ? 'warning' : 'warnings'}`">
                <AlertTriangle :size="12" aria-hidden="true" /> {{ warnCount }}
                <span class="sr-only">{{ warnCount === 1 ? 'warning' : 'warnings' }}</span>
              </span>
              <span
                class="diag-count info"
                :title="`${activeDiagnostics.length - errorCount - warnCount} ${activeDiagnostics.length - errorCount - warnCount === 1 ? 'tip' : 'tips'}`"
              >
                <Info :size="12" aria-hidden="true" /> {{ activeDiagnostics.length - errorCount - warnCount }}
                <span class="sr-only">{{ activeDiagnostics.length - errorCount - warnCount === 1 ? 'tip' : 'tips' }}</span>
              </span>
            </template>

            <template v-else-if="bottomTab === 'simulator'">
              <select v-model="simMode" aria-label="Simulator scope" class="mini-action" :disabled="simulating">
                <option value="resource">{{ activeFileResource ? 'Whole resource' : 'Current Lua file' }}</option>
                <option v-if="activeFileResource" value="file">Only this file</option>
                <option value="selection">Selection</option>
              </select>
              <span v-if="simResult" class="mono muted sim-status">
                <Check v-if="simResult.ok && !simResult.scope?.stale && simResult.scope?.mode!=='sample'" :size="12" aria-hidden="true" />
                <AlertCircle v-else :size="12" aria-hidden="true" />
                <span>
                  {{ runHeadline(simResult) }} · {{ simResult.duration_ms }} ms ·
                  {{ simResult.natives.length }} {{ simResult.natives.length === 1 ? 'native' : 'natives' }} ·
                  {{ simResult.events.length }} {{ simResult.events.length === 1 ? 'event' : 'events' }}
                </span>
              </span>
              <button
                class="mini-action"
                :disabled="simulating || !canSimulateActive"
                :title="canSimulateActive ? 'Run the selected scope in the simulator' : 'Open a Lua file to run it in the simulator.'"
                @click="runSimulator()"
              >
                <Play :size="11" /> Run{{ keyHint('simulate') }}
              </button>
            </template>

            <template v-else-if="bottomTab === 'hmr'">
              <button
                v-if="workspaceKind === 'resource'"
                class="ws-link-pill"
                :class="{ unlinked: !effectiveServerRoot }"
                :title="effectiveServerRoot || 'Pick a test server folder in the folder menu'"
                @click.stop="wsMenuOpen = true"
              >
                <Link2 :size="11" />
                {{ effectiveServerRoot ? `Server: ${friendlyWorkspaceName(effectiveServerRoot)}` : 'Link Test Server' }}
              </button>
              <!-- Offered only until the helper resource is on the server. Settings, then Live Reload, can add it again. -->
              <button
                v-if="!hmrInstalled"
                class="mini-action"
                title="Adds a small helper resource to your server so saved files reload in game without relogging"
                @click="installScoutHmr"
              >
                <Download :size="11" /> Set Up Live Reload
              </button>
              <button class="mini-action" :class="{ danger: hmrStatus?.fxserver_running }" @click="toggleFxServer">
                <Square v-if="hmrStatus?.fxserver_running" :size="11" />
                <Play v-else :size="11" />
                {{ hmrStatus?.fxserver_running ? 'Stop Server' : 'Start Server' }}
              </button>
              <button
                class="mini-action"
                title="Launch RedM client on your desktop (connect 127.0.0.1:30120)"
                @click="launchRedmClient"
              >
                <MonitorPlay :size="11" /> Launch RedM
              </button>
            </template>

            <!-- Always at the right edge, even when the header scrolls on a narrow window -->
            <button
              type="button"
              class="panel-hide"
              :title="`Hide the bottom panel${keyHint('toggleConsole')}`"
              @click="bottomPanelOpen = false"
            >
              <ChevronDown :size="13" aria-hidden="true" /> Hide
            </button>
          </div>

          <!-- Diagnostics Tab -->
          <div v-if="bottomTab === 'diagnostics'" class="diag-list">
            <div v-if="activeDiagnostics.length === 0" class="diag-clean" :class="{ muted: !canSimulateActive }">
              <template v-if="canSimulateActive">
                <span class="ok-dot"></span>
                No problems in this file. Scout checks the manifest, native hashes, security and performance as you type.
              </template>
              <template v-else>Open a Lua file to see its problems here.</template>
            </div>
            <!-- The row is clickable with the mouse; the button inside it is the same action for the keyboard. -->
            <div
              v-for="(d, i) in activeDiagnostics"
              :key="`${d.code}-${d.line}-${i}`"
              class="diag-row"
              @click="editorRef?.jumpToLine(d.line)"
            >
              <button type="button" class="diag-main" :title="`Go to line ${d.line}`">
                <span class="diag-sev" :class="`sev-${d.severity}`">
                  <AlertCircle v-if="d.severity === 'error'" :size="11" aria-hidden="true" />
                  <AlertTriangle v-else-if="d.severity === 'warning'" :size="11" aria-hidden="true" />
                  <Info v-else :size="11" aria-hidden="true" />
                  {{ severityLabel(d.severity) }}
                </span>
                <span class="diag-msg">{{ d.message }}</span>
                <span v-if="d.suggestion" class="diag-sug">{{ d.suggestion }}</span>
              </button>
              <button
                v-if="canQuickFix(d.code)"
                class="fix-btn"
                @click.stop="applyQuickFix(d)"
              >
                <Lightbulb :size="11" /> Fix
              </button>
              <span class="diag-loc mono">Ln {{ d.line }}, Col {{ d.col }}</span>
              <span class="diag-code mono" title="Rule code">{{ d.code }}</span>
            </div>
          </div>

          <!-- Lua 5.4 Simulator + Resmon & Event Timeline Profiler Tab -->
          <SimProfilerPanel v-else-if="bottomTab === 'simulator'" :result="simResult" @ask="askAboutRun" @run="runSimulator" />

          <!-- FXServer & HMR Console Tab -->
          <div v-else-if="bottomTab==='hmr'" class="hmr-console">
            <div class="hmr-logs">
              <div v-if="hmrLogs.length === 0" class="diag-clean muted">
                Nothing here yet. Start your server to see its output.
              </div>
              <div
                v-for="(line, idx) in hmrLogs"
                :key="idx"
                class="sim-line mono"
                :data-source="line.source"
                :class="`sim-${line.level}`"
              >
                <span class="muted">{{ line.timestamp }}</span>
                <span class="sim-tag">{{ logSourceLabel(line.source) }}</span>
                <span>
                  <template v-for="(seg, si) in parseFxLogSegments(line.message)" :key="si">
                    <button
                      v-if="seg.ref"
                      class="stack-link"
                      title="Open this file at this line"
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
              <span class="mono muted" aria-hidden="true">Server &gt;</span>
              <input
                v-model="fxCmdInput"
                placeholder="Type a server command, for example: ensure my-script"
                aria-label="Server command"
                @keydown.enter="sendFxCmd"
              />
              <button class="mini-action" @click="sendFxCmd">
                <Send :size="11" /> Send
              </button>
            </div>
          </div>
          <ToolsPanel v-if="toolAction" v-show="bottomTab==='tools'" :visible="bottomTab==='tools' && bottomPanelOpen"
            :action="toolAction" :root="workspaceRoot" :analysis="analysis" :server-running="!!hmrStatus?.fxserver_running" @setup="installScoutHmr" :position="cursorPos"
            :file="activeTab?.kind==='code' ? activeTab : null" :activity="activity"
            :dirty="tabs.some(t=>t.kind==='code' && !isScratch(t) && t.savedContent!==t.content)"
            :breaks="breakpoints[activeTab?.path??'']??[]" @toggle="toggleBreakpoint" @jump="editorRef?.jumpToLine($event)"
            @inspect="handleInspectCheckpointDiff" @open="openFileByPath" @refresh="refreshWorkspace" />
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
        <div class="dock-tabs" role="tablist" aria-label="Right panel" @keydown="onTabRowKeydown">
          <button
            role="tab"
            :aria-selected="rightTab === 'agent'"
            :tabindex="rightTab === 'agent' ? 0 : -1"
            :class="{ active: rightTab === 'agent' }"
            title="Chat with Scout about your RedM code"
            @click="rightTab = 'agent'"
          >
            <Sparkles :size="13" /> Scout
          </button>
          <button
            role="tab"
            :aria-selected="rightTab === 'inspector'"
            :tabindex="rightTab === 'inspector' ? 0 : -1"
            :class="{ active: rightTab === 'inspector' }"
            title="Details for the native, ped, object or control you clicked"
            @click="rightTab = 'inspector'"
          >
            <BookOpenText :size="13" /> RedLookup
          </button>
        </div>

        <RedLookupInspector
          v-show="rightTab === 'inspector'"
          :entry="selectedEntry"
          @insert="insertSnippet"
        />

        <ScoutAgentPanel
          v-if="agentOpened || (rightDockOpen && rightTab === 'agent')"
          @vue:mounted="agentOpened=true"
          v-show="rightTab === 'agent'"
          :workspace-root="agentScope?.path ?? (agentDraft ? null : workspaceRoot)"
          :review-root="workspaceRoot"
          :resource="agentScope" :resources="analysis?.resources"
          :target-name="agentTarget?.name || agentDraft" :draft="agentDraft"
          :visible="rightDockOpen && rightTab==='agent'"
          :full-scope="agentAllScripts" @scope="agentAllScripts=$event"
          :buffers="agentBuffers" :run="simResult" :disk="studioDiskRevision"
          :visual="agentVisual" :live="liveEvidence"
          :server-root="effectiveServerRoot"
          :active-file-path="activeTab?.kind === 'code' ? activeTab.path : null"
          :active-file-content="activeTab?.kind === 'code' ? activeTab.content : null"
          :selected-text="activeTab?.kind==='code'?cursorPos.selectedText:''"
          :active-diagnostics="activeTab?.kind==='code'?activeDiagnostics:[]"
          :pending-prompt="pendingAgentPrompt"
          @insert-code="insertSnippet"
          @open-file="openFileByPath"
          @inspect-checkpoint-diff="handleInspectCheckpointDiff"
          @files-edited="handleAgentEditedFiles"
          @open-settings="openSettingsTab"
          @consume-pending="pendingAgentPrompt = null"
          :live-reload-ready="!!hmrStatus?.companion_connected"
          @reload-in-game="reloadScoutChangesInGame"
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
          title="Show the problems in this file"
          @click="bottomPanelOpen = true; bottomTab = 'diagnostics'"
        >
          <AlertCircle :size="11" /> {{ errorCount }} <span class="status-word">{{ errorCount===1?'error':'errors' }}</span>
          <AlertTriangle :size="11" class="status-gap" /> {{ warnCount }} <span class="status-word">{{ warnCount===1?'warning':'warnings' }}</span>
        </button>
        <span v-if="activeFileTypeLabel" class="muted">{{ activeFileTypeLabel }}</span>
        <button v-if="liveStatus?.id" class="status-btn ok" @click="showTools('Live Debug')">
          Live · {{ liveStatus.phase }} {{ liveStatus.pause?.line ?? '' }}
        </button>
        <!-- Persistent Server / RedM / Console controls whenever a server or linked script is open -->
        <template v-if="effectiveServerRoot">
          <button
            type="button"
            class="status-btn"
            :class="{ ok: hmrStatus?.fxserver_running }"
            :title="hmrStatus?.fxserver_running ? 'Stop the server on this PC' : 'Start the server on this PC'"
            @click="toggleFxServer(); bottomPanelOpen = true; bottomTab = 'hmr'"
          >
            <span class="status-dot" :class="{ on: hmrStatus?.fxserver_running }"></span>
            {{ hmrStatus?.fxserver_running ? 'Server Running' : 'Start Server' }}
          </button>
          <button
            type="button"
            class="status-btn"
            title="Launch RedM client on your desktop"
            @click="launchRedmClient"
          >
            <MonitorPlay :size="11" /> RedM
          </button>
          <button
            type="button"
            class="status-btn"
            title="Show or hide the Server Console"
            @click="bottomPanelOpen = bottomTab === 'hmr' ? !bottomPanelOpen : true; bottomTab = 'hmr'"
          >
            <Terminal :size="11" /> Console
          </button>
        </template>
        <!-- The server runs an old copy of Live Reload (no or wrong token): one click updates it. -->
        <button
          v-if="hmrStatus?.companion_needs_update"
          type="button"
          class="status-btn"
          title="Your server's copy of Live Reload is out of date, so saves cannot reload in game. Click to update it, then restart your server."
          @click="installScoutHmr"
        >
          <span class="status-dot"></span>
          Update Live Reload
        </button>
        <!-- Shown once the Live Reload helper is on the server: before that there is nothing to connect to. -->
        <span
          v-else-if="hmrStatus && hmrInstalled"
          class="muted"
          :title="`Live Reload is listening on port ${hmrStatus.bridge_port}`"
        >
          <span class="status-dot" :class="{ on: hmrStatus.companion_connected }"></span>
          {{ hmrStatus.companion_connected ? 'Server connected' : 'Server not connected' }}
        </span>
      </div>
      <div class="status-right">
        <span v-if="cursorPos.selectedChars > 0" class="mono acc-sel">
          {{ cursorPos.selectedLines }} {{ cursorPos.selectedLines === 1 ? 'line' : 'lines' }},
          {{ cursorPos.selectedChars }} {{ cursorPos.selectedChars === 1 ? 'character' : 'characters' }} selected
        </span>
        <span v-if="activeTab?.kind === 'code'" class="mono">Ln {{ cursorPos.line }}, Col {{ cursorPos.col }}</span>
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
      :is-server="workspaceKind === 'server'"
      :is-resource="workspaceKind === 'resource'"
      :detected="analysis?.frameworks??[]" :installed="analysis?.resources.map(r=>r.name)??[]"
      @close="wizardOpen = false"
      @created="handleResourceCreated"
      @recipe="beginActivity"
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
    <ConfirmDialog />

    <Transition name="toast">
      <div
        v-if="toastMsg"
        class="scout-toast"
        :style="{ '--dock-space': rightDockOpen && rightTab === 'agent' && !mirrorLayout ? rightDockWidth + 'px' : '0px' }"
        :class="{ 'is-error': toastIsError }"
        :role="toastIsError ? 'alert' : 'status'"
        :aria-live="toastIsError ? 'assertive' : 'polite'"
      >
        <Scout :size="22" :mood="toastIsError ? 'lost' : 'copied'" />
        <span>{{ toastMsg }}</span>
        <button v-if="toastIsError" class="toast-dismiss" aria-label="Dismiss this message" @click="dismissToast">
          <X :size="13" />
        </button>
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
.tb-right { justify-content: flex-end; gap: 6px; min-width: max-content; }
.tb-srv-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 9px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--surface);
  color: var(--text2);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.tb-srv-btn:hover { background: var(--chip); color: var(--text); border-color: var(--acc-border); }
.tb-srv-btn.running { border-color: var(--ok-line); background: var(--ok-bg); color: var(--ok); }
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
.ws-kind-tag {
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--chip);
  color: var(--muted);
  border: 1px solid var(--line2);
  flex-shrink: 0;
}
.ws-kind-tag.server { color: var(--info); border-color: var(--info-line); background: var(--info-bg); }
.ws-kind-tag.resource { color: var(--ok); border-color: var(--ok-line); background: var(--ok-bg); }
.ws-chev { color: var(--muted); transition: transform 180ms var(--ease); flex-shrink: 0; }
.ws-switch.open .ws-chev { transform: rotate(180deg); }
.ws-menu {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  width: 344px;
  max-height: 74vh;
  overflow-y: auto;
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
.ws-sec-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 9px 4px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--muted);
}
.ws-clear-btn {
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 10px;
  cursor: pointer;
  padding: 1px 5px;
  border-radius: 4px;
}
.ws-clear-btn:hover { background: var(--chip); color: var(--text); }
.ws-row-wrap {
  display: flex;
  align-items: center;
  border-radius: 8px;
}
.ws-row-wrap .ws-item { flex: 1; min-width: 0; }
.ws-row-wrap.current { background: var(--acc-soft); }
.ws-row-wrap:hover { background: var(--chip); }
.ws-row-wrap .ws-item:hover { background: transparent; }
.ws-row-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  padding-right: 4px;
  opacity: 0.45;
  transition: opacity 140ms var(--ease);
}
.ws-row-wrap:hover .ws-row-actions { opacity: 1; }
.ws-act-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: 5px;
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.ws-act-btn:hover { background: var(--line); color: var(--text); }
.ws-act-btn.pinned { color: var(--acc); opacity: 1; }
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
.ws-item-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.ws-item-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--mono); font-size: 12px; }
.ws-item-sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 10.5px; color: var(--faint); }
.ws-row-kind {
  font-size: 9.5px;
  font-weight: 600;
  color: var(--muted);
  background: var(--subtle);
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 1px 5px;
  flex-shrink: 0;
}
.ws-kbd {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 10.5px;
  color: var(--muted);
}
.ws-cur { font-size: 10px; color: var(--acc); font-weight: 600; flex-shrink: 0; }
.ws-link-box {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 2px 4px 4px;
  padding: 7px 9px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text);
}
.ws-link-box.auto { border-color: var(--ok-line); background: var(--ok-bg); }
.ws-sub-hint {
  padding: 4px 9px;
  font-size: 11px;
  color: var(--muted);
  line-height: 1.4;
}
.ws-link-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 8px;
  border-radius: 6px;
  border: 1px solid var(--ok-line);
  background: var(--ok-bg);
  color: var(--ok);
  font-size: 11px;
  cursor: pointer;
}
.ws-link-pill.unlinked {
  border-color: var(--warn-line);
  background: var(--warn-bg);
  color: var(--warn);
}
.detected-top { display: flex; align-items: center; justify-content: space-between; gap: 6px; width: 100%; }
.proj-seg {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 3px;
  padding: 3px;
  margin-bottom: 6px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line);
}
.proj-seg button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 5px 6px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.proj-seg button.active {
  background: var(--surface);
  color: var(--text);
  box-shadow: inset 0 0 0 1px var(--line2);
}
.proj-script-bar {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 4px;
  margin-bottom: 6px;
}
.proj-mode-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 5px 8px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--surface);
  color: var(--text2);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.proj-mode-btn:hover { border-color: var(--acc-border); color: var(--text); }
.proj-res-list { display: flex; flex-direction: column; gap: 2px; }
.proj-res-row {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 3px 4px;
  border-radius: 7px;
}
.proj-res-row:hover { background: var(--chip); }
.proj-res-row.active { background: var(--acc-soft); }
.proj-res-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 5px;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 12px;
  text-align: left;
  cursor: pointer;
  padding: 2px 0;
}
.proj-res-ico { color: var(--acc); flex-shrink: 0; }
.proj-res-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--mono); font-size: 11.5px; }
.proj-vis-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 6px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: var(--surface);
  color: var(--text2);
  font-size: 10.5px;
  font-weight: 600;
  cursor: pointer;
  opacity: 0.72;
  flex-shrink: 0;
}
.proj-res-row:hover .proj-vis-btn { opacity: 1; }
.proj-vis-btn:hover { border-color: var(--acc-border); color: var(--acc); }
.proj-res-files {
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 1px;
  margin-bottom: 4px;
}
.proj-file-btn {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 4px 7px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--text2);
  font-size: 11.5px;
  text-align: left;
  cursor: pointer;
}
.proj-file-btn:hover { background: var(--chip); color: var(--text); }
.proj-file-btn.active { background: var(--acc-soft); color: var(--acc); }
.proj-file-rel { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--mono); font-size: 11px; }
.proj-sys-toggle {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 8px;
  padding: 5px 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 10.5px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  cursor: pointer;
}
.proj-sys-toggle:hover { color: var(--text); }
.proj-res-group.sys { opacity: 0.75; }
.mini-btn-text {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: var(--surface);
  color: var(--text2);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.mini-btn-text:hover { border-color: var(--acc-border); color: var(--text); }
.medium-seg {
  display: inline-flex;
  align-items: center;
  gap: 1px;
  padding: 2px;
  border-radius: 7px;
  background: var(--code);
  border: 1px solid var(--line2);
}
.medium-seg button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 5px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.medium-seg button:hover { color: var(--text); }
.medium-seg button.active { background: var(--surface); color: var(--text); box-shadow: inset 0 0 0 1px var(--line2); }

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

@media (max-width: 1500px) {
  .hmr-tail { display: none; }
}
@media (max-width: 1260px) {
  .cc-count, .run-label, .fw-badges { display: none; }
}
@media (max-width: 1080px) {
  .cc-label { position:absolute; width:1px; height:1px; clip-path:inset(50%); }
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
.run-btn:disabled:not(.busy) { opacity: 0.5; }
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
.main-grid.mirror > .sidebar { grid-column:5; }
.main-grid.mirror > .col-lhandle { grid-column:4; }
.main-grid.mirror > .col-rhandle { grid-column:2; }
.main-grid.mirror > .col-rdock { grid-column:1; }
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
  text-transform: uppercase;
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
.tab-strip { display: flex; align-items: center; gap: 2px; }
/* Drawn inside the tab: the strip scrolls and would clip a ring outside it. */
.tab:focus-visible { outline-offset: -2px; }
.tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 33px 5px 9px;
  min-height: 28px;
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
.tab-close { position:absolute; right:4px; width:24px; height:24px; display:grid; place-items:center; border: none; background: transparent; color: var(--faint); cursor: pointer; padding: 2px; border-radius: 4px; }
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
  /* Its own layer above the code: the bar's entry animation leaves a transform, and without this
     the code area (also transformed, later in the page) paints over the outline menu. */
  position: relative;
  z-index: 20;
  container: crumbbar / inline-size;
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
/* Every part of the trail can shrink (with "…"), so nothing is cut off and the outline menu,
   which hangs below the bar, is not clipped. */
.crumb-trail { flex: 1 1 auto; }
.crumb-actions { flex-shrink: 0; }
.crumb-sep { color: var(--faint); flex-shrink: 0; }
.crumb-seg {
  color: var(--muted);
  font-family: var(--mono);
  font-size: 11px;
  white-space: nowrap;
  min-width: 0;
  flex: 0 4 auto;
  overflow: hidden;
  text-overflow: ellipsis;
}
.crumb-seg.current { color: var(--text); font-weight: 500; flex: 0 0 auto; max-width: 45%; min-width: 5ch; }
/* A narrow editor (both side panels open on a small screen): the action buttons keep their icons
   and tooltips, and the trail drops the folder path before the file name. */
@container crumbbar (max-width: 760px) {
  .crumb-ctx { display: none; }
  .crumb-actions .crumb-pill > span:not(.crumb-count),
  .crumb-actions .medium-seg button > span { display: none; }
}
@container crumbbar (max-width: 480px) {
  .crumb-trail > .crumb-seg:not(.current),
  .crumb-trail > .path-sep { display: none; }
}
.crumb-ctx {
  flex-shrink: 0;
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
  min-width: 0;
  flex: 0 3 auto;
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
  min-width: 44px;
  overflow: hidden;
}
.outline-trigger > svg,
.outline-trigger .outline-count { flex-shrink: 0; }
.outline-trigger .sym-kind { flex-shrink: 0; }
.outline-trigger:hover,
.outline-trigger.active {
  background: var(--subtle);
  border-color: var(--line2);
  color: var(--text);
}
.outline-label {
  min-width: 3ch;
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
}
/* Drawn inside the box: the popover clips anything outside it. */
.outline-search:focus-visible { outline-offset: -2px; }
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
.mini-action:disabled { opacity: 0.5; }
.mini-action.danger { border-color: var(--err-line); color: var(--err); }
.panel-hide {
  position: sticky;
  right: -10px;
  margin: -4px -10px -4px 2px;
  align-self: stretch;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0 12px 0 10px;
  border: none;
  border-left: 1px solid var(--line);
  background: var(--bar);
  color: var(--muted);
  font-size: 11.5px;
  cursor: pointer;
  flex-shrink: 0;
}
.panel-hide:hover { color: var(--text); background: var(--subtle); }
.panel-hide:focus-visible { outline: 2px solid var(--acc-border); outline-offset: -2px; }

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
.diag-main {
  flex: 1 1 auto;
  min-width: 0;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 0;
  border: none;
  border-radius: 4px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.diag-sev {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-family: var(--mono);
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 4px;
  font-weight: 600;
}
.diag-code { color: var(--faint); font-size: 10.5px; }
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
.sim-status { display: inline-flex; align-items: center; gap: 5px; }
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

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
.sim-hmr { color: var(--ok); }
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
  border-radius: 4px;
  padding: 2px 4px;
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
@media (max-width: 1080px) { .status-word { position:absolute; width:1px; height:1px; overflow:hidden; clip-path:inset(50%) } }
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
  right: calc(18px + var(--dock-space));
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
  max-width: min(520px, calc(100vw - 36px - var(--dock-space)));
}
.scout-toast span { overflow-wrap: anywhere; }
.search-undo-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  font-size: 12px;
  color: var(--text2);
}
.search-undo-row span { flex: 1; min-width: 0; }
.search-undo-btn { font-size: 12px; font-weight: 600; color: var(--acc); padding: 2px 6px; border: none; border-radius: 6px; background: transparent; cursor: pointer; }
.search-undo-btn:hover { background: var(--acc-soft, var(--subtle)); }
.search-undo-x { display: grid; place-items: center; width: 20px; height: 20px; padding: 0; border: none; border-radius: 5px; background: transparent; color: var(--text3, var(--text2)); cursor: pointer; }
.search-undo-x:hover { background: var(--line2); color: var(--text); }
.scout-toast.is-error {
  pointer-events: auto;
  border-radius: 14px;
  border-color: var(--warn);
  padding: 9px 10px 9px 14px;
  line-height: 1.4;
}
.toast-dismiss {
  flex: none;
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  padding: 0;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--text2);
  cursor: pointer;
}
.toast-dismiss:hover { background: var(--subtle); color: var(--text); }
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
