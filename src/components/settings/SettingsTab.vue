<script setup lang="ts">
import SupportReport from './SupportReport.vue';
import { refreshReferenceCatalog, referenceBusy as syncing, referenceError } from '@/composables/useReferenceCatalog';
import LocalModelChoice from './LocalModelChoice.vue';
import { computed, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue';
import {
  Cpu,
  KeyRound,
  Brain,
  Sparkles,
  Palette,
  BookOpenText,
  Play,
  Square,
  RefreshCw,
  Eye,
  EyeOff,
  Trash2,
  Plus,
  Check,
  Zap,
  FileText,
  X,
  Keyboard,
  RotateCcw,
  Download,
  ArrowUpCircle,
  ListChecks,
  FolderOpen,
  GitBranch,
} from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import ModelPicker from '@/components/settings/ModelPicker.vue';
import { ACCENT_SWATCHES, prefs } from '@/composables/usePreferences';
import {
  BUILTIN_CANVAS_SHORTCUTS,
  eventToShortcutString,
  getShortcutKeys,
  isSafeShortcut,
  keybindingOverrides,
  resetAllShortcuts,
  resetShortcut,
  setShortcutKeys,
  shortcutClash,
  SHORTCUT_CATALOG,
  type ShortcutActionId,
} from '@/composables/useKeybindings';
import {
  appUpdate,
  checkForAppUpdate,
  downloadAppUpdate,
  installAppUpdate,
  retryAppUpdate,
} from '@/composables/useAppUpdate';
import {
  agentConfig,
  anyModelConfigured,
  BYOK_PRESETS,
  cancelLocalModelInstall,
  canListCloudModels,
  cloudModelMissing,
  cloudModelOptions,
  cloudModels,
  enabledSkillNames,
  installLocalModel,
  loadSlmInstallPlan,
  providerHasKey,
  savedKeyProviders,
  keySaveError,
  forgetSavedKey,
  selectByokProvider,
  localModelInstalled,
  localModelBusy,
  localModelName,
  localModelStarting,
  localModelChange,
  startLocalModel,
  stopLocalModel,
  memories,
  providerHealth,
  refreshAgentHealth,
  refreshCloudModels,
  refreshMemoryAndSkills,
  scoutMdText,
  skills,
  slmInstall,
  slmStatus,
  toggleSkillEnabled,
  type ByokProvider,
} from '@/composables/useAgentConfig';
import {
  backend,
  friendlyError,
  gitRemoteState,
  type GitSetupInfo,
  isTauriRuntime,
  type SessionSummary,
  type ResourceInfo,
  type HmrStatus,
  type RedLookupStats,
  type ScoutSkill,
} from '@/composables/useBackend';

export type SettingsSection =
  | 'setup'
  | 'ai'
  | 'memory'
  | 'skills'
  | 'editor'
  | 'shortcuts'
  | 'livereload'
  | 'redlookup'
  | 'updates';

const props = defineProps<{
  initialSection?: SettingsSection;
  stats: RedLookupStats | null;
  workspaceRoot: string | null;
  resources?: ResourceInfo[];
  autoHmrOnSave: boolean;
  hmrStatus?: HmrStatus | null;
  hmrInstalled?: boolean;
}>();

const emit = defineEmits<{
  (e: 'stats-updated', stats: RedLookupStats): void;
  (e: 'toggle-auto-hmr', val: boolean): void;
  (e: 'install-hmr'): void;
  (e: 'open-git-setup', view?: 'setup' | 'scripts'): void;
  (e: 'open-folder'): void;
  (e: 'toast', msg: string): void;
}>();

const section = ref<SettingsSection>(props.initialSection ?? 'setup');
watch(
  () => props.initialSection,
  (next) => {
    if (next) section.value = next;
  }
);

// ── Setup overview ──────────────────────────────────────────────────────────
// One list of everything Scout IDE connects to, what state each is in, and the
// single next action. The first unfinished item gets the only filled button.
const gitInfo = ref<GitSetupInfo | null>(null);
async function loadGitInfo() {
  if (!props.workspaceRoot) {
    gitInfo.value = null;
    return;
  }
  try {
    gitInfo.value = await backend.gitSetupInfo(props.workspaceRoot);
  } catch {
    gitInfo.value = null;
  }
}
watch(
  () => [props.workspaceRoot, section.value] as const,
  ([, sec]) => {
    if (sec === 'setup') loadGitInfo();
  },
  { immediate: true }
);

const folderName = computed(() => props.workspaceRoot?.split(/[\\/]/).filter(Boolean).pop() ?? '');
// Same reading as the Ship screen: a copy of someone else's repository, or an address with no owner/repo,
// is not "connected".
const gitRemote = computed(() => gitRemoteState(gitInfo.value, props.workspaceRoot));
const gitMakingOwn = ref(false);
async function makeGitRepoOwn() {
  if (!props.workspaceRoot || gitMakingOwn.value) return;
  gitMakingOwn.value = true;
  try {
    await backend.gitMakeOwn(props.workspaceRoot);
    emit('toast', 'Done. Their history stays here, so you can still get their updates. Now connect your own repository.');
    emit('open-git-setup');
  } catch (err) {
    emit('toast', `Could not make this folder your own. ${friendlyError(err)}`);
  } finally {
    gitMakingOwn.value = false;
    void loadGitInfo();
  }
}
const liveReloadConnected = computed(() => Boolean(props.hmrStatus?.companion_connected));
const lookupTotal = computed(() => props.stats?.total ?? 0);

interface SetupItem {
  id: string;
  icon: Component;
  title: string;
  status: string;
  done: boolean;
  action: string;
  run: () => void;
  /** A second, quieter action shown before the main one. */
  extra?: { label: string; run: () => void };
}

const setupItems = computed<SetupItem[]>(() => {
  const hasFolder = Boolean(props.workspaceRoot);
  const git = gitInfo.value;

  let modelStatus = 'Scout needs a model to answer. Use the built-in one, or add your own API key.';
  if (localModelInstalled.value) modelStatus = `${localModelName.value} is available on this PC.`;
  else if (anyModelConfigured.value) modelStatus = `Using ${BYOK_PRESETS[agentConfig.byokProvider].label} with your key.`;

  let gitStatus = 'Keep a history of your changes and back your work up to GitHub.';
  let gitAction = 'Set Up';
  let gitRun: () => void = () => emit('open-git-setup');
  let gitExtra: SetupItem['extra'];
  const remote = gitRemote.value;
  if (!hasFolder) gitStatus = 'Open a folder first, then connect it to GitHub.';
  else if (git && !git.git_installed) gitStatus = 'Git is not installed on this PC yet. Setup shows you where to get it.';
  else if (remote.foreign) {
    gitStatus = `This folder is a copy of ${remote.foreignName}. You can't publish your changes there.`;
    if (git?.workspace_is_repo_root) {
      gitAction = gitMakingOwn.value ? 'Working…' : 'Make It Your Own';
      gitRun = makeGitRepoOwn;
      gitExtra = { label: 'One Repository per Script', run: () => emit('open-git-setup', 'scripts') };
    }
  } else if (remote.connected) {
    gitStatus = `Connected to ${remote.shortName}.`;
    gitAction = 'Open';
  } else if (git?.is_git_repo) {
    gitStatus = 'Changes are tracked on this PC, but not backed up to GitHub yet.';
    gitAction = remote.unusable ? 'Set Up' : 'Connect';
  }

  let reloadStatus = 'See saved changes in game without relogging. Needs a small helper resource on your server.';
  if (liveReloadConnected.value) reloadStatus = 'Connected to your server. Saved changes show up in game.';
  else if (props.hmrInstalled) reloadStatus = 'The helper is on your server. Start the server to connect.';

  return [
    {
      id: 'folder',
      icon: FolderOpen,
      title: 'Your server folder',
      status: hasFolder
        ? `Working in ${folderName.value}.`
        : 'Open your RedM server or resource folder so Scout can see your files.',
      done: hasFolder,
      action: hasFolder ? 'Change' : 'Open Folder',
      run: () => emit('open-folder'),
    },
    {
      id: 'model',
      icon: Sparkles,
      title: 'A model for Scout',
      status: modelStatus,
      done: anyModelConfigured.value,
      action: anyModelConfigured.value ? 'Manage' : 'Set Up',
      run: () => (section.value = 'ai'),
    },
    {
      id: 'git',
      icon: GitBranch,
      title: 'Git & GitHub',
      status: gitStatus,
      done: remote.connected,
      action: gitAction,
      run: gitRun,
      extra: gitExtra,
    },
    {
      id: 'reload',
      icon: Zap,
      title: 'Live Reload',
      status: reloadStatus,
      done: liveReloadConnected.value,
      action: liveReloadConnected.value ? 'Manage' : 'Set Up',
      run: () => (section.value = 'livereload'),
    },
    {
      id: 'data',
      icon: BookOpenText,
      title: 'RedLookup data',
      status:
        lookupTotal.value > 0
          ? `${lookupTotal.value.toLocaleString()} natives, objects, peds and more, ready offline.`
          : 'The reference for natives, objects and peds has not been loaded yet.',
      done: lookupTotal.value > 0,
      action: lookupTotal.value > 0 ? 'Manage' : 'Get Data',
      run: () => (section.value = 'redlookup'),
    },
  ];
});
const setupDoneCount = computed(() => setupItems.value.filter((i) => i.done).length);
const nextSetupId = computed(() => setupItems.value.find((i) => !i.done)?.id ?? null);

const MEMORY_KINDS: Array<{ value: string; label: string }> = [
  { value: 'fact', label: 'Fact' },
  { value: 'framework', label: 'Framework' },
  { value: 'pitfall', label: 'Gotcha' },
  { value: 'schema', label: 'Database' },
  { value: 'preference', label: 'Preference' },
];
function memoryKindLabel(value: string) {
  return MEMORY_KINDS.find((k) => k.value === value)?.label ?? value;
}

const showKey = ref(false);
const generatingStubs = ref(false);
const customDataDir = ref(props.stats?.source_dir ?? '');
// Stats can arrive after this tab opens; fill the folder in once, without overwriting what was typed.
watch(
  () => props.stats?.source_dir,
  (dir) => {
    if (dir && !customDataDir.value.trim()) customDataDir.value = dir;
  }
);

// Memory form
const memFilter = ref('');
const newMemCategory = ref('fact');
const newMemTitle = ref('');
const newMemContent = ref('');

// Skill viewer & creator
const previewSkill = ref<ScoutSkill | null>(null);
const creatingSkill = ref(false);
const newSkillName = ref('');
const newSkillDesc = ref('');
const newSkillBody = ref('# Custom RedM Skill\n\n1. Describe your server conventions or patterns here.\n');

// Keyboard Shortcut Recorder
const shortcutFilter = ref('');
const recordingAction = ref<ShortcutActionId | null>(null);

const filteredShortcuts = computed(() => {
  const q = shortcutFilter.value.trim().toLowerCase();
  if (!q) return SHORTCUT_CATALOG;
  return SHORTCUT_CATALOG.filter(
    (s) =>
      s.label.toLowerCase().includes(q) ||
      s.category.toLowerCase().includes(q) ||
      getShortcutKeys(s.id).toLowerCase().includes(q)
  );
});

/** Why the last key press was not accepted. Shown under the row being recorded. */
const recordingNote = ref('');
/** Removes the listeners of the recording in progress. Null when nothing is being recorded. */
let stopCapture: (() => void) | null = null;

/**
 * End the recording without changing anything. While recording, every key press in the whole
 * window is captured, so this must run on every way out: Esc, a click elsewhere, another row,
 * another Settings page, the window losing focus, and Settings closing.
 */
function stopRecordingShortcut() {
  stopCapture?.();
  stopCapture = null;
  recordingAction.value = null;
  recordingNote.value = '';
}

function startRecordingShortcut(id: ShortcutActionId, click: MouseEvent) {
  const sameRow = recordingAction.value === id;
  stopRecordingShortcut();
  if (sameRow) return; // a second click on the row being recorded cancels it

  const button = click.currentTarget as HTMLElement | null;
  const label = SHORTCUT_CATALOG.find((s) => s.id === id)?.label ?? 'Shortcut';
  const defaultKeys = SHORTCUT_CATALOG.find((s) => s.id === id)?.defaultKeys ?? '';
  recordingAction.value = id;

  const onKey = (ev: KeyboardEvent) => {
    // Tab still moves on, so the keyboard is never stuck on this row.
    if (ev.key === 'Tab' && !ev.ctrlKey && !ev.altKey && !ev.metaKey) return stopRecordingShortcut();
    ev.preventDefault();
    ev.stopPropagation();
    if (ev.key === 'Escape') return stopRecordingShortcut();
    const combo = eventToShortcutString(ev);
    if (!combo) return; // only Ctrl, Shift or Alt so far: keep waiting for the key
    if (!isSafeShortcut(combo)) {
      recordingNote.value = `${combo} is used for typing, so it cannot be a shortcut by itself. Hold Ctrl or Alt as well, or use a key from F1 to F12.`;
      return;
    }
    const clash = shortcutClash(id, combo);
    if (clash) {
      recordingNote.value = `${combo} is already used for "${clash}". Press different keys.`;
      return;
    }
    if (combo.toLowerCase() === defaultKeys.toLowerCase()) resetShortcut(id);
    else setShortcutKeys(id, combo);
    stopRecordingShortcut();
    emit('toast', `${label} is now ${combo}.`);
  };
  const onPointer = (ev: PointerEvent) => {
    const onThisRow = button && ev.target instanceof Node && button.contains(ev.target);
    if (!onThisRow) stopRecordingShortcut();
  };
  window.addEventListener('keydown', onKey, true);
  window.addEventListener('pointerdown', onPointer, true);
  window.addEventListener('blur', stopRecordingShortcut);
  stopCapture = () => {
    window.removeEventListener('keydown', onKey, true);
    window.removeEventListener('pointerdown', onPointer, true);
    window.removeEventListener('blur', stopRecordingShortcut);
  };
}

function resetOneShortcut(id: ShortcutActionId, label: string, defaultKeys: string) {
  stopRecordingShortcut();
  resetShortcut(id);
  emit('toast', `${label} is back to ${defaultKeys}.`);
}

function resetEveryShortcut() {
  stopRecordingShortcut();
  resetAllShortcuts();
  emit('toast', 'All shortcuts are back to their defaults.');
}

watch(section, stopRecordingShortcut);
onBeforeUnmount(stopRecordingShortcut);

const filteredMemories = computed(() => {
  const q = memFilter.value.trim().toLowerCase();
  if (!q) return memories.value;
  return memories.value.filter(
    (m) =>
      m.title.toLowerCase().includes(q) ||
      m.content.toLowerCase().includes(q) ||
      m.category.toLowerCase().includes(q)
  );
});

/** The model field was opened: make sure the live list is loading (it may not be, while the built-in model is active). */
function loadCloudModelsIfNeeded() {
  const stale = cloudModels.provider !== agentConfig.byokProvider || cloudModels.status === 'idle' || cloudModels.status === 'error';
  if (stale && canListCloudModels.value && cloudModels.status !== 'loading') refreshCloudModels();
}

// ── App updates ─────────────────────────────────────────────────────────────
const updateBusy = computed(() => ['checking', 'downloading', 'installing'].includes(appUpdate.status));
const updateHeadline = computed(() => {
  switch (appUpdate.status) {
    case 'checking':
      return 'Checking for updates…';
    case 'available':
      return `Version ${appUpdate.version} is available`;
    case 'downloading':
      return `Downloading version ${appUpdate.version}…`;
    case 'ready':
      return `Version ${appUpdate.version} is ready. Restart to finish.`;
    case 'installing':
      return 'Installing the update…';
    case 'current':
      return 'You have the newest version.';
    case 'error':
      return updateError.value.headline;
    default:
      return 'Scout IDE checks for updates by itself when it starts.';
  }
});
const updatePercent = computed(() =>
  appUpdate.total > 0 ? Math.min(100, Math.round((appUpdate.received / appUpdate.total) * 100)) : 0
);
/** An error's first sentence is the headline; the rest explains it on the line below. */
const updateError = computed(() => {
  const text = appUpdate.error;
  const end = text.indexOf('. ');
  return end > 0 ? { headline: text.slice(0, end + 1), detail: text.slice(end + 2) } : { headline: text, detail: '' };
});

/** "You have version 0.1.0 · Last checked 10:41 PM": the installed version sits with the update controls. */
const updateDetail = computed(() =>
  [
    appUpdate.currentVersion ? `You have version ${appUpdate.currentVersion}` : '',
    appUpdate.lastChecked
      ? `Last checked ${new Date(appUpdate.lastChecked).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}`
      : '',
  ]
    .filter(Boolean)
    .join(' · ')
);

async function openLogsFolder() {
  try {
    await backend.openLogsFolder();
  } catch (err) {
    emit('toast', `Could not open the logs folder. ${friendlyError(err)}`);
  }
}

watch(
  () => section.value === 'updates',
  (open) => (appUpdate.pageOpen = open),
  { immediate: true }
);
onBeforeUnmount(() => (appUpdate.pageOpen = false));

// ── Built-in model: one-click install ───────────────────────────────────────
function formatBytes(n: number) {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${Math.round(n / 1e6)} MB`;
  return `${Math.max(1, Math.round(n / 1e3))} KB`;
}

const modelDownloadable = computed(() => slmInstall.plan?.model_downloadable ?? true);
/** There is something Install can fetch (unknown until the plan loads, so assume yes). */
const canInstallLocalModel = computed(() => {
  if (slmStatus.value?.custom || localModelBusy.value) return false;
  const plan = slmInstall.plan;
  if (!plan) return true;
  return Boolean(plan.runtime || plan.model);
});
const installSize = computed(() => {
  const plan = slmInstall.plan;
  if (!plan) return '';
  const total = (plan.runtime?.size ?? 0) + (plan.model?.size ?? 0);
  return total > 0 ? formatBytes(total) : '';
});
const installPercent = computed(() => {
  const p = slmInstall.progress;
  return p && p.total > 0 ? Math.min(100, Math.round((p.received / p.total) * 100)) : 0;
});
const installLine = computed(() => {
  const p = slmInstall.progress;
  if (!p) return 'Getting ready…';
  const what = p.part === 'model' ? 'the model' : 'the runtime';
  if (p.phase === 'verifying') return `Checking ${what} downloaded correctly…`;
  if (p.phase === 'unpacking') return 'Unpacking the runtime…';
  if (p.phase === 'done') return `Finished ${what}.`;
  return p.total > 0
    ? `Downloading ${what}: ${formatBytes(p.received)} of ${formatBytes(p.total)}`
    : `Downloading ${what}: ${formatBytes(p.received)}`;
});

async function runLocalInstall() {
  const ok = await installLocalModel();
  if (ok && localModelInstalled.value) {
    agentConfig.mode = 'slm';
    emit('toast', 'Built-in model installed. Press Start to use it.');
  } else if (ok) {
    emit('toast', 'Runtime installed. The model file still needs adding by hand.');
  }
}

async function checkModelsAgain() {
  try {
    await refreshAgentHealth();
  } catch (err) {
    emit('toast', `Could not check the models. ${friendlyError(err)}`);
  }
}

watch(
  () => [section.value, localModelInstalled.value] as const,
  ([sec, installed]) => {
    if (sec === 'ai' && !slmStatus.value?.custom && !installed && !slmInstall.plan && !slmInstall.running) loadSlmInstallPlan();
  },
  { immediate: true }
);

async function getModelRuntime() {
  try {
    await backend.openExternal('https://aka.ms/vc14/vc_redist.x64.exe');
  } catch (err) {
    emit('toast', friendlyError(err));
  }
}

async function toggleLocalScout() {
  if (localModelBusy.value) return;
  const stopping = Boolean(slmStatus.value?.running);
  try {
    if (stopping) await stopLocalModel();
    else await startLocalModel();
    emit('toast', stopping ? 'Local model stopped.' : 'Local model started.');
  } catch (err) {
    emit('toast', `Could not ${stopping ? 'stop' : 'start'} the local model. ${friendlyError(err)}`);
  }
}

async function addMemory() {
  if (!newMemTitle.value.trim() || !newMemContent.value.trim()) return;
  try {
    const saved = await backend.saveMemory(
      props.workspaceRoot,
      newMemCategory.value,
      newMemTitle.value.trim(),
      newMemContent.value.trim()
    );
    memories.value = [saved, ...memories.value.filter((m) => m.id !== saved.id)];
    newMemTitle.value = '';
    newMemContent.value = '';
    emit('toast', `Saved the note "${saved.title}".`);
  } catch (err) {
    emit('toast', `Could not save the note. ${friendlyError(err)}`);
  }
}

async function removeMemory(id: number) {
  try {
    if (!await backend.deleteMemory(id, props.workspaceRoot)) {
      emit('toast', 'The note was not found in this folder.')
      return
    }
    memories.value = memories.value.filter((m) => m.id !== id);
    emit('toast', 'Note deleted.');
  } catch (err) {
    emit('toast', `Could not delete the note. ${friendlyError(err)}`);
  }
}

const SCOUT_MD_STARTER = [
  '# Rules for this server',
  '',
  '- **Framework:** Feather Core with bcc-utils',
  '- **Database:** Always use `MySQL.prepare.await` with `?` placeholders. Never build a query by joining text.',
  '- **Performance:** A loop should wait longer when there is nothing to do, so the resource costs almost nothing while idle.',
  '- **Cleanup:** In `onResourceStop`, remove prompts, blips, peds and objects, and call `SetNuiFocus(false, false)`.',
  '',
].join('\n');

/** Adds the starter below whatever is already there, so nothing the user wrote is replaced. */
function insertScoutMdStarter() {
  const current = scoutMdText.value.trimEnd();
  scoutMdText.value = current ? `${current}\n\n${SCOUT_MD_STARTER}` : SCOUT_MD_STARTER;
}

async function saveScoutMd() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open your server folder first, then save the instructions.');
    return;
  }
  try {
    await backend.saveScoutMd(props.workspaceRoot, scoutMdText.value);
    emit('toast', 'Instructions saved to SCOUT.md in your server folder.');
  } catch (err) {
    emit('toast', `Could not save the instructions. ${friendlyError(err)}`);
  }
}

async function inspectSkill(name: string) {
  let full: ScoutSkill | null = null;
  try {
    full = await backend.readSkill(name, props.workspaceRoot);
  } catch {
    full = null; // fall back to the short description below
  }
  if (full) {
    previewSkill.value = full;
    return;
  }
  const sum = skills.value.find((s) => s.name === name);
  if (sum) {
    previewSkill.value = {
      ...sum,
      body: `# ${sum.name}\n\n${sum.description}\n\nThe full guide could not be opened here. It is available in the Scout IDE desktop app.`,
    };
  }
}

/** Where a skill comes from, in plain words. Unknown sources are shown as they are. */
function skillSourceLabel(source: string) {
  if (source === 'builtin') return 'Comes with Scout';
  if (source === 'workspace') return 'From your server folder';
  return source;
}

async function createSkill() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open your server folder first, then create a skill.');
    return;
  }
  const name = newSkillName.value.trim();
  if (!name || !newSkillDesc.value.trim()) {
    emit('toast', 'Give the skill a name and say when Scout should use it.');
    return;
  }
  try {
    await backend.createWorkspaceSkill(props.workspaceRoot, name, newSkillDesc.value.trim(), newSkillBody.value);
    creatingSkill.value = false;
    newSkillName.value = '';
    newSkillDesc.value = '';
    emit('toast', `Created the skill "${name}".`);
  } catch (err) {
    emit('toast', `Could not create the skill. ${friendlyError(err)}`);
    return;
  }
  try {
    await refreshMemoryAndSkills(props.workspaceRoot);
  } catch {
    // The skill was created. The list catches up the next time Settings opens.
  }
}

/** When a past chat was last used, in the user's own date format. Empty if the date cannot be read. */
const historyScope = ref('')
const historyRoot = computed(() => historyScope.value || props.workspaceRoot)
const historyEnabled = ref<boolean | null>(null)
const confirmingClear = ref(false)
const historyBusy = ref(false)
const sessions = ref<SessionSummary[]>([])
const historyNote = ref('')
let historyGeneration = 0
async function historyAction(action?: 'toggle' | 'clear') {
  const id = ++historyGeneration
  const root = historyRoot.value
  const enabled = historyEnabled.value
  historyBusy.value = true
  confirmingClear.value = false
  historyNote.value = ''
  sessions.value = []
  try {
    const removed = action === 'clear' ? await backend.clearLocalHistory(root) : null
    const active = await backend.chatHistoryEnabled(root, action === 'toggle' ? !enabled : undefined)
    const rows = active ? await backend.listEpisodicSessions(root) : []
    if (id !== historyGeneration || root !== historyRoot.value) return
    historyEnabled.value = active
    sessions.value = rows
    if (removed !== null) historyNote.value = 'Cleared '+removed+' saved turns. Older project files were left in place.'
  } catch (e) {
    if (id === historyGeneration) {
      historyEnabled.value = null
      historyNote.value = friendlyError(e)
    }
  } finally {
    if (id === historyGeneration) historyBusy.value = false
  }
}

watch(() => props.workspaceRoot, () => { historyScope.value = '' })
watch(() => props.resources, resources => {
  if (!resources?.some(r => r.path === historyScope.value)) historyScope.value = ''
})
watch([section,historyRoot], () => {
  historyGeneration++
  historyEnabled.value = null
  sessions.value = []
  confirmingClear.value = false
  if (section.value === 'memory' && isTauriRuntime()) void historyAction()
}, {immediate:true})

function sessionDate(updatedAt: string) {
  const when = new Date(updatedAt);
  if (Number.isNaN(when.getTime())) return '';
  return when.toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' });
}

/** Each saved turn is one message from the user and one reply from Scout. */
function sessionMessages(turns: number) {
  const n = turns * 2;
  return `${n} ${n === 1 ? 'message' : 'messages'}`;
}

async function reloadRedLookupData() {
  const next = await refreshReferenceCatalog();
  if (next) emit('toast', `RedLookup is ready offline (${next.total.toLocaleString()} entries).`);
}

async function loadRedLookupFromFolder() {
  const dir = customDataDir.value.trim();
  if (!dir) return;
  const next = await refreshReferenceCatalog(dir);
  if (next) emit('toast', `Loaded ${next.total.toLocaleString()} entries from your folder.`);
}

async function generateStubs() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open your server folder first, then create the definitions file.');
    return;
  }
  generatingStubs.value = true;
  try {
    await backend.generateLuaLsDefs(props.workspaceRoot);
    emit('toast', 'Definitions file created in your server folder.');
  } catch (err) {
    emit('toast', `Could not create the definitions file. ${friendlyError(err)}`);
  } finally {
    generatingStubs.value = false;
  }
}

onMounted(() => {
  // Each page shows its own "not set up yet" state when these cannot be read.
  refreshAgentHealth().catch(() => {});
  refreshMemoryAndSkills(props.workspaceRoot).catch(() => {});
});
</script>

<template>
  <div class="settings-shell">
    <!-- Left Navigation Rail -->
    <aside class="settings-nav">
      <div class="nav-brand">
        <Scout :size="26" mood="idle" />
        <div class="nav-title">Settings</div>
      </div>

      <nav class="nav-list" aria-label="Settings pages">
        <button
          type="button"
          :class="{ active: section === 'setup' }"
          :aria-current="section === 'setup' ? 'page' : undefined"
          @click="section = 'setup'"
        >
          <ListChecks :size="15" aria-hidden="true" />
          <span>Setup</span>
          <span
            class="nav-count"
            :class="{ ok: setupDoneCount === setupItems.length }"
            :aria-label="`${setupDoneCount} of ${setupItems.length} ready`"
          >
            {{ setupDoneCount }}/{{ setupItems.length }}
          </span>
        </button>

        <div class="nav-group">Scout</div>
        <button
          type="button"
          :class="{ active: section === 'ai' }"
          :aria-current="section === 'ai' ? 'page' : undefined"
          @click="section = 'ai'"
        >
          <Cpu :size="15" aria-hidden="true" />
          <span>Models</span>
        </button>
        <button
          type="button"
          :class="{ active: section === 'memory' }"
          :aria-current="section === 'memory' ? 'page' : undefined"
          @click="section = 'memory'"
        >
          <Brain :size="15" aria-hidden="true" />
          <span>Notes</span>
          <span class="nav-count" :aria-label="`${memories.length} saved`">{{ memories.length }}</span>
        </button>
        <button
          type="button"
          :class="{ active: section === 'skills' }"
          :aria-current="section === 'skills' ? 'page' : undefined"
          @click="section = 'skills'"
        >
          <Sparkles :size="15" aria-hidden="true" />
          <span>Skills</span>
          <span class="nav-count" :aria-label="`${enabledSkillNames.length} of ${skills.length} on`">
            {{ enabledSkillNames.length }}/{{ skills.length }}
          </span>
        </button>

        <div class="nav-group">Editor</div>
        <button
          type="button"
          :class="{ active: section === 'editor' }"
          :aria-current="section === 'editor' ? 'page' : undefined"
          @click="section = 'editor'"
        >
          <Palette :size="15" aria-hidden="true" />
          <span>Appearance</span>
        </button>
        <button
          type="button"
          :class="{ active: section === 'shortcuts' }"
          :aria-current="section === 'shortcuts' ? 'page' : undefined"
          @click="section = 'shortcuts'"
        >
          <Keyboard :size="15" aria-hidden="true" />
          <span>Keyboard Shortcuts</span>
        </button>

        <div class="nav-group">RedM</div>
        <button
          type="button"
          :class="{ active: section === 'livereload' }"
          :aria-current="section === 'livereload' ? 'page' : undefined"
          @click="section = 'livereload'"
        >
          <Zap :size="15" aria-hidden="true" />
          <span>Live Reload</span>
        </button>
        <button
          type="button"
          :class="{ active: section === 'redlookup' }"
          :aria-current="section === 'redlookup' ? 'page' : undefined"
          @click="section = 'redlookup'"
        >
          <BookOpenText :size="15" aria-hidden="true" />
          <span>RedLookup Data</span>
        </button>

        <div class="nav-group">Scout IDE</div>
        <button
          type="button"
          :class="{ active: section === 'updates' }"
          :aria-current="section === 'updates' ? 'page' : undefined"
          @click="section = 'updates'"
        >
          <ArrowUpCircle :size="15" aria-hidden="true" />
          <span>Updates</span>
          <span v-if="appUpdate.status === 'available' || appUpdate.status === 'ready'" class="nav-count ok">New</span>
        </button>
      </nav>
    </aside>

    <!-- Main Spacious Settings Pane -->
    <div class="settings-main">
      <div class="settings-container">
        <!-- 1. SCOUT AI & MODELS -->
        <!-- 0. SETUP: everything Scout connects to, its state, and the one next action -->
        <template v-if="section === 'setup'">
          <div class="sec-head">
            <div>
              <h1>Setup</h1>
              <p>
                {{
                  setupDoneCount === setupItems.length
                    ? 'Everything is connected. You can change any of it here.'
                    : `${setupDoneCount} of ${setupItems.length} ready. None of these are required. Set up the ones you want.`
                }}
              </p>
            </div>
          </div>

          <section class="card setup-list">
            <div v-for="item in setupItems" :key="item.id" class="setup-item" :class="{ done: item.done }">
              <span class="step-mark"><Check v-if="item.done" :size="12" role="img" aria-label="Ready" /></span>
              <component :is="item.icon" :size="17" class="setup-icon" aria-hidden="true" />
              <div class="setup-text">
                <strong>{{ item.title }}</strong>
                <span>{{ item.status }}</span>
              </div>
              <button
                v-if="item.extra"
                type="button"
                class="btn-ghost"
                :aria-label="`${item.extra.label}: ${item.title}`"
                @click="item.extra.run()"
              >
                {{ item.extra.label }}
              </button>
              <button
                type="button"
                :class="item.id === nextSetupId ? 'btn-primary' : 'btn-ghost'"
                :aria-label="`${item.action}: ${item.title}`"
                @click="item.run()"
              >
                {{ item.action }}
              </button>
            </div>
          </section>
        </template>

        <template v-else-if="section === 'ai'">
          <div class="sec-head">
            <div>
              <h1>Models</h1>
              <p>Choose a model on this PC or connect a cloud account with your own API key.</p>
            </div>
            <button type="button" class="btn-ghost" @click="checkModelsAgain">
              <RefreshCw :size="13" aria-hidden="true" /> Check Again
            </button>
          </div>

          <!-- Which model answers -->
          <section class="card">
            <div class="card-head">
              <h3 id="st-mode-label">Scout uses</h3>
              <div class="seg-inline" role="group" aria-labelledby="st-mode-label">
                <button
                  type="button"
                  :class="{ active: agentConfig.mode === 'slm' }"
                  :aria-pressed="agentConfig.mode === 'slm'"
                  @click="agentConfig.mode = 'slm'"
                >
                  <Cpu :size="13" aria-hidden="true" /> Local Model
                </button>
                <button
                  type="button"
                  :class="{ active: agentConfig.mode === 'byok' }"
                  :aria-pressed="agentConfig.mode === 'byok'"
                  @click="agentConfig.mode = 'byok'"
                >
                  <KeyRound :size="13" aria-hidden="true" /> Cloud Model
                </button>
              </div>
            </div>
            <p class="desc">
              Local prompts run on this PC. Cloud prompts go to your chosen provider. Both can use RedLookup, the simulator, notes and skills.
            </p>
          </section>

          <!-- Built-in model -->
          <section class="card" :class="{ highlighted: agentConfig.mode === 'slm' }">
            <div class="card-head">
              <div class="title-row">
                <span class="status-dot" :class="{ live: slmStatus?.running }" aria-hidden="true"></span>
                <div>
                  <h3>
                    Local model
                    <span v-if="localModelInstalled" class="state-word">{{ localModelStarting ? 'Starting…' : localModelChange === 'stopping' ? 'Stopping…' : slmStatus?.running ? 'Running' : 'Stopped' }}</span>
                  </h3>
                  <div class="sub">Optional. You can build and test a resource without AI. Chat starts the selected model on this PC.</div>
                </div>
              </div>
              <button v-if="localModelInstalled && !slmInstall.running" type="button" class="btn-primary" :disabled="localModelBusy" @click="toggleLocalScout">
                <Square v-if="slmStatus?.running" :size="12" aria-hidden="true" />
                <Play v-else :size="12" aria-hidden="true" />
                {{ localModelStarting ? 'Starting…' : slmStatus?.running ? 'Stop' : 'Start' }}
              </button>
              <button v-else-if="slmInstall.running" type="button" class="btn-ghost" @click="cancelLocalModelInstall">
                <X :size="13" aria-hidden="true" /> Cancel
              </button>
              <button v-else-if="canInstallLocalModel" type="button" class="btn-primary" @click="runLocalInstall">
                <Download :size="13" aria-hidden="true" /> Install{{ installSize ? ` (${installSize})` : '' }}
              </button>
              <span v-else class="pill">Not installed</span>
            </div>

            <div v-if="slmStatus?.needs_vc_runtime && !slmStatus.running" class="setup-steps">
              <p class="desc" role="status">
                Local AI needs Microsoft Visual C++ v14 (x64). Download it from Microsoft, run
                <code>vc_redist.x64.exe</code> and choose Install or Repair. Then select Check Again at the top of this page.
                You can keep using Scout without AI.
              </p>
              <div>
                <button type="button" class="btn-primary" @click="getModelRuntime">Get Visual C++ from Microsoft</button>
              </div>
            </div>
            <div v-if="slmInstall.running || slmInstall.error" class="setup-steps">
              <div v-if="slmInstall.running" class="install-progress" role="status">
                <div class="install-line">
                  <span>{{ installLine }}</span>
                  <span v-if="slmInstall.progress?.phase === 'downloading' && slmInstall.progress.total" class="mono">
                    {{ installPercent }}%
                  </span>
                </div>
                <div
                  class="install-bar"
                  :class="{ busy: slmInstall.progress?.phase !== 'downloading' }"
                  role="progressbar"
                  aria-label="Install progress"
                  aria-valuemin="0"
                  aria-valuemax="100"
                  :aria-valuenow="slmInstall.progress?.phase === 'downloading' && slmInstall.progress.total ? installPercent : undefined"
                >
                  <span :style="{ width: `${slmInstall.progress?.phase === 'downloading' ? installPercent : 100}%` }"></span>
                </div>
                <span class="install-hint">You can keep working. Cancel keeps what has downloaded so far.</span>
              </div>
              <div v-else-if="slmInstall.error" class="install-error" role="alert">
                {{ slmInstall.error }}
              </div>

            </div>
            <div v-if="!localModelInstalled && !slmStatus?.custom" class="setup-steps">
              <div class="setup-step" :class="{ done: slmStatus?.model_present }">
                <span class="step-mark"><Check v-if="slmStatus?.model_present" :size="12" role="img" aria-label="Done" /></span>
                <div>
                  <strong>Model file</strong>
                  <span v-if="slmStatus?.model_present">On this PC.</span>
                  <span v-else-if="modelDownloadable">
                    {{ slmInstall.plan?.model ? `${formatBytes(slmInstall.plan.model.size)} download. ` : '' }}Scout 1 Studio v5 from Hugging Face. Allow 4 GB of free disk space.
                  </span>
                  <span v-else>
                    Not available to download yet. If you were given the model file, put it in
                    <code>%LOCALAPPDATA%\scout-ide\models\</code> without renaming it, then press Check Again.
                  </span>
                </div>
              </div>
              <div class="setup-step" :class="{ done: slmStatus?.llama_server_present }">
                <span class="step-mark"><Check v-if="slmStatus?.llama_server_present" :size="12" role="img" aria-label="Done" /></span>
                <div>
                  <strong>Runtime</strong>
                  <span v-if="slmStatus?.llama_server_present">On this PC.</span>
                  <span v-else>
                    {{ slmInstall.plan?.runtime ? `${formatBytes(slmInstall.plan.runtime.size)} download. ` : '' }}The
                    program that runs the model (llama.cpp b13051 from GitHub).
                  </span>
                </div>
              </div>
              <p class="desc">
                Everything goes in <code>%LOCALAPPDATA%\scout-ide\</code> and each download is checked before it is
                used. On a PC with little free memory, close other apps first. You can skip this step.
              </p>
            </div>

            <!-- Only the model that is really on this PC is shown. No size is printed here: once
                 it is installed there is no download to measure, and a guessed number goes stale. -->
            <LocalModelChoice />
          </section>

          <!-- Cloud model -->
          <section class="card" :class="{ highlighted: agentConfig.mode === 'byok' }">
            <div class="card-head">
              <div>
                <h3 id="st-provider-label">Cloud model</h3>
                <div class="sub">
                  Uses your own API key. Each provider keeps its own key, encrypted by Windows so only your
                  Windows account on this computer can read it. It is never saved in plain text, in settings or in git.
                </div>
              </div>
              <span class="pill" :class="{ ok: providerHasKey(agentConfig.byokProvider) }">
                {{
                  savedKeyProviders.has(agentConfig.byokProvider)
                    ? 'Key saved'
                    : agentConfig.apiKey.trim()
                      ? 'Saving key…'
                      : 'No key yet'
                }}
              </span>
            </div>

            <div class="provider-grid" role="group" aria-labelledby="st-provider-label">
              <button
                v-for="(cfg, id) in BYOK_PRESETS"
                :key="id"
                type="button"
                class="prov-chip"
                :class="{ active: agentConfig.byokProvider === id }"
                :aria-pressed="agentConfig.byokProvider === id"
                :title="providerHasKey(id as ByokProvider) ? 'Key saved, encrypted to your Windows account.' : undefined"
                @click="selectByokProvider(id as ByokProvider); agentConfig.mode = 'byok'"
              >
                <Check
                  v-if="providerHasKey(id as ByokProvider)"
                  :size="12"
                  class="prov-check"
                  role="img"
                  aria-label="Key added"
                />
                {{ cfg.label }}
              </button>
            </div>

            <div class="form-grid">
              <div class="field">
                <label for="st-api-key">API key</label>
                <div class="input-with-btn">
                  <input
                    id="st-api-key"
                    v-model="agentConfig.apiKey"
                    :type="showKey ? 'text' : 'password'"
                    class="input"
                    autocomplete="off"
                    spellcheck="false"
                    :placeholder="BYOK_PRESETS[agentConfig.byokProvider].placeholderKey"
                  />
                  <button
                    type="button"
                    class="eye-btn"
                    :title="showKey ? 'Hide key' : 'Show key'"
                    :aria-label="showKey ? 'Hide key' : 'Show key'"
                    :aria-pressed="showKey"
                    @click="showKey = !showKey"
                  >
                    <EyeOff v-if="showKey" :size="14" aria-hidden="true" />
                    <Eye v-else :size="14" aria-hidden="true" />
                  </button>
                </div>
                <div class="model-note" :class="{ warn: keySaveError }" role="status">
                  <template v-if="keySaveError">{{ keySaveError }}</template>
                  <template v-else-if="savedKeyProviders.has(agentConfig.byokProvider)">
                    {{ agentConfig.apiKey.trim() ? 'Saved' : 'A key is saved' }} for
                    {{ BYOK_PRESETS[agentConfig.byokProvider].shortLabel }}. Scout reads it only to call
                    {{ BYOK_PRESETS[agentConfig.byokProvider].shortLabel }}.
                    {{ agentConfig.apiKey.trim() ? '' : 'Type a new key to replace it.' }}
                    <button type="button" class="link-btn" @click="forgetSavedKey(agentConfig.byokProvider)">
                      Remove Key
                    </button>
                  </template>
                </div>
              </div>

              <div v-if="agentConfig.byokProvider === 'custom'" class="field">
                <label for="st-endpoint">Endpoint address</label>
                <input
                  id="st-endpoint"
                  v-model="agentConfig.customBaseUrl"
                  class="input"
                  spellcheck="false"
                  placeholder="https://api.example.com/v1"
                />
              </div>

              <div class="field full">
                <label for="st-cloud-model">Model</label>
                <ModelPicker
                  v-model="agentConfig.byokModel"
                  input-id="st-cloud-model"
                  :options="cloudModelOptions"
                  :loading="cloudModels.status === 'loading'"
                  :suggested="BYOK_PRESETS[agentConfig.byokProvider].defaultModel"
                  :placeholder="agentConfig.byokProvider === 'custom' ? 'The model name your endpoint expects' : 'Choose a model'"
                  @open="loadCloudModelsIfNeeded"
                />
                <div
                  class="model-note"
                  :class="{ warn: cloudModels.status === 'error' || cloudModelMissing }"
                  role="status"
                >
                  <template v-if="cloudModels.status === 'loading'">
                    Loading the models from {{ BYOK_PRESETS[agentConfig.byokProvider].shortLabel }}…
                  </template>
                  <template v-else-if="cloudModels.status === 'error' && cloudModels.provider === agentConfig.byokProvider">
                    Could not load the model list. {{ cloudModels.error }}
                    {{ cloudModelOptions.length ? 'Showing a short built-in list for now.' : '' }}
                    <button type="button" class="link-btn" @click="refreshCloudModels">Try Again</button>
                  </template>
                  <template v-else-if="cloudModelMissing">
                    <code>{{ agentConfig.byokModel }}</code> is not in
                    {{ BYOK_PRESETS[agentConfig.byokProvider].shortLabel }}'s list for this key. It may have been
                    retired or mistyped. Pick one from the list.
                  </template>
                  <template v-else-if="cloudModels.status === 'ready' && cloudModels.provider === agentConfig.byokProvider">
                    {{ cloudModels.items.length }} models loaded from
                    {{ BYOK_PRESETS[agentConfig.byokProvider].shortLabel }}.
                    <button type="button" class="link-btn" @click="refreshCloudModels">Refresh</button>
                  </template>
                  <template v-else-if="agentConfig.byokProvider === 'custom'">
                    Enter your endpoint's address and Scout will ask it which models it has. You can also type the name.
                  </template>
                  <template v-else>
                    Add your key and Scout loads the models it can use. Until then, these are common choices.
                  </template>
                </div>
              </div>
            </div>
          </section>

          <!-- Live RedLookup: optional, so it stays folded away -->
          <details class="card advanced">
            <summary>Advanced</summary>
            <div class="advanced-body">
              <div class="card-head">
                <div>
                  <h3>Live RedLookup (optional)</h3>
                  <div class="sub">
                    Lets Scout check redlookup.com for the newest data. Without it, Scout uses the offline copy on this PC.
                  </div>
                </div>
                <span class="pill" :class="{ ok: providerHealth?.redlookup_mcp_online }">
                  {{ providerHealth?.redlookup_mcp_online ? 'Connected' : 'Using the offline copy' }}
                </span>
              </div>
              <div class="field">
                <label for="st-live-redlookup">Address</label>
                <input
                  id="st-live-redlookup"
                  v-model="agentConfig.mcpUrl"
                  class="input"
                  spellcheck="false"
                  placeholder="https://redlookup.com/mcp"
                />
                <div class="sub">Scout tries this address when you press Check Again at the top of this page.</div>
              </div>
            </div>
          </details>
        </template>

        <!-- 2. MEMORY & SCOUT.MD -->
        <template v-else-if="section === 'memory'">
          <div class="sec-head">
            <div>
              <h1>Notes</h1>
              <p>What Scout remembers about your server between chats.</p>
            </div>
          </div>

          <section class="card">
            <div class="card-head">
              <div>
                <h3 id="st-instructions-label">Instructions for Scout</h3>
                <div class="sub">
                  Rules Scout reads at the start of every chat in this folder. Saved as <code>SCOUT.md</code> in your
                  server folder.
                </div>
              </div>
              <div class="row-actions">
                <button
                  type="button"
                  class="btn-ghost"
                  title="Adds example rules below what is already here"
                  @click="insertScoutMdStarter"
                >
                  <FileText :size="13" aria-hidden="true" /> Insert Starter
                </button>
                <button type="button" class="btn-primary" @click="saveScoutMd">
                  <Check :size="13" aria-hidden="true" /> Save
                </button>
              </div>
            </div>
            <textarea
              v-model="scoutMdText"
              rows="6"
              class="textarea"
              aria-labelledby="st-instructions-label"
              placeholder="How your server is set up: framework, database tables, naming rules, things Scout should never do…"
            ></textarea>
          </section>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>Saved notes ({{ memories.length }})</h3>
                <div class="sub">
                  Add or remove project facts and preferences here. Scout stores notes locally.
                  If you edit <code>.scout/memory/MEMORY.md</code> by hand, Scout keeps your file and saves new notes in the app.
                </div>
              </div>
              <input v-model="memFilter" class="input search-mini" aria-label="Filter notes" placeholder="Filter notes…" />
            </div>

            <div class="mem-form">
              <div class="mem-form-row">
                <select v-model="newMemCategory" class="input cat-select" aria-label="Kind of note">
                  <option v-for="k in MEMORY_KINDS" :key="k.value" :value="k.value">{{ k.label }}</option>
                </select>
                <input v-model="newMemTitle" class="input flex1" aria-label="Short title for the note" placeholder="Short title" />
              </div>
              <div class="mem-form-row">
                <input
                  v-model="newMemContent"
                  class="input flex1"
                  aria-label="What should Scout remember?"
                  placeholder="What should Scout remember?"
                  @keydown.enter="addMemory"
                />
                <button type="button" class="btn-primary" @click="addMemory">
                  <Plus :size="13" aria-hidden="true" /> Add Note
                </button>
              </div>
            </div>

            <div class="mem-grid">
              <div v-for="m in filteredMemories" :key="m.id" class="mem-card">
                <div class="mem-card-top">
                  <span class="cat-pill">{{ memoryKindLabel(m.category) }}</span>
                  <strong>{{ m.title }}</strong>
                  <span v-if="m.workspace_key==='global' && workspaceRoot" class="pill">All folders</span>
                  <button v-else
                    type="button"
                    class="icon-del"
                    title="Delete this note"
                    :aria-label="`Delete the note ${m.title}`"
                    @click="removeMemory(m.id)"
                  >
                    <Trash2 :size="13" aria-hidden="true" />
                  </button>
                </div>
                <p>{{ m.content }}</p>
              </div>
              <div v-if="filteredMemories.length === 0" class="empty-note">
                {{ memFilter.trim() ? 'No notes match that filter.' : 'Nothing saved yet. You can add a note here or approve one from Scout.' }}
              </div>
            </div>
          </section>

          <section v-if="isTauriRuntime()" class="card" aria-label="Local chat history">
            <h3>Past chats</h3>
            <label>History for
              <select v-model="historyScope" class="input" :disabled="historyBusy">
                <option value="">{{ workspaceRoot ? 'Whole folder · '+folderName : 'No folder' }}</option>
                <option v-for="r in resources?.filter(r=>r.path!==workspaceRoot)" :key="r.path" :value="r.path">{{ r.name }} · {{ r.path }}</option>
              </select>
            </label>
            <label class="row-actions">
              <input type="checkbox" :checked="historyEnabled===true" :disabled="historyBusy||historyEnabled===null" @change="historyAction('toggle')" />
              Save and recall model chats on this device
            </label>
            <p class="sub">Build replies stay in Scout’s local database. Turning this off also hides older chats from this folder’s .scout/sessions files. It leaves open chats and saved notes alone.</p>
            <div class="row-actions">
              <button v-if="!confirmingClear" type="button" class="btn-ghost" :disabled="historyBusy" @click="confirmingClear=true">Clear local history</button>
              <template v-else>
                <span>Remove saved turns for {{ historyRoot || 'chats without a folder' }} from this device?</span>
                <button type="button" class="btn-ghost" @click="confirmingClear=false">Keep</button>
                <button type="button" class="btn-primary" @click="historyAction('clear')">Remove local turns</button>
              </template>
            </div>
            <p v-if="historyNote" role="status" class="sub">{{ historyNote }}</p>
            <div v-if="sessions.length" class="session-list">
              <div v-for="s in sessions" :key="s.id" class="session-row">
                <span class="session-date">{{ sessionDate(s.updated_at) || 'Earlier chat' }}</span>
                <span class="muted flex1">{{ s.preview }}</span>
                <span class="pill">{{ sessionMessages(s.turns) }}</span>
              </div>
            </div>
          </section>
        </template>

        <!-- 3. SKILLS -->
        <template v-else-if="section === 'skills'">
          <div class="sec-head">
            <div>
              <h1>Skills</h1>
              <p>How-to guides Scout pulls in when a task calls for them. Turn off any you don't want it to use.</p>
            </div>
            <button type="button" class="btn-primary" :aria-expanded="creatingSkill" @click="creatingSkill = !creatingSkill">
              <Plus :size="13" aria-hidden="true" /> New Skill
            </button>
          </div>

          <section v-if="creatingSkill" class="card highlighted">
            <div class="card-head">
              <div>
                <h3>New skill for this folder</h3>
                <div class="sub">Saved in your server folder under <code>.scout/skills/</code>, so it travels with the code.</div>
              </div>
              <button type="button" class="icon-del" title="Cancel" aria-label="Cancel the new skill" @click="creatingSkill = false">
                <X :size="15" aria-hidden="true" />
              </button>
            </div>
            <div class="form-grid">
              <div class="field">
                <label for="st-skill-name">Name</label>
                <input id="st-skill-name" v-model="newSkillName" class="input" spellcheck="false" placeholder="my-server-economy" />
              </div>
              <div class="field">
                <label for="st-skill-when">When should Scout use it?</label>
                <input
                  id="st-skill-when"
                  v-model="newSkillDesc"
                  class="input"
                  placeholder="Anything touching money, banking or shops on our server"
                />
              </div>
              <div class="field full">
                <label for="st-skill-body">Instructions</label>
                <textarea id="st-skill-body" v-model="newSkillBody" rows="5" class="textarea"></textarea>
              </div>
            </div>
            <div class="row-actions" style="justify-content: flex-end;">
              <button type="button" class="btn-primary" @click="createSkill">Create Skill</button>
            </div>
          </section>

          <div class="skills-grid">
            <div
              v-for="sk in skills"
              :key="sk.name"
              class="skill-card"
              :class="{ disabled: agentConfig.disabledSkills.includes(sk.name) }"
            >
              <div class="skill-card-top">
                <div class="skill-title-wrap">
                  <span class="mono skill-title">{{ sk.name }}</span>
                  <span class="pill">{{ skillSourceLabel(sk.source) }}</span>
                </div>
                <label class="switch" :title="agentConfig.disabledSkills.includes(sk.name) ? 'Off. Scout will not use this skill.' : 'On. Scout can use this skill.'">
                  <input
                    type="checkbox"
                    role="switch"
                    :aria-label="`Let Scout use the skill ${sk.name}`"
                    :checked="!agentConfig.disabledSkills.includes(sk.name)"
                    @change="toggleSkillEnabled(sk.name)"
                  />
                  <span class="slider"></span>
                </label>
              </div>
              <p class="desc">{{ sk.description }}</p>
              <button type="button" class="link-btn" :aria-label="`Read the guide for ${sk.name}`" @click="inspectSkill(sk.name)">
                Read the Guide
              </button>
            </div>
          </div>
          <div v-if="skills.length === 0" class="empty-note">
            No skills yet. Press New Skill to write a how-to guide for Scout.
          </div>

          <section v-if="previewSkill" class="card highlighted">
            <div class="card-head">
              <div>
                <h3 class="mono">{{ previewSkill.name }}</h3>
                <div class="sub">{{ previewSkill.description }}</div>
              </div>
              <button type="button" class="icon-del" title="Close" aria-label="Close the guide" @click="previewSkill = null">
                <X :size="15" aria-hidden="true" />
              </button>
            </div>
            <pre class="skill-preview" tabindex="0">{{ previewSkill.body }}</pre>
          </section>
        </template>

        <!-- 4. APPEARANCE -->
        <template v-else-if="section === 'editor'">
          <div class="sec-head">
            <div>
              <h1>Appearance</h1>
              <p>How Scout IDE looks, and how it tidies and inserts code.</p>
            </div>
          </div>

          <section class="card">
            <h3>Look</h3>
            <div class="pref-row">
              <div>
                <strong>Theme</strong>
                <div class="sub">Changes the whole app, including code colors.</div>
              </div>
              <div class="seg-inline" role="group" aria-label="Theme">
                <button type="button" :class="{ active: prefs.theme === 'dark' }" :aria-pressed="prefs.theme === 'dark'" @click="prefs.theme = 'dark'">Saloon Dark</button>
                <button type="button" :class="{ active: prefs.theme === 'light' }" :aria-pressed="prefs.theme === 'light'" @click="prefs.theme = 'light'">Parchment Light</button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Accent color</strong>
                <div class="sub">Used for the active tab, main buttons and highlights.</div>
              </div>
              <div class="swatches" role="group" aria-label="Accent color">
                <button
                  v-for="s in ACCENT_SWATCHES"
                  :key="s.id"
                  type="button"
                  class="swatch"
                  :class="{ active: prefs.accent === s.id }"
                  :aria-pressed="prefs.accent === s.id"
                  @click="prefs.accent = s.id"
                >
                  <span class="dot" :style="{ background: s.hex }" aria-hidden="true"></span>
                  <span>{{ s.label }}</span>
                  <Check v-if="prefs.accent === s.id" :size="11" aria-hidden="true" />
                </button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Spacing</strong>
                <div class="sub">Compact fits more on a small screen and hides the side panel labels.</div>
              </div>
              <div class="seg-inline" role="group" aria-label="Spacing">
                <button type="button" :class="{ active: prefs.density === 'comfortable' }" :aria-pressed="prefs.density === 'comfortable'" @click="prefs.density = 'comfortable'">Comfortable</button>
                <button type="button" :class="{ active: prefs.density === 'compact' }" :aria-pressed="prefs.density === 'compact'" @click="prefs.density = 'compact'">Compact</button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Animations</strong>
                <div class="sub">
                  Calm is quicker and has no bounce. Off stops all movement. If your system is set to reduce motion,
                  Scout IDE follows that whatever you pick here.
                </div>
              </div>
              <div class="seg-inline" role="group" aria-label="Animations">
                <button type="button" :class="{ active: prefs.motion === 'playful' }" :aria-pressed="prefs.motion === 'playful'" @click="prefs.motion = 'playful'">Playful</button>
                <button type="button" :class="{ active: prefs.motion === 'calm' }" :aria-pressed="prefs.motion === 'calm'" @click="prefs.motion = 'calm'">Calm</button>
                <button type="button" :class="{ active: prefs.motion === 'off' }" :aria-pressed="prefs.motion === 'off'" @click="prefs.motion = 'off'">Off</button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Scout the mascot</strong>
                <div class="sub">How much of Scout you see around the app.</div>
              </div>
              <div class="seg-inline" role="group" aria-label="Scout the mascot">
                <button type="button" :class="{ active: prefs.scoutVisibility === 'lively' }" :aria-pressed="prefs.scoutVisibility === 'lively'" @click="prefs.scoutVisibility = 'lively'">Lively</button>
                <button type="button" :class="{ active: prefs.scoutVisibility === 'logo' }" :aria-pressed="prefs.scoutVisibility === 'logo'" @click="prefs.scoutVisibility = 'logo'">Logo Only</button>
                <button type="button" :class="{ active: prefs.scoutVisibility === 'hidden' }" :aria-pressed="prefs.scoutVisibility === 'hidden'" @click="prefs.scoutVisibility = 'hidden'">Hidden</button>
              </div>
            </div>
          </section>

          <section class="card">
            <h3>Saving</h3>
            <div class="pref-row">
              <div>
                <strong>Tidy code when I save</strong>
                <div class="sub">
                  Tidies Lua and JSON each time you save. You can also tidy by hand with {{ getShortcutKeys('format') }}.
                </div>
              </div>
              <div class="seg-inline" role="group" aria-label="Tidy code when I save">
                <button type="button" :class="{ active: prefs.formatOnSave }" :aria-pressed="prefs.formatOnSave" @click="prefs.formatOnSave = true">On</button>
                <button type="button" :class="{ active: !prefs.formatOnSave }" :aria-pressed="!prefs.formatOnSave" @click="prefs.formatOnSave = false">Off</button>
              </div>
            </div>
            <div class="pref-row">
              <div>
                <strong>Reopen last folder on startup</strong>
                <div class="sub">
                  Automatically opens your most recent RedM server or script folder when Scout IDE starts.
                </div>
              </div>
              <div class="seg-inline" role="group" aria-label="Reopen last folder on startup">
                <button type="button" :class="{ active: prefs.reopenLastWorkspace }" :aria-pressed="prefs.reopenLastWorkspace" @click="prefs.reopenLastWorkspace = true">On</button>
                <button type="button" :class="{ active: !prefs.reopenLastWorkspace }" :aria-pressed="!prefs.reopenLastWorkspace" @click="prefs.reopenLastWorkspace = false">Off</button>
              </div>
            </div>
          </section>

          <section class="card">
            <div>
              <h3>Code copied from RedLookup</h3>
              <div class="sub">How natives are written when you insert them from RedLookup.</div>
            </div>
            <div class="pref-row">
              <strong>Language</strong>
              <div class="seg-inline" role="group" aria-label="Language">
                <button type="button" :class="{ active: prefs.snippetLang === 'lua' }" :aria-pressed="prefs.snippetLang === 'lua'" @click="prefs.snippetLang = 'lua'">Lua</button>
                <button type="button" :class="{ active: prefs.snippetLang === 'invoke' }" :aria-pressed="prefs.snippetLang === 'invoke'" @click="prefs.snippetLang = 'invoke'">InvokeNative</button>
                <button type="button" :class="{ active: prefs.snippetLang === 'js' }" :aria-pressed="prefs.snippetLang === 'js'" @click="prefs.snippetLang = 'js'">JS</button>
                <button type="button" :class="{ active: prefs.snippetLang === 'cs' }" :aria-pressed="prefs.snippetLang === 'cs'" @click="prefs.snippetLang = 'cs'">C#</button>
              </div>
            </div>
            <div class="pref-row">
              <strong>Hash numbers</strong>
              <div class="seg-inline" role="group" aria-label="Hash numbers">
                <button type="button" :class="{ active: prefs.hashFormat === 'hex' }" :aria-pressed="prefs.hashFormat === 'hex'" @click="prefs.hashFormat = 'hex'">Hex (0x…)</button>
                <button type="button" :class="{ active: prefs.hashFormat === 'signed' }" :aria-pressed="prefs.hashFormat === 'signed'" @click="prefs.hashFormat = 'signed'">Signed</button>
                <button type="button" :class="{ active: prefs.hashFormat === 'unsigned' }" :aria-pressed="prefs.hashFormat === 'unsigned'" @click="prefs.hashFormat = 'unsigned'">Unsigned</button>
              </div>
            </div>
            <div class="pref-row">
              <strong>Native names</strong>
              <div class="seg-inline" role="group" aria-label="Native names">
                <button type="button" :class="{ active: prefs.nativeCase === 'pascal' }" :aria-pressed="prefs.nativeCase === 'pascal'" @click="prefs.nativeCase = 'pascal'">CreateObject</button>
                <button type="button" :class="{ active: prefs.nativeCase === 'screaming' }" :aria-pressed="prefs.nativeCase === 'screaming'" @click="prefs.nativeCase = 'screaming'">CREATE_OBJECT</button>
              </div>
            </div>
          </section>
        </template>

        <!-- 5. KEYBOARD SHORTCUTS EDITOR -->
        <template v-else-if="section === 'shortcuts'">
          <div class="sec-head">
            <div>
              <h1>Keyboard Shortcuts</h1>
              <p>
                Click a shortcut, then press the keys you want. It takes effect right away. A shortcut needs Ctrl or
                Alt, or a key from F1 to F12. Press Esc to cancel.
              </p>
            </div>
            <button type="button" class="btn-ghost" @click="resetEveryShortcut">
              <RotateCcw :size="13" aria-hidden="true" /> Reset All
            </button>
          </div>

          <section class="card">
            <div class="card-head">
              <h3>Shortcuts you can change</h3>
              <input
                v-model="shortcutFilter"
                class="input compact-search"
                aria-label="Filter shortcuts by name or key"
                placeholder="Filter by name or key…"
              />
            </div>

            <div class="shortcut-list">
              <div v-for="sc in filteredShortcuts" :key="sc.id" class="shortcut-row">
                <div class="sc-info">
                  <span class="sc-cat">{{ sc.category }}</span>
                  <span class="sc-label">{{ sc.label }}</span>
                </div>
                <div class="sc-controls">
                  <button
                    type="button"
                    class="sc-record-btn"
                    :class="{ recording: recordingAction === sc.id, customized: Boolean(keybindingOverrides[sc.id]) }"
                    :aria-pressed="recordingAction === sc.id"
                    :aria-label="
                      recordingAction === sc.id
                        ? `Press the new keys for ${sc.label}, or Esc to cancel`
                        : `${sc.label}: ${getShortcutKeys(sc.id)}. Change this shortcut`
                    "
                    title="Click, then press the new keys. Esc cancels."
                    @click="startRecordingShortcut(sc.id, $event)"
                  >
                    {{ recordingAction === sc.id ? 'Press the new keys…' : getShortcutKeys(sc.id) }}
                  </button>
                  <button
                    v-if="keybindingOverrides[sc.id]"
                    type="button"
                    class="sc-reset-btn"
                    :title="`Back to ${sc.defaultKeys}`"
                    :aria-label="`Put ${sc.label} back to ${sc.defaultKeys}`"
                    @click="resetOneShortcut(sc.id, sc.label, sc.defaultKeys)"
                  >
                    <RotateCcw :size="12" aria-hidden="true" />
                  </button>
                </div>
                <p v-if="recordingAction === sc.id && recordingNote" class="sc-note" role="alert">{{ recordingNote }}</p>
              </div>
              <div v-if="filteredShortcuts.length === 0" class="empty-note">
                No shortcuts match that filter. Try a shorter word.
              </div>
            </div>
          </section>

          <section class="card">
            <div>
              <h3>Built-in shortcuts</h3>
              <div class="sub">Standard editing keys. These can't be changed.</div>
            </div>
            <div class="shortcut-list">
              <div v-for="b in BUILTIN_CANVAS_SHORTCUTS" :key="b.label" class="shortcut-row">
                <div class="sc-info">
                  <span class="sc-cat">{{ b.category }}</span>
                  <span class="sc-label">{{ b.label }}</span>
                </div>
                <span class="kbd">{{ b.keys }}</span>
              </div>
            </div>
          </section>
        </template>

        <!-- 6. LIVE RELOAD -->
        <template v-else-if="section === 'livereload'">
          <div class="sec-head">
            <div>
              <h1>Live Reload</h1>
              <p>Save a file and see the change in game right away, without relogging.</p>
            </div>
            <span class="pill" :class="liveReloadConnected ? 'ok' : 'warn'">
              {{ liveReloadConnected ? 'Connected' : 'Not connected' }}
            </span>
          </div>

          <section class="card">
            <h3>How to turn it on</h3>
            <div class="setup-steps">
              <div class="setup-step" :class="{ done: hmrInstalled || liveReloadConnected }">
                <span class="step-mark">
                  <Check v-if="hmrInstalled || liveReloadConnected" :size="12" role="img" aria-label="Done" />
                </span>
                <div class="step-body">
                  <strong>Add the helper to your server</strong>
                  <span>
                    Scout adds a small resource called <code>scout-hmr</code> to your server folder. It restarts your
                    resource for you and cleans up leftover prompts, blips and menus.
                  </span>
                </div>
                <!-- With no folder open there is nowhere to add it, so the button is not shown; the line below says what to do. -->
                <button
                  v-if="workspaceRoot"
                  type="button"
                  :class="hmrInstalled || liveReloadConnected ? 'btn-ghost' : 'btn-primary'"
                  @click="emit('install-hmr')"
                >
                  <Zap :size="13" aria-hidden="true" /> {{ hmrInstalled || liveReloadConnected ? 'Add Again' : 'Add to My Server' }}
                </button>
              </div>
              <div class="setup-step" :class="{ done: liveReloadConnected }">
                <span class="step-mark"><Check v-if="liveReloadConnected" :size="12" role="img" aria-label="Done" /></span>
                <div class="step-body">
                  <strong>Start your server</strong>
                  <span>
                    Use Start Server in the Server Console at the bottom, or start it the way you normally do. This
                    step is ticked once the helper connects.
                  </span>
                </div>
              </div>
            </div>
            <div v-if="!workspaceRoot" class="empty-note">
              Open your server folder first.
              <button type="button" class="link-btn" @click="emit('open-folder')">Open Folder</button>
            </div>
          </section>

          <section class="card">
            <div class="pref-row">
              <div>
                <strong>Reload when I save</strong>
                <div class="sub">
                  Each time you save a Lua file, that resource reloads in game. Same switch as the Live Reload pill in
                  the title bar.
                </div>
              </div>
              <div class="seg-inline" role="group" aria-label="Reload when I save">
                <button type="button" :class="{ active: autoHmrOnSave }" :aria-pressed="autoHmrOnSave" @click="emit('toggle-auto-hmr', true)">On</button>
                <button type="button" :class="{ active: !autoHmrOnSave }" :aria-pressed="!autoHmrOnSave" @click="emit('toggle-auto-hmr', false)">Off</button>
              </div>
            </div>
          </section>
        </template>

        <!-- 7. UPDATES -->
        <template v-else-if="section === 'updates'">
          <div class="sec-head">
            <div>
              <h1>Updates</h1>
              <p>Scout checks the beta channel. You choose when to restart.</p>
            </div>
          </div>

          <section class="card" :class="{ highlighted: appUpdate.status === 'available' || appUpdate.status === 'ready' }">
            <div class="card-head">
              <div>
                <h3 role="status">{{ updateHeadline }}</h3>
                <div v-if="appUpdate.status === 'error' && updateError.detail" class="sub">{{ updateError.detail }}</div>
                <div v-if="updateDetail" class="sub">
                  {{ updateDetail }} ·
                  <button
                    type="button"
                    class="link-btn"
                    title="Scout IDE's log files, to attach to a bug report. They stay on this computer."
                    @click="openLogsFolder"
                  >
                    Open Logs Folder
                  </button>
                </div>
              </div>
              <!-- This page stands in for the popup while it is open, so every step has its button here too.
                   Restart Now goes through installAppUpdate(), which settles unsaved work first. -->
              <button v-if="appUpdate.status === 'available'" type="button" class="btn-primary" @click="downloadAppUpdate">
                <Download :size="13" aria-hidden="true" /> Update
              </button>
              <button v-else-if="appUpdate.status === 'ready'" type="button" class="btn-primary" @click="installAppUpdate">
                <RefreshCw :size="13" aria-hidden="true" /> Restart Now
              </button>
              <button v-else-if="appUpdate.status === 'error'" type="button" class="btn-primary" @click="retryAppUpdate">
                <RefreshCw :size="13" aria-hidden="true" /> Try Again
              </button>
              <button v-else type="button" class="btn-ghost" :disabled="updateBusy" @click="checkForAppUpdate()">
                <RefreshCw :size="13" aria-hidden="true" /> Check for Updates
              </button>
            </div>
            <template v-if="appUpdate.status === 'downloading'">
              <div
                class="install-bar"
                :class="{ busy: !appUpdate.total }"
                role="progressbar"
                aria-label="Download progress"
                aria-valuemin="0"
                aria-valuemax="100"
                :aria-valuenow="appUpdate.total ? updatePercent : undefined"
              >
                <span :style="{ width: appUpdate.total ? `${updatePercent}%` : '100%' }"></span>
              </div>
              <p class="desc">
                {{ appUpdate.total ? `${formatBytes(appUpdate.received)} of ${formatBytes(appUpdate.total)}.` : `${formatBytes(appUpdate.received)} so far.` }}
                You can keep working. Scout IDE tells you when it is ready.
              </p>
            </template>
            <div
              v-else-if="appUpdate.status === 'checking' || appUpdate.status === 'installing'"
              class="install-bar busy"
              role="progressbar"
              :aria-label="appUpdate.status === 'checking' ? 'Checking for updates' : 'Installing the update'"
            >
              <span style="width: 100%"></span>
            </div>
            <template v-if="appUpdate.notes && (appUpdate.status === 'available' || appUpdate.status === 'ready')">
              <h3>What's new in {{ appUpdate.version }}</h3>
              <p class="desc update-notes" tabindex="0">{{ appUpdate.notes }}</p>
            </template>
            <p class="desc">
              Scout verifies the updater signature before installation. Save open files before restarting.
              Model downloads are managed separately.
            </p>
          </section>
          <SupportReport class="card" :model="slmStatus" :stats="stats" />
        </template>

        <template v-else-if="section === 'redlookup'">
          <div class="sec-head">
            <div>
              <h1>RedLookup Data</h1>
              <p>The reference Scout searches for natives, objects, peds and controls. Once loaded, it works offline.</p>
            </div>
            <span class="pill" :class="lookupTotal > 0 ? 'ok' : 'warn'">
              {{ lookupTotal > 0 ? `${lookupTotal.toLocaleString()} entries` : 'Not loaded' }}
            </span>
          </div>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>{{ lookupTotal ? 'Available offline' : 'Download the reference' }}</h3>
                <div class="sub">
                  RedLookup sends a copy of its catalog to this PC. Searches and code checks run locally.
                  This download sends no project files or search text.
                </div>
                <div v-if="stats?.origin === 'api-v1' && stats.updated" class="sub">
                  RedLookup API v1 · Data updated {{ new Date(stats.updated).toLocaleDateString() }}
                  <span v-if="stats.retained_controls"> · Kept {{ stats.retained_controls }} extra control bindings from your previous copy.</span>
                </div>
                <div v-else-if="stats?.origin === 'folder'" class="sub">
                  Using your local folder. Refreshing replaces this index with the online catalog.
                </div>
              </div>
              <button
                type="button"
                class="btn-primary"
                :disabled="Boolean(syncing)"
                :aria-busy="syncing === 'download'"
                @click="reloadRedLookupData"
              >
                <RefreshCw :size="13" :class="{ spin: syncing === 'download' }" aria-hidden="true" />
                {{ syncing === 'download' ? 'Updating…' : lookupTotal ? 'Reload Data' : 'Download reference' }}
              </button>
            </div>
            <p v-if="referenceError" role="alert" class="install-error">{{ referenceError }}</p>
            <div v-if="stats && lookupTotal" class="stats-grid">
              <div class="stat-tile"><span class="mono big">{{ stats.total.toLocaleString() }}</span><span class="muted">Total</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.natives.toLocaleString() }}</span><span class="muted">Natives</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.objects.toLocaleString() }}</span><span class="muted">Objects</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.peds.toLocaleString() }}</span><span class="muted">Peds</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.controls.toLocaleString() }}</span><span class="muted">Controls</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.blips.toLocaleString() }}</span><span class="muted">Blips</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.vehicles.toLocaleString() }}</span><span class="muted">Vehicles</span></div>
            </div>
            <div v-else class="empty-note">A connection is needed for the first download. You can also load a folder under Advanced.</div>

            <details class="advanced">
              <summary>Advanced</summary>
              <div class="advanced-body">
                <div class="field">
                  <label for="st-data-folder">Load from a folder instead</label>
                  <input
                    id="st-data-folder"
                    v-model="customDataDir"
                    class="input"
                    spellcheck="false"
                    placeholder="Folder that holds the RedLookup data files"
                  />
                  <div class="sub">
                    Only for when you keep your own copy of the data on this PC. No internet connection is needed.
                  </div>
                </div>
                <div class="row-actions">
                  <button
                    type="button"
                    class="btn-ghost"
                    :disabled="Boolean(syncing) || !customDataDir.trim()"
                    :aria-busy="syncing === 'folder'"
                    @click="loadRedLookupFromFolder"
                  >
                    <FolderOpen :size="13" aria-hidden="true" />
                    {{ syncing === 'folder' ? 'Loading…' : 'Load from Folder' }}
                  </button>
                </div>
              </div>
            </details>
          </section>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>Autocomplete for natives</h3>
                <div class="sub">
                  Writes a definitions file to <code>.scout/rdr3_natives.lua</code> in your server folder, so the Lua
                  extension in VS Code and other editors can autocomplete RedM natives too.
                </div>
              </div>
              <!-- Needs an open folder to write into, so it is not offered without one. -->
              <button v-if="workspaceRoot" type="button" class="btn-ghost" :disabled="generatingStubs" @click="generateStubs">
                <FileText :size="13" aria-hidden="true" />
                {{ generatingStubs ? 'Writing…' : 'Create Definitions File' }}
              </button>
            </div>
            <div v-if="!workspaceRoot" class="empty-note">
              Open your server folder first.
              <button type="button" class="link-btn" @click="emit('open-folder')">Open Folder</button>
            </div>
          </section>
        </template>
      </div>
    </div>
  </div>
</template>

<style scoped>
.settings-shell {
  display: grid;
  grid-template-columns: 215px 1fr;
  height: 100%;
  min-height: 0;
  background: var(--bg);
  color: var(--text);
}
.settings-nav {
  border-right: 1px solid var(--line);
  background: var(--bar);
  padding: 16px 10px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.nav-brand {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 2px 8px;
}
.nav-title {
  font-family: var(--slab);
  font-size: 15px;
  letter-spacing: 0.02em;
}
.nav-list {
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.nav-list button {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 8px 10px;
  border: none;
  border-radius: 8px;
  background: transparent;
  color: var(--text2);
  font-size: 12.5px;
  cursor: pointer;
  text-align: left;
}
.nav-list button:hover {
  background: var(--subtle);
  color: var(--text);
}
.nav-list button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
}
.nav-group {
  margin: 12px 10px 3px;
  font-size: 10.5px;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--faint);
}
.nav-count.ok { background: var(--ok-bg); color: var(--ok); }
.nav-count {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--code);
  color: var(--muted);
}

.settings-main {
  overflow-y: auto;
  padding: 26px 32px 48px;
}
.settings-container {
  max-width: 780px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.sec-head {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 14px;
  margin-bottom: 4px;
}
.sec-head h1 {
  margin: 0 0 4px;
  font-family: var(--slab);
  font-size: 20px;
  font-weight: 400;
}
.sec-head p {
  margin: 0;
  font-size: 13px;
  color: var(--muted);
}

.card {
  padding: 18px;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.card.highlighted {
  border-color: var(--acc-border);
}
.card-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}
.card h3 {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
}
.sub {
  font-size: 12px;
  color: var(--muted);
  margin-top: 2px;
}
.desc {
  margin: 0;
  font-size: 12.5px;
  color: var(--text2);
  line-height: 1.5;
}
.title-row {
  display: flex;
  align-items: center;
  gap: 10px;
}
.status-dot {
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: var(--faint);
  flex-shrink: 0;
}
.status-dot.live {
  background: var(--ok);
  box-shadow: 0 0 8px var(--ok);
}

.update-notes { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 260px; overflow: auto; }
.install-progress {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px 12px;
  border-radius: 9px;
  border: 1px solid var(--acc-border, var(--line2));
  background: var(--acc-soft);
}
.install-line {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  font-size: 12.5px;
  color: var(--text);
}
.install-bar {
  height: 6px;
  border-radius: 999px;
  background: var(--line2);
  overflow: hidden;
}
.install-bar span {
  display: block;
  height: 100%;
  border-radius: 999px;
  background: var(--acc);
  transition: width 0.2s linear;
}
.install-bar.busy span { animation: install-pulse 1.1s ease-in-out infinite; }
@keyframes install-pulse {
  50% { opacity: 0.45; }
}
.install-hint { font-size: 11.5px; color: var(--muted); }
.install-error {
  padding: 9px 12px;
  border-radius: 9px;
  border: 1px solid var(--warn-line);
  background: var(--warn-bg);
  color: var(--warn);
  font-size: 12.5px;
  line-height: 1.45;
}

.model-note {
  font-size: 12px;
  color: var(--muted);
  line-height: 1.45;
}
.model-note.warn { color: var(--warn); }
.model-note code { font-family: var(--mono); font-size: 11.5px; }
.model-note .link-btn { margin-left: 4px; }

/* Setup overview: one row per thing Scout connects to */
.setup-list { padding: 4px 18px; }
.setup-item {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 14px 0;
  border-top: 1px solid var(--line);
}
.setup-item:first-child { border-top: none; }
.setup-item { flex-wrap: wrap; }
.setup-item .setup-text { flex-basis: 220px; }
.setup-item .step-mark {
  flex-shrink: 0;
  width: 18px;
  height: 18px;
  border-radius: 50%;
  border: 1.5px solid var(--faint);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--on-acc);
}
.setup-item.done .step-mark { background: var(--ok); border-color: var(--ok); }
.setup-icon { flex-shrink: 0; color: var(--text2); }
.setup-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.setup-text strong { font-size: 13px; font-weight: 600; }
.setup-text span { font-size: 12px; color: var(--muted); overflow-wrap: anywhere; }
.setup-item button { flex-shrink: 0; min-width: 92px; justify-content: center; }
.setup-step .step-body { flex: 1; }
.setup-step > button { flex-shrink: 0; align-self: center; }
.empty-note .link-btn { margin-left: 6px; }

/* Not installed yet: a short checklist of what is missing, instead of a Start button that can only fail */
.setup-steps { display: flex; flex-direction: column; gap: 8px; }
.setup-step {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 10px 12px;
  border-radius: 9px;
  border: 1px solid var(--line);
  background: var(--code);
}
.setup-step > div { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.setup-step strong { font-size: 12.5px; }
.setup-step span { font-size: 12px; color: var(--muted); overflow-wrap: anywhere; }
.setup-step code { font-family: var(--mono); font-size: 11.5px; color: var(--text2); }
.setup-step .step-mark {
  flex-shrink: 0;
  width: 18px;
  height: 18px;
  margin-top: 1px;
  border-radius: 50%;
  border: 1.5px solid var(--faint);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--on-acc);
}
.setup-step.done .step-mark { background: var(--ok); border-color: var(--ok); }
.setup-step.done strong { color: var(--muted); }

.state-word {
  margin-left: 6px;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
}

/* "Advanced" folds away settings most people never need */
.advanced > summary {
  width: fit-content;
  padding: 2px 4px;
  border-radius: 5px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text2);
  cursor: pointer;
}
.advanced > summary:hover { color: var(--text); }
.advanced-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  margin-top: 12px;
}
details.card.advanced { display: block; }

.meta-strip,
.provider-grid,
.row-actions,
.swatches {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: center;
}
.pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 8px;
  border-radius: 999px;
  font-family: var(--mono);
  font-size: 10.5px;
  background: var(--chip);
  color: var(--muted);
  border: 1px solid var(--line2);
}
.pill.ok { background: var(--ok-bg); color: var(--ok); border-color: var(--ok-line); }
.pill.warn { background: var(--warn-bg); color: var(--warn); border-color: var(--warn-line); }

.prov-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 11px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text2);
  font-size: 12px;
  cursor: pointer;
}
.prov-check { color: var(--ok); }
.prov-chip.active {
  background: var(--acc-soft);
  border-color: var(--acc);
  color: var(--acc);
  font-weight: 600;
}

.form-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 12px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.field.full {
  grid-column: 1 / -1;
}
.field label {
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--faint);
}
.input,
.textarea {
  width: 100%;
  padding: 8px 10px;
  border-radius: 7px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--text);
  font-family: var(--mono);
  font-size: 12px;
}
.input-with-btn {
  display: flex;
  gap: 6px;
}
.eye-btn {
  width: 34px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--muted);
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}
.seg-inline {
  display: inline-flex;
  gap: 3px;
  padding: 3px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line);
}
.seg-inline button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
}
.seg-inline button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
}

.btn-primary,
.btn-ghost {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 12px;
  border-radius: 8px;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  white-space: nowrap;
  flex-shrink: 0;
}
.btn-primary:disabled,
.btn-ghost:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.btn-primary {
  background: var(--acc);
  color: var(--on-acc);
  border: none;
}
.btn-ghost {
  background: var(--subtle);
  color: var(--text);
  border: 1px solid var(--line2);
}

.search-mini { max-width: 210px; }
.mem-form {
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.mem-form-row {
  display: flex;
  gap: 7px;
  align-items: center;
}
.cat-select { width: 130px; flex-shrink: 0; }
.flex1 { flex: 1; }
.flex2 { flex: 2; }
.mem-grid {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.mem-card {
  padding: 10px 12px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.mem-card-top {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 4px;
  font-size: 12.5px;
}
.mem-card p {
  margin: 0;
  font-size: 12px;
  color: var(--text2);
}
.cat-pill {
  font-family: var(--mono);
  font-size: 10px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--acc-soft);
  color: var(--acc);
}
.icon-del {
  margin-left: auto;
  background: transparent;
  border: none;
  color: var(--faint);
  cursor: pointer;
  padding: 3px;
}
.icon-del:hover { color: var(--err); }
.empty-note { font-size: 12px; color: var(--muted); padding: 8px 0; }

.session-list { display: flex; flex-direction: column; gap: 6px; }
.session-date { flex-shrink: 0; color: var(--text2); white-space: nowrap; }
.session-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 10px;
  border-radius: 7px;
  background: var(--subtle);
  font-size: 12px;
}

.skills-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 10px;
}
.skill-card {
  padding: 14px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.skill-card.disabled { opacity: 0.55; }
.skill-card-top {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 8px;
}
.skill-title-wrap { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
.skill-title { font-size: 12.5px; font-weight: 600; }
.link-btn {
  align-self: flex-start;
  border: none;
  background: transparent;
  color: var(--acc);
  font-size: 11.5px;
  padding: 0;
  cursor: pointer;
}
.skill-preview {
  margin: 0;
  padding: 12px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 11.5px;
  white-space: pre-wrap;
  line-height: 1.5;
  max-height: 280px;
  overflow-y: auto;
}

/* Modern toggle switch */
.switch {
  position: relative;
  width: 34px;
  height: 19px;
  flex-shrink: 0;
}
.switch input { opacity: 0; width: 0; height: 0; }
/* The real checkbox is invisible, so the keyboard focus ring is drawn on the part you can see. */
.switch input:focus-visible + .slider {
  outline: 2px solid var(--focus-ring, var(--acc));
  outline-offset: 2px;
}
.slider {
  position: absolute;
  inset: 0;
  border-radius: 999px;
  background: var(--code);
  border: 1px solid var(--line2);
  cursor: pointer;
  transition: background 150ms;
}
.slider::before {
  content: '';
  position: absolute;
  width: 13px;
  height: 13px;
  left: 2px;
  top: 2px;
  border-radius: 50%;
  background: var(--muted);
  transition: transform 150ms, background 150ms;
}
.switch input:checked + .slider {
  background: var(--acc-soft);
  border-color: var(--acc);
}
.switch input:checked + .slider::before {
  transform: translateX(15px);
  background: var(--acc);
}

.pref-row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 16px;
  padding: 10px 0;
  border-top: 1px solid var(--line);
}
.pref-row:first-of-type { border-top: none; padding-top: 2px; }
.swatch {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  border-radius: 999px;
  background: var(--subtle);
  border: 1px solid var(--line);
  color: var(--text2);
  font-size: 12px;
  cursor: pointer;
}
.swatch.active { border-color: var(--acc); background: var(--acc-soft); color: var(--text); }
.dot { width: 9px; height: 9px; border-radius: 50%; }

.stats-grid {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 8px;
}
.stat-tile {
  padding: 10px 12px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.big { font-size: 16px; font-weight: 700; }
.kbd-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 8px;
}
.kbd-grid > div {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 7px 10px;
  border-radius: 7px;
  background: var(--subtle);
  font-size: 12px;
}
.kbd-grid kbd {
  font-family: var(--mono);
  font-size: 11px;
  padding: 2px 6px;
  border-radius: 5px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--acc);
}

.compact-search {
  max-width: 280px;
}
.shortcut-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.shortcut-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 12px;
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.sc-info {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}
.sc-cat {
  font-family: var(--mono);
  font-size: 10px;
  text-transform: uppercase;
  padding: 2px 6px;
  border-radius: 5px;
  background: var(--chip);
  color: var(--muted);
  flex-shrink: 0;
}
.sc-label {
  font-size: 12.5px;
  color: var(--text);
}
.sc-controls {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.sc-record-btn {
  padding: 4px 10px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text2);
  font-family: var(--mono);
  font-size: 11.5px;
  cursor: pointer;
}
.sc-record-btn:hover { border-color: var(--acc-border); color: var(--text); }
.sc-record-btn.customized { border-color: var(--acc-border); color: var(--acc); background: var(--acc-soft); }
.sc-record-btn.recording { border-color: var(--acc); background: var(--acc); color: var(--on-acc); font-weight: 600; }
.sc-reset-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.sc-reset-btn:hover { color: var(--warn); border-color: var(--warn-line); }
/* Why a key press was turned down, on its own line under the row */
.sc-note {
  flex-basis: 100%;
  margin: 0;
  font-size: 12px;
  line-height: 1.45;
  color: var(--warn);
}

.mono { font-family: var(--mono); }
.muted { color: var(--muted); font-size: 12px; }
.spin { animation: spin 1s linear infinite; }
@keyframes spin { from { transform: rotate(0); } to { transform: rotate(360deg); } }
</style>
