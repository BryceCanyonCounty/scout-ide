<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import {
  LayoutDashboard,
  MapPin,
  Workflow,
  Database,
  PanelsTopLeft,
  Keyboard,
  Boxes,
  Sparkles,
  FileCode2,
  Copy,
  Check,
  Eye,
  Columns2,
  Code2,
  Package,
  Layers,
  ChevronDown,
  ChevronRight,
  Plus,
  Save,
} from 'lucide-vue-next';
import ActivityStudio from './ActivityStudio.vue'
import StudioStart from './StudioStart.vue'
import GeneratedFilesNotice from './GeneratedFilesNotice.vue'
import {mapStudioState} from '@/components/map/mapStudioModel'
import {interaction,activityRequest} from '@/composables/useResourceProject'
import { flowStudioState } from '@/components/flow/flowModel';
import CodeMirrorEditor from '@/components/editor/CodeMirrorEditor.vue';
import {
  backend,
  friendlyError,
  type Diagnostic,
  type RedLookupEntry,
  type ResourceInfo,
  type SymbolResolution,
} from '@/composables/useBackend';
import {
  RESOURCE_PARTS,
  partCounts,
  partEnabled,
  partOutputs,
  plannedResourceWrites,
  generatedChanged,
  resourceName,
  framework,
  assembledFiles,
  resourcePath,
  resourceIsExisting,
  hasUnsavedChanges,
  lastSavedAt,
  startDraftResource,
  type ResourcePartId,
} from '@/composables/useResourceProject';

export type StudioViewMode = 'visual' | 'split' | 'code';

const props = defineProps<{
  canUndo?:boolean;
  hasOriginal?:boolean
  part: ResourcePartId;
  viewMode: StudioViewMode;
  resources: ResourceInfo[];
  resourceFiles?: Array<{ name: string; path: string; relPath: string; context: string }>;
  preferredFilePath?: string | null;
  preferredLine?: number | null;
  allResourcesMode?: boolean;
  diskRevision?: number;
  diskTab: (path:string)=>{content:string; savedContent:string}|undefined;
  workspaceRoot: string | null;
  saving?: boolean;
  /**
   * Asked before "New" throws away the parts on screen to start another draft. Return false
   * (or a promise of false) to stay on the current resource. Picking an existing resource
   * goes through the `bind` event instead, so the parent decides there.
   */
  confirmDiscard?: () => boolean | Promise<boolean>;
}>();

const emit = defineEmits<{
  (e: 'update:part', v: ResourcePartId): void;
  (e:'scan',r:ResourceInfo):void
  (e:'practice'):void
  (e:'original'):void
  (e: 'update:viewMode', v: StudioViewMode): void;
  (e: 'ask-scout', part: ResourcePartId, source?: 'play' | 'live'): void;
  (e: 'open-files', files: Array<{ path: string; name: string; content: string; context: string }>): void;
  (e: 'jump',target:{filePath:string;line:number}):void;
  (e: 'open-disk-file', path: string): void;
  (e:'edit-disk-file',path:string,content:string,disk:string):void;
  (e:'save-disk-file',path:string):void;
  (e: 'select-symbol', entry: RedLookupEntry): void;
  (e: 'select-all-resources'): void;
  (e: 'bind', resource: ResourceInfo): void;
  (e: 'undo'): void;
  (e: 'save'): void;
}>();

const menuOpen = ref(false);
const showSystemRes = ref(false);
const draftName = ref('');
const draftError = ref<string | null>(null);
const switchBtn = ref<HTMLButtonElement | null>(null);
const menuEl = ref<HTMLElement | null>(null);

const SYSTEM_RES = new Set([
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

const customResources = computed(() =>
  props.resources.filter((r) => !SYSTEM_RES.has(r.name.toLowerCase()))
);
const systemResources = computed(() =>
  props.resources.filter((r) => SYSTEM_RES.has(r.name.toLowerCase()))
);

function pickAllResources() {
  closeMenu(true);
  emit('select-all-resources');
}

async function createDraft() {
  const name = draftName.value.trim();
  if (!name) return;
  draftError.value = null;
  try {
    if (props.confirmDiscard && !(await props.confirmDiscard())) return;
    startDraftResource(name);
    draftName.value = '';
    closeMenu(true);
  } catch (err) {
    // The menu stays open with the name still in the box, so the user can try again.
    console.error('[Resource Studio] could not start draft', err);
    draftError.value = `Could not start ${name}. ${friendlyError(err)}`;
    menuOpen.value = true;
  }
}

function pickResource(r: ResourceInfo) {
  closeMenu(true);
  emit('bind', r);
}

function renameDraft(ev: Event) {
  const v = (ev.target as HTMLInputElement).value.replace(/[^a-zA-Z0-9_-]/g, '_');
  resourceName.value = v;
}

function shortPath(p: string): string {
  if (props.workspaceRoot && p.startsWith(props.workspaceRoot)) {
    const rel = p.slice(props.workspaceRoot.length).replace(/^[\\/]/, '');
    return `${props.workspaceRoot.split(/[\\/]/).pop()}/${rel.replace(/\\/g, '/')}`;
  }
  return p.replace(/\\/g, '/');
}

const fileNotice = ref<InstanceType<typeof GeneratedFilesNotice> | null>(null)
// The timestamp belongs to this session. A clean Studio design loaded from disk
// is already saved, even before the user makes the first edit in this session.
const importedWithoutSave = computed(() => resourceIsExisting.value && !lastSavedAt.value);
const statusLabel = computed(() => {
  if (props.saving) return 'Saving…'
  if (!resourcePath.value) return 'Draft';
  if (fileNotice.value?.needsReview) return hasUnsavedChanges.value ? 'Unsaved · Check files' : 'Check files'
  if (hasUnsavedChanges.value) return 'Unsaved changes';
  if (importedWithoutSave.value) return 'Existing resource';
  return 'Saved';
});
const statusTone = computed(() => {
  if (!resourcePath.value) return 'tone-draft';
  if (props.saving || fileNotice.value?.needsReview || importedWithoutSave.value || hasUnsavedChanges.value) return 'tone-pending';
  return 'tone-ok';
});
const statusTitle = computed(() => {
  if (props.saving) return 'Saving the design and its files.'
  if (fileNotice.value?.needsReview) return 'Expand the file warning to review the code before saving.'
  if (!resourcePath.value) return 'This draft is in Scout. Choose Save to Folder to review the new files.'
  if (hasUnsavedChanges.value) return 'This design has changes to review before saving.'
  if (resourceIsExisting.value) return 'Imported script. Studio can update mapped fields in the original files. Check the changes before saving.'
  return `Studio saved to ${shortPath(resourcePath.value)}. Server and game checks are separate.`
})
const saveTitle = computed(() =>
  resourcePath.value
    ? resourceIsExisting.value
      ? `Review changes to ${shortPath(resourcePath.value)}, including any edits to your Lua, manifest and scout/ files.`
      : `Review changes to ${shortPath(resourcePath.value)}`
    : 'Review the files for a new resource folder'
)

/** Closes the resource picker. Pass true to hand the keyboard back to the button that opened it. */
function closeMenu(returnFocus = false) {
  if (!menuOpen.value) return;
  menuOpen.value = false;
  draftError.value = null;
  if (returnFocus) switchBtn.value?.focus();
}
function onWindowClick() {
  closeMenu();
}
onMounted(() => window.addEventListener('click', onWindowClick));
onBeforeUnmount(() => window.removeEventListener('click', onWindowClick));

// Opening the picker moves the keyboard into it: onto the current resource, or the first thing in it.
watch(menuOpen, async (open) => {
  if (!open) return;
  await nextTick();
  const start =
    menuEl.value?.querySelector<HTMLElement>('.res-item.current') ??
    menuEl.value?.querySelector<HTMLElement>('button, input');
  start?.focus();
});

function onMenuKeydown(ev: KeyboardEvent) {
  if (ev.key !== 'Escape' || !menuOpen.value) return;
  ev.preventDefault();
  ev.stopPropagation();
  closeMenu(true);
}

/** Leaving the picker with Tab closes it, so it never stays open behind the keyboard. */
function onAnchorFocusOut(ev: FocusEvent) {
  const next = ev.relatedTarget as Node | null;
  if (next && !(ev.currentTarget as HTMLElement).contains(next)) closeMenu();
}

const ICONS: Record<ResourcePartId, unknown> = {
  overview: LayoutDashboard,
  map: MapPin,
  logic: Workflow,
  database: Database,
  interface: PanelsTopLeft,
  prompts: Keyboard,
  assets: Boxes,
};

const activeDef = computed(() => RESOURCE_PARTS.find((p) => p.id === props.part) ?? RESOURCE_PARTS[0]);
// Overview / Prompts / Assets already render their own code previews inline — Split/Code add nothing there.
const hasRealDiskFiles = computed(() => Boolean(resourcePath.value && props.resourceFiles?.length));
const developer=ref(false)
const useClassic=ref(false)
const prefKey=computed(()=> 'scout:studio:detail:'+(resourcePath.value||props.workspaceRoot+'/'+resourceName.value))
function setDetail(value:boolean){
  developer.value=value
  try{localStorage.setItem(prefKey.value,value?'developer':'guided')}catch{/* Storage may be disabled. */}
}
watch(prefKey,(key,previous)=>{
  useClassic.value=false
  try{
    const saved=localStorage.getItem(key)
    developer.value=saved==='developer'||(saved===null&&!!previous&&localStorage.getItem(previous)==='developer'&&previous.endsWith('/'+resourceName.value))
  }catch{developer.value=false}
},{immediate:true})
watch(()=>props.part,()=>{useClassic.value=false})
watch(()=>mapStudioState.placementRequest,()=>{emit('update:part','map');emit('update:viewMode','visual')})
watch(()=>mapStudioState.assetRequest,()=>{emit('update:part','assets');emit('update:viewMode','visual')})
watch(activityRequest,()=>{useClassic.value=false;emit('update:part','overview');emit('update:viewMode','visual')})
const guidedArea=computed(()=>props.part==='overview'||!!interaction.value&&['prompts','interface','database','logic'].includes(props.part))
const supportsCodeView = computed(
  () => !!interaction.value || hasRealDiskFiles.value || !['overview', 'prompts', 'assets'].includes(props.part)
);
const effectiveView = computed<StudioViewMode>(() => (supportsCodeView.value ? props.viewMode : 'visual'));
// Show the complete planned files for drafts. A saved file and a proposed
// version can be compared without replacing an editor buffer.
const previewFiles = computed(() => {
  if (hasRealDiskFiles.value && resourceIsExisting.value && !generatedChanged.value) return []
  return plannedResourceWrites('', '/').map(f => ({path:f.path.slice(1), content:f.content}))
})
const previewPath = ref('')
const previewOnly = computed(() => !hasRealDiskFiles.value || !!previewPath.value)
const previewFile = computed(() =>
  previewFiles.value.find(f => f.path === previewPath.value) ??
  partOutputs(props.part).map(p => previewFiles.value.find(f => f.path === p)).find(Boolean) ??
  previewFiles.value[0]
)
const codeLines = computed(() => (previewFile.value?.content ?? '').split('\n'))
const outputLabel = (part: ResourcePartId) => {
  if (resourceIsExisting.value && !generatedChanged.value && !interaction.value) {
    return part === 'map' || part === 'logic' ? 'Mapped Lua fields' : 'Imported files'
  }
  return partOutputs(part).join(' · ')
}
const fileSummary = computed(() => {
  if (hasRealDiskFiles.value) {
    const count = props.resourceFiles!.length
    return `${count} indexed ${count === 1 ? 'file' : 'files'}. Review source changes before saving.`
  }
  return `${previewFiles.value.length} generated files. Preview the full export in Code.`
})
watch([() => props.part, resourcePath, () => props.preferredFilePath], () => {previewPath.value = ''})
watch(previewFiles, files => {
  if (!files.some(f => f.path === previewPath.value)) previewPath.value = ''
})
const copied = ref(false);

// Real editable CodeMirror file backing Studio Split / Code when working on an existing resource
const activeDiskFilePath = ref<string>('');
const diskRaw=ref('');
const loadedPath=ref('');
const diskError=ref('');
const documentTab=computed(()=>props.diskTab(activeDiskFilePath.value));
const activeDiskSavedContent=computed(()=>documentTab.value?.savedContent??diskRaw.value.replace(/\r\n/g,'\n'));
const activeDiskContent=computed({
  get:()=>documentTab.value?.content??activeDiskSavedContent.value,
  set:(content:string)=>{
    if (loadedPath.value===activeDiskFilePath.value) emit('edit-disk-file',loadedPath.value,content,diskRaw.value);
  },
});
const diskDiagnostics = ref<Diagnostic[]>([]);
const diskSymbols = ref<SymbolResolution[]>([]);
const diskFileDirty = computed(() => activeDiskContent.value !== activeDiskSavedContent.value);
const diskReady = computed(() => !!loadedPath.value && loadedPath.value === activeDiskFilePath.value)
const shownFile = computed(() => previewOnly.value ? 'preview:' + (previewFile.value?.path ?? '') : activeDiskFilePath.value)
const selectedLine = ref(0)
const selectedMark = ref<HTMLElement>()
const sourceTip = ref('')
const highlighted = computed(() => {
  if (!selectedLine.value) return null
  const i = selectedLine.value - 1
  return {
    before: codeLines.value.slice(0, i).join('\n') + (i ? '\n' : ''),
    line: codeLines.value[i],
    after: '\n' + codeLines.value.slice(i+1).join('\n'),
  }
})
function clearJump() {
  selectedLine.value = 0
  sourceTip.value = ''
}
watch([() => props.part, resourcePath, () => previewFile.value?.content], clearJump, {flush:'sync'})
async function showStage({line,side}:{line:number;side:'client'|'server'}) {
  const file=resourceIsExisting.value ? 'scout/'+side+'.lua' : side+'/main.lua'
  const code = side==='server' ? assembledFiles.value.serverLua : assembledFiles.value.clientLua
  const preview=previewFiles.value.find(f=>f.path===file)
  emit('update:viewMode','split')
  if (preview) {
    chooseFile('preview:'+file)
    selectedLine.value = line
    await nextTick()
    selectedMark.value?.scrollIntoView({block:'center',inline:'nearest'})
    selectedMark.value?.focus({preventScroll:true})
    return
  }
  const disk = props.resourceFiles?.find(f=>f.relPath.replace(/\\/g,'/').toLowerCase()===file)
  if(!disk){
    sourceTip.value='The generated file is missing. Review the export before using this source link.'
    return
  }
  clearJump()
  previewPath.value = ''
  activeDiskFilePath.value=disk.path
  await loadDiskFileIntoPane(disk.path)
  if(activeDiskFilePath.value!==disk.path||!diskReady.value)return
  if(activeDiskContent.value!==code.replace(/\r\n/g,'\n')){
    sourceTip.value='This file differs from the design. Check the saved code before following a step.'
    return
  }
  pendingJumpLine=line
  flushPendingJump()
}
function chooseFile(value: string) {
  clearJump()
  if (value.startsWith('preview:')) {
    previewPath.value = value.slice(8)
    return
  }
  previewPath.value = ''
  activeDiskFilePath.value = value
  void loadDiskFileIntoPane(value)
}
const diskEditorRef = ref<InstanceType<typeof CodeMirrorEditor> | null>(null);
let pendingJumpLine: number | null = null;

function flushPendingJump() {
  if (!pendingJumpLine) return;
  const ln = pendingJumpLine;
  // The editor mounts with the Split pane, so give it a frame to exist and take the new text.
  void nextTick(() => {
    window.setTimeout(() => {
      if (diskEditorRef.value) {
        diskEditorRef.value.jumpToLine(ln);
        pendingJumpLine = null;
      }
    }, 60);
  });
}
let inspectTimer: number | null = null;
let inspection = 0

async function inspectActiveDiskFile(path: string, content: string) {
  const id = ++inspection
  const current = () => id === inspection && path === activeDiskFilePath.value && content === activeDiskContent.value
  if (!path || !path.toLowerCase().endsWith('.lua')) {
    diskDiagnostics.value = [];
    diskSymbols.value = [];
    return;
  }
  try {
    const res = await backend.inspectLuaFile(path, content);
    if (!current()) return
    diskDiagnostics.value = res.diagnostics;
    diskSymbols.value = res.symbols;
  } catch {
    if (!current()) return
    diskDiagnostics.value = [];
    diskSymbols.value = [];
  }
}

function scheduleInspectDiskFile() {
  if (inspectTimer) window.clearTimeout(inspectTimer);
  inspectTimer = window.setTimeout(() => {
    void inspectActiveDiskFile(activeDiskFilePath.value, activeDiskContent.value);
  }, 220);
}

function pickBestDiskFileForPart(partId: ResourcePartId): string {
  const list = props.resourceFiles ?? [];
  if (!list.length) return '';
  if (interaction.value || !resourceIsExisting.value) {
    for (const rel of partOutputs(partId)) {
      const match = list.find(f => f.relPath.toLowerCase().replace(/\\/g, '/') === rel)
      if (match) return match.path
    }
  }
  if (partId === 'overview') {
    return list.find((f) => f.relPath.toLowerCase() === 'fxmanifest.lua')?.path ?? list[0].path;
  }
  if (partId === 'interface') {
    return list.find((f) => f.relPath.toLowerCase().endsWith('.html'))?.path ?? list[0].path;
  }
  if (partId === 'database') {
    return (
      list.find((f) => f.relPath.toLowerCase().endsWith('.sql'))?.path ??
      list.find((f) => f.relPath.toLowerCase().startsWith('server/'))?.path ??
      list[0].path
    );
  }
  return (
    list.find((f) => f.relPath.toLowerCase().startsWith('client/') && f.relPath.toLowerCase().endsWith('.lua'))?.path ??
    list.find((f) => f.relPath.toLowerCase().endsWith('.lua') && f.relPath.toLowerCase() !== 'fxmanifest.lua')?.path ??
    list[0].path
  );
}

let diskReadId=0;
async function loadDiskFileIntoPane(path: string) {
  const id=++diskReadId;
  diskError.value='';
  if (loadedPath.value!==path) {
    loadedPath.value=''
    diskDiagnostics.value=[]
    diskSymbols.value=[]
  }
  if (!path) return;
  try {
    const text=await backend.readFile(path);
    if (id!==diskReadId || activeDiskFilePath.value!==path) return;
    diskRaw.value=text;
    loadedPath.value=path;
    void inspectActiveDiskFile(path, activeDiskContent.value);
  } catch (e) {
    if (id!==diskReadId || activeDiskFilePath.value!==path) return;
    loadedPath.value='';
    diskError.value=String(e);
  }
}

watch(documentTab,(tab,old)=>{
  if (old && !tab && activeDiskFilePath.value) void loadDiskFileIntoPane(activeDiskFilePath.value);
});

watch(activeDiskContent, () => {
  if (hasRealDiskFiles.value && activeDiskFilePath.value) {
    scheduleInspectDiskFile();
  }
});

watch(
  [() => props.preferredFilePath, () => props.preferredLine],
  ([next, line]) => {
    if (next && props.resourceFiles?.some((f) => f.path === next)) {
      previewPath.value = ''
      pendingJumpLine = line ?? null;
      if (activeDiskFilePath.value === next && !diskFileDirty.value && activeDiskContent.value) {
        flushPendingJump();
      } else {
        activeDiskFilePath.value = next;
        void loadDiskFileIntoPane(next).then(flushPendingJump);
      }
    }
  },
  { immediate: true }
);

function saveActiveDiskFile() {
  if (activeDiskFilePath.value && documentTab.value) emit('save-disk-file',activeDiskFilePath.value);
}

watch(
  [() => props.resourceFiles, () => props.part],
  ([files, partId]) => {
    if (!files?.length) {
      activeDiskFilePath.value = '';
      return;
    }
    const stillValid = files.some((f) => f.path === activeDiskFilePath.value);
    const nextPath = stillValid && diskFileDirty.value ? activeDiskFilePath.value : pickBestDiskFileForPart(partId);
    if (nextPath !== activeDiskFilePath.value) {
      activeDiskFilePath.value = nextPath;
      void loadDiskFileIntoPane(nextPath);
    }
  },
  { immediate: true }
);

watch(
  () => props.diskRevision,
  () => {
    if (activeDiskFilePath.value && !diskFileDirty.value) {
      void loadDiskFileIntoPane(activeDiskFilePath.value);
    }
  }
);

const copyFailed = ref(false);

async function copyCode() {
  try {
    const content = previewOnly.value ? previewFile.value?.content : diskReady.value ? activeDiskContent.value : undefined
    if (content === undefined) return
    await navigator.clipboard.writeText(content);
    copyFailed.value = false;
    copied.value = true;
    window.setTimeout(() => (copied.value = false), 1200);
  } catch {
    copyFailed.value = true;
    window.setTimeout(() => (copyFailed.value = false), 2400);
  }
}

function openAsFiles() {
  if (hasRealDiskFiles.value && props.resourceFiles?.length) {
    for (const rf of props.resourceFiles.slice(0, 4)) {
      emit('open-disk-file', rf.path);
    }
    return;
  }
  const f = assembledFiles.value;
  emit('open-files', [
    { path: `${f.res}/fxmanifest.lua`, name: 'fxmanifest.lua', content: f.fxmanifest, context: 'manifest' },
    { path: `${f.res}/config.lua`, name: 'config.lua', content: f.configLua, context: 'shared' },
    { path: `${f.res}/client/main.lua`, name: 'main.lua', content: f.clientLua, context: 'client' },
    { path: `${f.res}/server/main.lua`, name: 'main.lua', content: f.serverLua, context: 'server' },
  ]);
}
</script>

<template>
  <div class="studio" :class="[`view-${effectiveView}`, { 'parts-compact': effectiveView === 'split' }]">
    <!-- Resource identity + approach switcher (one resource, three ways to build it) -->
    <header class="st-head">
      <div class="st-id">
        <div class="res-anchor" @click.stop @keydown="onMenuKeydown" @focusout="onAnchorFocusOut">
          <button
            ref="switchBtn"
            type="button"
            class="res-switch"
            :class="{ open: menuOpen }"
            title="Choose which resource you are editing"
            aria-haspopup="dialog"
            :aria-expanded="menuOpen"
            @click="menuOpen = !menuOpen"
          >
            <span class="res-ico">
              <Layers v-if="allResourcesMode" :size="16" aria-hidden="true" />
              <Package v-else :size="16" aria-hidden="true" />
            </span>
            <span class="res-text">
              <strong class="res-name">{{ hasOriginal?'Practice · ':'' }}{{ allResourcesMode ? 'All Resources' : resourceName || 'untitled_resource' }}</strong>
              <small class="res-path">{{ allResourcesMode ? `${customResources.length || resources.length} scripts in server` : resourcePath ? shortPath(resourcePath) : 'Not saved yet' }}</small>
            </span>
            <ChevronDown :size="14" class="res-chev" aria-hidden="true" />
          </button>
          <Transition name="res-pop">
            <div v-if="menuOpen" ref="menuEl" class="res-menu" role="dialog" aria-label="Choose a resource">
              <button v-if="resourcePath && !allResourcesMode" type="button" class="res-item"
                :disabled="saving" @click="closeMenu(true);emit('practice')">Make a practice copy…</button>
              <button v-if="hasOriginal" type="button" class="res-item" :disabled="saving"
                @click="closeMenu(true);emit('original')">Return to original</button>
              <template v-if="resources.length > 1">
                <button
                  type="button"
                  class="res-item all-item"
                  :class="{ current: allResourcesMode }"
                  @click="pickAllResources"
                >
                  <Layers :size="13" aria-hidden="true" />
                  <span class="res-item-name">All Resources (Server)</span>
                  <span class="res-item-cat">{{ customResources.length || resources.length }} scripts</span>
                  <Check v-if="allResourcesMode" :size="13" class="res-check" aria-hidden="true" />
                </button>
              </template>
              <div class="res-sec">Your scripts</div>
              <div v-if="!workspaceRoot" class="res-empty">Open your server folder to edit the resources in it.</div>
              <div v-else-if="!resources.length" class="res-empty">No resources in this folder yet.</div>
              <div v-else class="res-list">
                <button
                  v-for="r in customResources"
                  :key="r.path"
                  type="button"
                  class="res-item"
                  :class="{ current: !allResourcesMode && r.path === resourcePath }"
                  :title="r.path"
                  :aria-current="!allResourcesMode && r.path === resourcePath ? 'true' : undefined"
                  @click="pickResource(r)"
                >
                  <Package :size="13" aria-hidden="true" />
                  <span class="res-item-name">{{ r.name }}</span>
                  <span v-if="r.category" class="res-item-cat">{{ r.category }}</span>
                  <Check v-if="!allResourcesMode && r.path === resourcePath" :size="13" class="res-check" aria-hidden="true" />
                </button>
                <template v-if="systemResources.length">
                  <button
                    type="button"
                    class="res-sys-toggle"
                    @click="showSystemRes = !showSystemRes"
                  >
                    <ChevronDown v-if="showSystemRes" :size="11" />
                    <ChevronRight v-else :size="11" />
                    <span>Default / System ({{ systemResources.length }})</span>
                  </button>
                  <template v-if="showSystemRes">
                    <button
                      v-for="r in systemResources"
                      :key="r.path"
                      type="button"
                      class="res-item sys"
                      :class="{ current: !allResourcesMode && r.path === resourcePath }"
                      :title="r.path"
                      @click="pickResource(r)"
                    >
                      <Package :size="12" aria-hidden="true" />
                      <span class="res-item-name">{{ r.name }}</span>
                      <Check v-if="!allResourcesMode && r.path === resourcePath" :size="13" class="res-check" aria-hidden="true" />
                    </button>
                  </template>
                </template>
              </div>
              <div class="res-sec">Or start something new</div>
              <form class="res-new" @submit.prevent="createDraft">
                <input
                  v-model="draftName"
                  aria-label="Name for the new resource"
                  placeholder="new_resource_name"
                  spellcheck="false"
                  autocomplete="off"
                />
                <button type="submit" :disabled="!draftName.trim()"><Plus :size="13" aria-hidden="true" /> New</button>
              </form>
              <p v-if="draftError" class="res-error" role="alert">{{ draftError }}</p>
              <template v-if="!resourceIsExisting">
                <div class="res-sec">Rename this draft</div>
                <input
                  :value="resourceName"
                  class="res-rename"
                  spellcheck="false"
                  aria-label="Resource name"
                  @input="renameDraft"
                  @keydown.enter="closeMenu(true)"
                />
              </template>
            </div>
          </Transition>
        </div>

        <span class="res-status" :class="statusTone" :title="statusTitle">
          <span class="dot" aria-hidden="true"></span>{{ statusLabel }}
        </span>

        <select v-if="!interaction && (developer||useClassic||!guidedArea)" v-model="framework" class="st-select" aria-label="Framework" title="Framework this resource is built for">
          <option value="feather">Feather</option>
          <option value="vorp">VORP</option>
          <option value="bcc">BCC</option>
          <option value="rsg">RSG</option>
          <option value="standalone">Standalone</option>
        </select>
        <select
          v-if="(!interaction && (developer||useClassic||!guidedArea)) || (useClassic && part==='database')"
          v-model="flowStudioState.dbDriver"
          class="st-select"
          aria-label="Database library"
          title="Database library this resource uses"
        >
          <option value="oxmysql">oxmysql</option>
          <option value="feather-mysql">Feather MySQL</option>
          <option value="feathersql">FeatherSQL (legacy, unverified)</option>
        </select>
      </div>

      <div v-if="supportsCodeView" class="st-approach" role="group" aria-label="How do you want to build?">
        <button
          type="button"
          :class="{ active: effectiveView === 'visual' }"
          :aria-pressed="effectiveView === 'visual'"
          title="Build visually"
          @click="emit('update:viewMode', 'visual')"
        >
          <Eye :size="13" aria-hidden="true" /> Visual
        </button>
        <button
          type="button"
          :class="{ active: effectiveView === 'split' }"
          :aria-pressed="effectiveView === 'split'"
          title="The visual builder and its code, side by side"
          @click="emit('update:viewMode', 'split')"
        >
          <Columns2 :size="13" aria-hidden="true" /> Split
        </button>
        <button
          type="button"
          :class="{ active: effectiveView === 'code' }"
          :aria-pressed="effectiveView === 'code'"
          title="See the exact code this part produces"
          @click="emit('update:viewMode', 'code')"
        >
          <Code2 :size="13" aria-hidden="true" /> Code
        </button>
      </div>

      <div class="st-actions">
        <button v-if="canUndo" type="button" class="st-btn" :disabled="saving || hasUnsavedChanges"
          :title="hasUnsavedChanges?'Resolve draft changes before restoring files':'Restore all files in the last Studio save'" @click="emit('undo')">Undo save</button>
        <button type="button" class="st-btn ai" title="Ask Scout to work on this part" @click="emit('ask-scout', part)">
          <Sparkles :size="13" aria-hidden="true" /> Ask Scout
        </button>
        <button
          type="button"
          class="st-btn"
          title="Open this resource's files in the editor to change them by hand"
          @click="openAsFiles"
        >
          <FileCode2 :size="13" aria-hidden="true" /> Open Files
        </button>
        <button
          type="button"
          class="st-btn save"
          :class="{ pending: hasUnsavedChanges }"
          :disabled="saving"
          :aria-busy="saving"
          :title="saveTitle"
          @click="emit('save')"
        >
          <Save :size="13" aria-hidden="true" /> {{ saving ? 'Saving…' : resourcePath ? 'Save' : 'Save to Folder' }}
        </button>
      </div>
    </header>

    <GeneratedFilesNotice
      ref="fileNotice"
      v-if="!allResourcesMode && resourcePath && workspaceRoot"
      :key="resourcePath"
      :root="workspaceRoot"
      :disk-revision="diskRevision"
      :disk-tab="diskTab"
      :saving="saving"
      @open="emit('open-disk-file', $event)"
    />
    <div class="st-body">
      <!-- Parts outline -->
      <nav class="st-parts" aria-label="Resource parts">
        <div class="st-parts-label">Parts of <span>{{ resourceName || 'this resource' }}</span></div>
        <button
          v-for="p in RESOURCE_PARTS"
          :key="p.id"
          type="button"
          class="st-part"
          :class="{ active: part === p.id, dim: !partEnabled[p.id] }"
          :title="`${p.label} · ${p.hint}. ${outputLabel(p.id)}.`"
          :aria-current="part === p.id ? 'page' : undefined"
          @click="emit('update:part', p.id)"
        >
          <component :is="ICONS[p.id]" :size="15" class="st-part-ico" aria-hidden="true" />
          <span class="st-part-text">
            <strong>{{ p.label }}</strong>
            <small>{{ p.hint }}</small>
          </span>
          <span v-if="partCounts[p.id] !== null" class="st-count">{{ partCounts[p.id] }}</span>
        </button>

        <div class="st-flow-note">
          <div class="st-note-row">
            <span class="st-note-k">{{ activeDef.label }} · source</span>
            <span class="st-note-v">{{ outputLabel(part) }}</span>
          </div>
          <div class="st-note-foot">
            <span class="dot" aria-hidden="true"></span>{{ fileSummary }}
          </div>
        </div>
      </nav>

      <!-- Visual stage (kept mounted in Code view so maps / canvases never reset) -->
      <section v-show="effectiveView !== 'code'" class="st-stage">
        <div v-if="guidedArea" class="detail-nav" role="group" aria-label="Studio detail">
          <button type="button" :aria-pressed="!developer&&!useClassic" @click="setDetail(false);useClassic=false">Guided</button>
          <button type="button" :aria-pressed="developer&&!useClassic" @click="setDetail(true);useClassic=false">Developer</button>
          <button v-if="!(interaction && part==='interface')" type="button" :aria-pressed="useClassic" @click="useClassic=!useClassic">
            {{ part==='overview'?'Files & assembly':part==='logic'?'Custom graph':part==='database'?'Custom tables':'Extra prompts' }}
          </button>
        </div>
        <div class="st-stage-body">
          <ActivityStudio @stage="showStage" :root="workspaceRoot" :disk-revision="diskRevision" v-if="guidedArea&&!useClassic&&interaction" @jump="emit('jump',$event)" :developer="developer" :part="part"
            @navigate="emit('update:part',$event)" @ask="emit('ask-scout',part,$event)" @save="emit('save')" />
          <StudioStart v-else-if="part==='overview'&&!useClassic" :developer="developer" :resources="resources" :confirm-discard="confirmDiscard"
            @navigate="emit('update:part',$event)" @scan="emit('scan',$event)" @practice="emit('practice')" @classic="useClassic=true" @ask="emit('ask-scout',part)" />
          <slot v-else />
        </div>
      </section>

      <!-- Live code pane: edits the real file on disk for existing resources, or previews generated code for drafts -->
      <aside v-if="effectiveView !== 'visual'" class="st-code">
        <div class="st-code-head">
          <FileCode2 :size="13" aria-hidden="true" />
          <select
            class="st-file-select"
            :value="shownFile"
            aria-label="Select resource file to edit or preview"
            @change="chooseFile(($event.target as HTMLSelectElement).value)"
          >
            <optgroup v-if="hasRealDiskFiles" label="Files in this resource">
              <option v-for="rf in resourceFiles" :key="rf.path" :value="rf.path">{{ rf.relPath }}</option>
            </optgroup>
            <optgroup v-if="previewFiles.length" label="Generated preview">
              <option v-for="rf in previewFiles" :key="rf.path" :value="'preview:'+rf.path">{{ rf.path }}</option>
            </optgroup>
          </select>
          <span v-if="previewOnly" class="st-preview">Preview</span>
          <span v-else-if="!diskReady" class="st-preview">{{ diskError ? 'Unavailable' : 'Loading' }}</span>
          <span v-else-if="diskFileDirty" class="st-dirty-dot" title="Ctrl+S saves this file">Unsaved</span>
          <span v-else class="st-preview">On disk</span>
          <button
            v-if="!previewOnly && diskReady && diskFileDirty"
            type="button"
            class="st-mini-save"
            title="Save this file to disk (Ctrl+S)"
            @click="saveActiveDiskFile"
          >
            Save
          </button>
          <span class="st-copy-note" role="status">{{ copied ? 'Copied' : copyFailed ? 'Could not copy' : '' }}</span>
          <button
            type="button"
            class="st-icon"
            :title="copied ? 'Copied' : 'Copy this code'"
            :disabled="previewOnly ? !previewFile : !diskReady"
            aria-label="Copy this code"
            @click="copyCode"
          >
            <Check v-if="copied" :size="13" aria-hidden="true" />
            <Copy v-else :size="13" aria-hidden="true" />
          </button>
        </div>
        <div v-if="!previewOnly" class="st-code-body real-edit">
          <p v-if="!loadedPath || loadedPath!==activeDiskFilePath" role="status">{{ diskError || 'Loading file…' }}</p>
          <CodeMirrorEditor
            v-else
            :key="activeDiskFilePath"
            ref="diskEditorRef"
            v-model="activeDiskContent"
            :file-path="activeDiskFilePath"
            :workspace-root="workspaceRoot"
            :diagnostics="diskDiagnostics"
            :symbols="diskSymbols"
            :word-wrap="true"
            @save="saveActiveDiskFile"
            @select-symbol="emit('select-symbol', $event)"
          />
        </div>
        <div v-else class="st-code-body">
          <div class="st-gutter">
            <span v-for="(_, i) in codeLines" :key="i">{{ i + 1 }}</span>
          </div>
          <pre class="st-pre"><code v-if="highlighted">{{ highlighted.before }}<mark ref="selectedMark" tabindex="-1">{{ highlighted.line }}</mark>{{ highlighted.after }}</code><code v-else>{{ previewFile?.content }}</code></pre>
        </div>
        <div class="st-code-foot" role="status">
          {{ sourceTip || (previewOnly ? 'Generated preview. Review the changes with Save.' : 'Ctrl+S saves this file. Visual edits have their own review.') }}
        </div>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.studio {
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg);
}
.st-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 10px;
  padding: 7px 12px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
  flex-shrink: 0;
}
.st-id {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 1 1 250px;
  flex-wrap: wrap;
  min-width: 0;
}
.st-kicker {
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--muted);
}
.st-name {
  min-width: 120px;
  max-width: 230px;
  flex: 0 1 200px;
  height: 26px;
  padding: 0 8px;
  border-radius: 7px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--text);
  font-family: var(--mono);
  font-size: 13px;
  font-weight: 600;
  transition: border-color 140ms var(--ease), background 140ms var(--ease);
}
.st-name:hover { background: var(--chip); }
.st-name:focus { border-color: var(--acc-border); background: var(--code); }
.st-select {
  height: 26px;
  padding: 0 6px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text2);
  font-size: 11.5px;
  flex-shrink: 0;
}
.st-approach {
  display: inline-flex;
  padding: 2px;
  gap: 2px;
  border-radius: 9px;
  background: var(--code);
  border: 1px solid var(--line);
  flex-shrink: 0;
}
.st-approach button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  padding: 0 11px;
  border: none;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  transition: background 160ms var(--ease), color 160ms var(--ease);
}
.st-approach button:hover:not(:disabled) { color: var(--text); }
.st-approach button:disabled { opacity: 0.35; }
.st-approach button.active {
  background: var(--surface);
  color: var(--text);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.3), inset 0 0 0 1px var(--line2);
}
.st-actions { display: flex; gap: 6px; flex: 0 1 auto; justify-content: flex-end; flex-wrap: wrap; }

/* ---------- Resource switcher: always obvious WHICH resource you're editing ---------- */
.res-anchor { position: relative; flex: 0 1 220px; min-width: 130px; max-width: 240px; }
.res-switch {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  max-width: 100%;
  padding: 3px 9px 3px 4px;
  border-radius: 10px;
  border: 1px solid var(--line2);
  background: var(--surface);
  color: var(--text);
  cursor: pointer;
  text-align: left;
  overflow: hidden;
}
.res-switch:hover,
.res-switch.open { border-color: var(--acc-border); box-shadow: 0 0 0 3px var(--acc-soft); }
.res-ico {
  width: 30px;
  height: 30px;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  background: var(--acc-soft);
  color: var(--acc);
  border: 1px solid var(--acc-border);
}
.res-text { display: flex; flex-direction: column; min-width: 0; line-height: 1.2; }
.res-name {
  font-family: var(--mono);
  font-size: 13.5px;
  font-weight: 700;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.res-path {
  font-size: 10.5px;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.res-chev { color: var(--muted); flex-shrink: 0; transition: transform 180ms var(--ease); }
.res-switch.open .res-chev { transform: rotate(180deg); }
.res-menu {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  z-index: 90;
  width: 330px;
  padding: 6px;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  transform-origin: top left;
}
.res-sec {
  padding: 8px 8px 4px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--muted);
}
.res-empty { padding: 6px 8px 8px; font-size: 11.5px; color: var(--muted); }
.res-list { max-height: 260px; overflow-y: auto; display: flex; flex-direction: column; gap: 1px; }
.res-item.all-item { margin-bottom: 4px; border: 1px solid var(--line2); background: var(--subtle); font-weight: 600; }
.res-item.sys { opacity: 0.72; }
.res-sys-toggle {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 6px;
  padding: 4px 8px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 10px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  cursor: pointer;
}
.res-sys-toggle:hover { color: var(--text); }
.res-item {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 8px;
  border-radius: 8px;
  border: none;
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.res-item:hover { background: var(--chip); }
.res-item.current { background: var(--acc-soft); font-weight: 600; }
.res-item-name { flex: 1; min-width: 0; font-family: var(--mono); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.res-item-cat { font-size: 10.5px; color: var(--muted); }
.res-check { color: var(--acc); }
.res-new { display: flex; gap: 6px; padding: 2px 4px 6px; }
.res-new input,
.res-rename {
  flex: 1;
  min-width: 0;
  height: 28px;
  padding: 0 9px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-family: var(--mono);
  font-size: 12px;
}
.res-rename { width: calc(100% - 8px); margin: 0 4px 6px; }
.res-new input:focus,
.res-rename:focus { border-color: var(--acc-border); }
.res-new input:focus-visible,
.res-rename:focus-visible,
.res-new button:focus-visible,
.res-switch:focus-visible,
.st-select:focus-visible,
.st-approach button:focus-visible,
.st-btn:focus-visible,
.st-icon:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.res-item:focus-visible,
.st-part:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: -2px;
}
.res-error {
  margin: 0 4px 6px;
  padding: 6px 8px;
  border-radius: 7px;
  background: var(--err-bg);
  border: 1px solid var(--err-line);
  color: var(--err);
  font-size: 11.5px;
  line-height: 1.4;
  overflow-wrap: anywhere;
}
.st-copy-note { font-size: 10.5px; color: var(--muted); }
.res-new button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0 10px;
  border-radius: 7px;
  border: none;
  background: var(--acc);
  color: var(--on-acc);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.res-pop-enter-active { transition: opacity 140ms var(--ease), transform 180ms var(--spring); }
.res-pop-leave-active { transition: opacity 100ms var(--ease), transform 100ms var(--ease); }
.res-pop-enter-from,
.res-pop-leave-to { opacity: 0; transform: scale(0.97) translateY(-4px); }

.res-status {
  display: inline-flex;
  align-items: center;
  height: 22px;
  padding: 0 9px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
  border: 1px solid var(--line2);
  color: var(--muted);
}
.res-status .dot { margin-right: 6px; }
.res-status.tone-draft { color: var(--warn); border-color: var(--warn-line); background: var(--warn-bg); }
.res-status.tone-draft .dot { background: var(--warn); }
.res-status.tone-pending { color: var(--warn); border-color: var(--warn-line); background: var(--warn-bg); }
.res-status.tone-pending .dot { background: var(--warn); animation: res-blink 1.6s var(--ease) infinite; }
.res-status.tone-ok { color: var(--ok); border-color: var(--ok-line); background: var(--ok-bg); }
@keyframes res-blink { 50% { opacity: 0.35; } }

.st-btn.save {
  background: var(--acc);
  border-color: var(--acc);
  color: var(--on-acc);
}
.st-btn.save:hover:not(:disabled) { filter: brightness(1.08); border-color: var(--acc); }
.st-btn.save.pending { box-shadow: 0 0 0 3px var(--acc-soft); }

/* ---------- Stage breadcrumb: "you are editing X of Y" ---------- */
.st-crumb {
  height: 28px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 12px;
  border-bottom: 1px solid var(--line);
  background: var(--bg);
  font-size: 11.5px;
  white-space: nowrap;
  overflow: hidden;
}
.st-crumb-res {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-family: var(--mono);
  font-weight: 600;
  color: var(--acc);
}
.st-crumb-sep { color: var(--faint); }
.st-crumb-part { font-weight: 600; color: var(--text); }
.st-crumb-to { margin-left: 6px; color: var(--muted); font-family: var(--mono); font-size: 10.5px; overflow: hidden; text-overflow: ellipsis; }
.detail-nav{display:flex;gap:4px;align-items:center;flex-wrap:wrap;padding:6px 12px;border-bottom:1px solid var(--line);background:var(--surface)}
.detail-nav button{font:inherit;font-size:13px;color:var(--text2);padding:6px 10px;background:transparent;border:1px solid transparent;border-radius:6px;cursor:pointer}
.detail-nav button[aria-pressed=true]{color:var(--text);background:var(--chip);border-color:var(--line2)}
.detail-nav button:hover{color:var(--accent)}
.detail-nav button:focus-visible{outline:2px solid var(--accent);outline-offset:1px}
.st-stage-body { position: relative; flex: 1; min-height: 0; overflow: hidden; }
.st-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 26px;
  padding: 0 10px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.st-btn:hover { border-color: var(--acc-border); }
.st-btn.ai {
  background: var(--acc-soft);
  border-color: var(--acc-border);
  color: var(--acc);
}

.st-body {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}
.st-parts {
  width: 228px;
  flex-shrink: 0;
  padding: 10px 8px;
  border-right: 1px solid var(--line);
  background: var(--bar);
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow-y: auto;
  transition: width 220ms var(--ease);
}
.st-parts-label {
  padding: 2px 8px 6px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.st-parts-label span { color: var(--acc); text-transform: none; letter-spacing: 0; font-family: var(--mono); }
.st-part {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 9px;
  border-radius: 9px;
  border: none;
  background: transparent;
  color: var(--text2);
  text-align: left;
  cursor: pointer;
  transition: background 140ms var(--ease), color 140ms var(--ease);
}
.st-part:hover { background: var(--chip); color: var(--text); }
.st-part.active { background: var(--acc-soft); color: var(--text); }
.st-part.active::before {
  content: '';
  position: absolute;
  left: 0;
  top: 8px;
  bottom: 8px;
  width: 3px;
  border-radius: 0 3px 3px 0;
  background: var(--acc);
}
.st-part.dim { color: var(--muted); }
.st-part-ico { flex-shrink: 0; color: var(--muted); }
.st-part.active .st-part-ico { color: var(--acc); }
.st-part-text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.st-part-text strong { font-size: 12.5px; font-weight: 600; }
.st-part-text small {
  font-size: 10.5px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.st-count {
  min-width: 20px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--code);
  border: 1px solid var(--line2);
  font-family: var(--mono);
  font-size: 10px;
  text-align: center;
  color: var(--text2);
}
.st-flow-note {
  margin-top: auto;
  padding: 10px;
  border-radius: 9px;
  background: var(--code);
  border: 1px solid var(--line);
  font-size: 11px;
  line-height: 1.45;
  color: var(--muted);
}
.st-flow-note strong { color: var(--text); }
.st-note-row { display: flex; flex-direction: column; gap: 2px; }
.st-note-k { font-size: 10px; font-weight: 700; letter-spacing: 0.05em; text-transform: uppercase; color: var(--faint); }
.st-note-v { font-family: var(--mono); font-size: 11px; color: var(--text); overflow-wrap: anywhere; }
.st-note-foot { margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--line); }
.dot {
  display: inline-block;
  width: 6px;
  height: 6px;
  margin-right: 5px;
  border-radius: 50%;
  background: var(--ok);
  vertical-align: middle;
}

.st-stage {
  flex: 1;
  min-width: 0;
  min-height: 0;
  position: relative;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}
.st-stage-body > :deep(*) { animation: stage-in 220ms var(--ease) both; }
@keyframes stage-in {
  from { opacity: 0; transform: translateY(4px); }
  to { opacity: 1; transform: none; }
}

.st-code {
  position: relative;
  z-index: 5;
  flex: 0 0 auto;
  width: 34%;
  min-width: 300px;
  max-width: 560px;
  display: flex;
  flex-direction: column;
  border-left: 1px solid var(--line);
  background: var(--code);
  animation: code-in 220ms var(--ease) both;
}
.view-code .st-code { width: auto; max-width: none; flex: 1 1 auto; border-left: none; }
.parts-compact .st-parts { width: 86px; padding: 5px 3px; }
.parts-compact .st-part-text small,
.parts-compact .st-count,
.parts-compact .st-flow-note,
.parts-compact .st-parts-label { display: none; }
.parts-compact .st-part { flex-direction: column; gap: 3px; padding: 7px 1px; text-align: center; }
.parts-compact .st-part-text strong { font-size: 11px; line-height: 1.32; }
@keyframes code-in {
  from { opacity: 0; transform: translateX(10px); }
  to { opacity: 1; transform: none; }
}
.st-code-head {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--line);
  color: var(--muted);
  font-size: 11.5px;
}
.st-code-file { flex: 1; font-family: var(--mono); color: var(--text2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.st-file-select {
  flex: 1;
  min-width: 0;
  background: var(--subtle);
  border: 1px solid var(--line2);
  border-radius: 5px;
  color: var(--text);
  font-family: var(--mono);
  font-size: 11px;
  padding: 2px 6px;
}
.st-dirty-dot {
  font-size: 10px;
  font-weight: 700;
  color: var(--warn);
}
.st-mini-save {
  border: 1px solid var(--ok-line);
  background: var(--ok-bg);
  color: var(--ok);
  border-radius: 5px;
  padding: 2px 7px;
  font-size: 10.5px;
  font-weight: 600;
  cursor: pointer;
}
.st-code-body.real-edit {
  padding: 0;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}
.st-code-body.real-edit > * {
  flex: 1;
  min-height: 0;
}
.st-tree-wrap {
  max-height: 240px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.st-preview { font-size: 12px; color: var(--text2); white-space: nowrap; }
.st-icon {
  display: inline-flex;
  padding: 4px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.st-icon:hover { background: var(--chip); color: var(--text); }
.st-code-body {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: auto;
  font-family: var(--mono);
  font-size: 12px;
  line-height: 1.6;
}
.st-gutter {
  position: sticky;
  left: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  padding: 10px 10px 10px 12px;
  color: var(--muted);
  opacity: 0.55;
  user-select: none;
  background: var(--code);
}
.st-files-sec {
  margin-top: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.st-files-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-height: 210px;
  overflow-y: auto;
}
.st-file-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 8px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--text2);
  font-size: 11.5px;
  text-align: left;
  cursor: pointer;
}
.st-file-row:hover {
  background: var(--chip);
  color: var(--text);
}
.st-file-rel {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--mono);
  font-size: 11px;
}
.st-file-ctx {
  font-size: 9px;
  font-weight: 700;
  color: var(--muted);
  background: var(--subtle);
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 0 4px;
  flex-shrink: 0;
}
.st-pre {
  margin: 0;
  padding: 10px 14px 10px 4px;
  color: var(--text);
  white-space: pre;
}
.st-pre mark { color:var(--text);background:var(--subtle);outline:2px solid var(--accent); }
.st-code-foot {
  padding: 6px 10px;
  border-top: 1px solid var(--line);
  font-size: 10.5px;
  color: var(--muted);
}

@media (max-width: 1180px) {
  .st-parts { width: 86px; padding: 5px 3px; }
  .st-head { gap: 5px; padding: 5px 8px; }
  .st-id {flex-basis: 195px;}
  .st-part-text small, .st-count, .st-flow-note, .st-parts-label, .st-files-sec { display: none; }
  .st-part { flex-direction: column; gap: 3px; padding: 7px 1px; text-align: center; }
  .st-part-text strong { font-size: 11px; line-height: 1.32; }
  .st-kicker { display: none; }
}
</style>
