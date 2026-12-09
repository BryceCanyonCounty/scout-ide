<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue';
import {
  Cpu,
  KeyRound,
  Brain,
  Sparkles,
  Palette,
  BookOpenText,
  ShieldCheck,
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
  keybindingOverrides,
  resetAllShortcuts,
  resetShortcut,
  setShortcutKeys,
  SHORTCUT_CATALOG,
  type ShortcutActionId,
} from '@/composables/useKeybindings';
import { appUpdate, checkForAppUpdate, downloadAppUpdate, installAppUpdate } from '@/composables/useAppUpdate';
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
  selectByokProvider,
  localModelInstalled,
  localModelName,
  memories,
  providerHealth,
  refreshAgentHealth,
  refreshCloudModels,
  refreshMemoryAndSkills,
  scoutMdText,
  sessions,
  skills,
  slmInstall,
  slmStatus,
  toggleSkillEnabled,
  type ByokProvider,
} from '@/composables/useAgentConfig';
import {
  backend,
  type GitSetupInfo,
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
  autoHmrOnSave: boolean;
  hmrStatus?: HmrStatus | null;
  hmrInstalled?: boolean;
}>();

const emit = defineEmits<{
  (e: 'stats-updated', stats: RedLookupStats): void;
  (e: 'toggle-auto-hmr', val: boolean): void;
  (e: 'install-hmr'): void;
  (e: 'open-git-setup'): void;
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
const gitRepoName = computed(() => {
  const url = gitInfo.value?.remote_url ?? '';
  const m = url.match(/[:/]([^/:]+\/[^/]+?)(?:\.git)?$/);
  return m ? m[1] : url;
});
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
}

const setupItems = computed<SetupItem[]>(() => {
  const hasFolder = Boolean(props.workspaceRoot);
  const git = gitInfo.value;

  let modelStatus = 'Chat and inline edits need a model. Use the built-in one, or add your own API key.';
  if (localModelInstalled.value) modelStatus = `${localModelName.value} is installed on this PC.`;
  else if (anyModelConfigured.value) modelStatus = `Using ${BYOK_PRESETS[agentConfig.byokProvider].label} with your key.`;

  let gitStatus = 'Keep a history of your changes and back your work up to GitHub.';
  let gitAction = 'Set up';
  if (!hasFolder) gitStatus = 'Open a folder first, then connect it to GitHub.';
  else if (git && !git.git_installed) gitStatus = 'Git is not installed on this PC yet. Setup shows you where to get it.';
  else if (git?.remote_url) {
    gitStatus = `Connected to ${gitRepoName.value}.`;
    gitAction = 'Open';
  } else if (git?.is_git_repo) {
    gitStatus = 'Changes are tracked on this PC, but not backed up to GitHub yet.';
    gitAction = 'Connect';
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
      title: 'Scout AI',
      status: modelStatus,
      done: anyModelConfigured.value,
      action: anyModelConfigured.value ? 'Manage' : 'Set up',
      run: () => (section.value = 'ai'),
    },
    {
      id: 'git',
      icon: GitBranch,
      title: 'Git & GitHub',
      status: gitStatus,
      done: Boolean(git?.remote_url),
      action: gitAction,
      run: () => emit('open-git-setup'),
    },
    {
      id: 'reload',
      icon: Zap,
      title: 'Live reload',
      status: reloadStatus,
      done: liveReloadConnected.value,
      action: liveReloadConnected.value ? 'Manage' : 'Set up',
      run: () => (section.value = 'livereload'),
    },
    {
      id: 'data',
      icon: BookOpenText,
      title: 'RedLookup data',
      status:
        lookupTotal.value > 0
          ? `${lookupTotal.value.toLocaleString()} natives, objects, peds and more, ready offline.`
          : 'The offline reference has not been loaded yet.',
      done: lookupTotal.value > 0,
      action: lookupTotal.value > 0 ? 'Manage' : 'Load',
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
const syncing = ref(false);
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

function startRecordingShortcut(id: ShortcutActionId) {
  recordingAction.value = id;
  const onCapture = (ev: KeyboardEvent) => {
    ev.preventDefault();
    ev.stopPropagation();
    if (ev.key === 'Escape') {
      recordingAction.value = null;
      window.removeEventListener('keydown', onCapture, true);
      return;
    }
    const combo = eventToShortcutString(ev);
    if (!combo) return;
    setShortcutKeys(id, combo);
    recordingAction.value = null;
    window.removeEventListener('keydown', onCapture, true);
    emit('toast', `Updated shortcut → ${combo}`);
  };
  window.addEventListener('keydown', onCapture, true);
}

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
      return appUpdate.error;
    default:
      return 'Scout checks for updates by itself when it starts.';
  }
});
const updateLastChecked = computed(() =>
  appUpdate.lastChecked
    ? `Last checked ${new Date(appUpdate.lastChecked).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}`
    : ''
);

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
    emit('toast', 'Scout model installed. Press Start to use it.');
  } else if (ok) {
    emit('toast', 'Runtime installed. The model file still needs adding by hand.');
  }
}

watch(
  () => [section.value, localModelInstalled.value] as const,
  ([sec, installed]) => {
    if (sec === 'ai' && !installed && !slmInstall.plan && !slmInstall.running) loadSlmInstallPlan();
  },
  { immediate: true }
);

async function toggleLocalScout() {
  try {
    if (slmStatus.value?.running) {
      slmStatus.value = await backend.stopSlm();
      emit('toast', 'Stopped Scout 1.0 local runtime');
    } else {
      slmStatus.value = await backend.startSlm();
      emit('toast', `Started ${slmStatus.value.model_tier} (${slmStatus.value.execution_mode})`);
    }
  } catch (err) {
    emit('toast', String(err));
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
    emit('toast', `Saved memory "${saved.title}"`);
  } catch (err) {
    emit('toast', String(err));
  }
}

async function removeMemory(id: number) {
  try {
    await backend.deleteMemory(id, props.workspaceRoot);
    memories.value = memories.value.filter((m) => m.id !== id);
    emit('toast', 'Deleted memory');
  } catch (err) {
    emit('toast', String(err));
  }
}

function insertScoutMdStarter() {
  scoutMdText.value = `# RedM Server Rules (SCOUT.md)\n\n- **Primary Framework:** Feather Core + bcc-utils (or VORP Core)\n- **SQL:** Always use parameterized \`MySQL.prepare.await\` with \`?\` placeholders\n- **Performance:** Keep idle client \`resmon\` at 0.00ms via adaptive \`Wait(sleep)\`\n- **HMR Safety:** Clean up prompts, blips, peds, objects & \`SetNuiFocus(false, false)\` in \`onResourceStop\`\n`;
}

async function saveScoutMd() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open your server folder first, then save project instructions');
    return;
  }
  try {
    const p = await backend.saveScoutMd(props.workspaceRoot, scoutMdText.value);
    emit('toast', `Saved ${p}`);
  } catch (err) {
    emit('toast', String(err));
  }
}

async function inspectSkill(name: string) {
  const full = await backend.readSkill(name, props.workspaceRoot);
  if (full) {
    previewSkill.value = full;
  } else {
    const sum = skills.value.find((s) => s.name === name);
    if (sum) {
      previewSkill.value = {
        ...sum,
        body: `# ${sum.name}\n\n${sum.description}\n\n*(Full procedural SKILL.md markdown loads automatically in desktop mode when Scout calls \`load_skill\`.)*`,
      };
    }
  }
}

async function createSkill() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open your server folder first, then create a skill');
    return;
  }
  if (!newSkillName.value.trim() || !newSkillDesc.value.trim()) return;
  try {
    const p = await backend.createWorkspaceSkill(
      props.workspaceRoot,
      newSkillName.value.trim(),
      newSkillDesc.value.trim(),
      newSkillBody.value
    );
    creatingSkill.value = false;
    newSkillName.value = '';
    newSkillDesc.value = '';
    await refreshMemoryAndSkills(props.workspaceRoot);
    emit('toast', `Created workspace skill at ${p}`);
  } catch (err) {
    emit('toast', String(err));
  }
}

async function resyncDb() {
  syncing.value = true;
  try {
    const next = await backend.syncRedLookupData(customDataDir.value);
    emit('stats-updated', next);
    emit('toast', `Loaded ${next.total.toLocaleString()} RedLookup entries`);
  } catch (err) {
    emit('toast', `Sync failed: ${String(err)}`);
  } finally {
    syncing.value = false;
  }
}

async function generateStubs() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open your server folder first, then create the definitions file');
    return;
  }
  generatingStubs.value = true;
  try {
    const msg = await backend.generateLuaLsDefs(props.workspaceRoot);
    emit('toast', msg);
  } catch (err) {
    emit('toast', String(err));
  } finally {
    generatingStubs.value = false;
  }
}

onMounted(() => {
  refreshAgentHealth();
  refreshMemoryAndSkills(props.workspaceRoot);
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

      <nav class="nav-list">
        <button :class="{ active: section === 'setup' }" @click="section = 'setup'">
          <ListChecks :size="15" />
          <span>Setup</span>
          <span class="nav-count" :class="{ ok: setupDoneCount === setupItems.length }">
            {{ setupDoneCount }}/{{ setupItems.length }}
          </span>
        </button>

        <div class="nav-group">Scout AI</div>
        <button :class="{ active: section === 'ai' }" @click="section = 'ai'">
          <Cpu :size="15" />
          <span>Models</span>
        </button>
        <button :class="{ active: section === 'memory' }" @click="section = 'memory'">
          <Brain :size="15" />
          <span>Memory</span>
          <span class="nav-count">{{ memories.length }}</span>
        </button>
        <button :class="{ active: section === 'skills' }" @click="section = 'skills'">
          <Sparkles :size="15" />
          <span>Skills</span>
          <span class="nav-count">{{ enabledSkillNames.length }}/{{ skills.length }}</span>
        </button>

        <div class="nav-group">Editor</div>
        <button :class="{ active: section === 'editor' }" @click="section = 'editor'">
          <Palette :size="15" />
          <span>Appearance</span>
        </button>
        <button :class="{ active: section === 'shortcuts' }" @click="section = 'shortcuts'">
          <Keyboard :size="15" />
          <span>Keyboard Shortcuts</span>
        </button>

        <div class="nav-group">RedM</div>
        <button :class="{ active: section === 'livereload' }" @click="section = 'livereload'">
          <Zap :size="15" />
          <span>Live Reload</span>
        </button>
        <button :class="{ active: section === 'redlookup' }" @click="section = 'redlookup'">
          <BookOpenText :size="15" />
          <span>RedLookup Data</span>
        </button>

        <div class="nav-group">Scout IDE</div>
        <button :class="{ active: section === 'updates' }" @click="section = 'updates'">
          <ArrowUpCircle :size="15" />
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
              <span class="step-mark"><Check v-if="item.done" :size="12" /></span>
              <component :is="item.icon" :size="17" class="setup-icon" />
              <div class="setup-text">
                <strong>{{ item.title }}</strong>
                <span>{{ item.status }}</span>
              </div>
              <button :class="item.id === nextSetupId ? 'btn-primary' : 'btn-ghost'" @click="item.run()">
                {{ item.action }}
              </button>
            </div>
          </section>
        </template>

        <template v-else-if="section === 'ai'">
          <div class="sec-head">
            <div>
              <h1>Models</h1>
              <p>Scout can think with the built-in model on this PC, or with a cloud model using your own API key.</p>
            </div>
            <button class="btn-ghost" @click="refreshAgentHealth">
              <RefreshCw :size="13" /> Check again
            </button>
          </div>

          <!-- Active Engine Choice -->
          <section class="card">
            <div class="card-head">
              <h3>Scout uses</h3>
              <div class="seg-inline">
                <button :class="{ active: agentConfig.mode === 'slm' }" @click="agentConfig.mode = 'slm'">
                  <Cpu :size="13" /> Built-in, on this PC
                </button>
                <button :class="{ active: agentConfig.mode === 'byok' }" @click="agentConfig.mode = 'byok'">
                  <KeyRound :size="13" /> Cloud, with my key
                </button>
              </div>
            </div>
            <p class="desc">
              Either way Scout gets the same tools: RedLookup, the Lua simulator, memory and skills.
            </p>
          </section>

          <!-- Built-in Scout 1.0 Card -->
          <section class="card" :class="{ highlighted: agentConfig.mode === 'slm' }">
            <div class="card-head">
              <div class="title-row">
                <span class="status-dot" :class="{ live: slmStatus?.running }"></span>
                <div>
                  <h3>Built-in Scout model</h3>
                  <div class="sub">Runs on this PC, offline. Trained on RedLookup, Cfx.re internals and the major RedM frameworks.</div>
                </div>
              </div>
              <button v-if="localModelInstalled" class="btn-primary" @click="toggleLocalScout">
                <Square v-if="slmStatus?.running" :size="12" />
                <Play v-else :size="12" />
                {{ slmStatus?.running ? 'Stop' : 'Start' }}
              </button>
              <button v-else-if="slmInstall.running" class="btn-ghost" @click="cancelLocalModelInstall">
                <X :size="13" /> Cancel
              </button>
              <button v-else-if="canInstallLocalModel" class="btn-primary" @click="runLocalInstall">
                <Download :size="13" /> Install{{ installSize ? ` (${installSize})` : '' }}
              </button>
              <span v-else class="pill">Not installed</span>
            </div>

            <div v-if="!localModelInstalled" class="setup-steps">
              <div v-if="slmInstall.running" class="install-progress" role="status">
                <div class="install-line">
                  <span>{{ installLine }}</span>
                  <span v-if="slmInstall.progress?.phase === 'downloading' && slmInstall.progress.total" class="mono">
                    {{ installPercent }}%
                  </span>
                </div>
                <div class="install-bar" :class="{ busy: slmInstall.progress?.phase !== 'downloading' }">
                  <span :style="{ width: `${slmInstall.progress?.phase === 'downloading' ? installPercent : 100}%` }"></span>
                </div>
                <span class="install-hint">You can keep working. Cancel keeps what has downloaded so far.</span>
              </div>
              <div v-else-if="slmInstall.error" class="install-error" role="alert">
                {{ slmInstall.error }}
              </div>

              <div class="setup-step" :class="{ done: slmStatus?.model_present }">
                <span class="step-mark"><Check v-if="slmStatus?.model_present" :size="12" /></span>
                <div>
                  <strong>Model file</strong>
                  <span v-if="slmStatus?.model_present">On this PC.</span>
                  <span v-else-if="modelDownloadable">
                    {{ slmInstall.plan?.model ? `${formatBytes(slmInstall.plan.model.size)} download. ` : '' }}Install fetches it for you.
                  </span>
                  <span v-else>
                    Not available to download yet. Put <code>scout-1-q4_k_m.gguf</code> in
                    <code>%LOCALAPPDATA%\scout-ide\models\</code>, then press Check again.
                  </span>
                </div>
              </div>
              <div class="setup-step" :class="{ done: slmStatus?.llama_server_present }">
                <span class="step-mark"><Check v-if="slmStatus?.llama_server_present" :size="12" /></span>
                <div>
                  <strong>Runtime</strong>
                  <span v-if="slmStatus?.llama_server_present">On this PC.</span>
                  <span v-else>
                    {{ slmInstall.plan?.runtime ? `${formatBytes(slmInstall.plan.runtime.size)} download. ` : '' }}The
                    program that runs the model (llama.cpp, from its official releases). Install fetches it for you.
                  </span>
                </div>
              </div>
              <p class="desc">
                Everything goes in <code>%LOCALAPPDATA%\scout-ide\</code> and each download is checked before it is
                used. Prefer not to install anything? Add a cloud API key below instead.
              </p>
            </div>

            <div v-if="localModelInstalled" class="tier-grid">
              <button
                class="tier-card"
                :class="{ active: agentConfig.slmModel === 'scout-1' }"
                @click="agentConfig.slmModel = 'scout-1'; agentConfig.mode = 'slm'"
              >
                <div class="tier-top">
                  <strong>Scout 1.0</strong>
                  <span class="pill ok">Recommended</span>
                </div>
                <span class="muted">Full RedM coding, tool-calling, screenshot vision &amp; 32K context (~2.6 GB local).</span>
              </button>
              <button
                class="tier-card"
                :class="{ active: agentConfig.slmModel === 'scout-1-lite' }"
                @click="agentConfig.slmModel = 'scout-1-lite'; agentConfig.mode = 'slm'"
              >
                <div class="tier-top">
                  <strong>Scout 1.0 Lite</strong>
                  <span class="pill">Ultra-Fast / CPU</span>
                </div>
                <span class="muted">Lightweight tier ideal for low-VRAM laptops or CPU-only mode while RedM runs (~1.3 GB).</span>
              </button>
            </div>

            <div v-if="localModelInstalled" class="meta-strip">
              <span
                class="pill"
                :class="{ warn: slmStatus?.rdr2_running, ok: !slmStatus?.rdr2_running }"
                :title="slmStatus?.rdr2_running ? 'RedM is using your graphics card, so Scout runs on the CPU to keep the game smooth.' : 'Your graphics card is free, so Scout can use it for faster answers.'"
              >
                <Zap :size="12" />
                {{ slmStatus?.rdr2_running ? 'Game is running — Scout uses the CPU' : 'Graphics card free — full speed' }}
              </span>
            </div>
          </section>

          <!-- BYOK Cloud Card -->
          <section class="card" :class="{ highlighted: agentConfig.mode === 'byok' }">
            <div class="card-head">
              <div>
                <h3>Cloud model, with your own API key</h3>
                <div class="sub">Each provider keeps its own key. Keys stay in memory for this session only and are never written to disk or git.</div>
              </div>
              <span class="pill" :class="{ ok: agentConfig.apiKey.trim().length > 0 }">
                {{ agentConfig.apiKey.trim() ? 'Key added' : 'No key yet' }}
              </span>
            </div>

            <div class="provider-grid">
              <button
                v-for="(cfg, id) in BYOK_PRESETS"
                :key="id"
                class="prov-chip"
                :class="{ active: agentConfig.byokProvider === id }"
                :title="providerHasKey(id as ByokProvider) ? 'Key added for this session' : undefined"
                @click="selectByokProvider(id as ByokProvider); agentConfig.mode = 'byok'"
              >
                <Check v-if="providerHasKey(id as ByokProvider)" :size="12" class="prov-check" />
                {{ cfg.label }}
              </button>
            </div>

            <div class="form-grid">
              <div class="field">
                <label>API key</label>
                <div class="input-with-btn">
                  <input
                    v-model="agentConfig.apiKey"
                    :type="showKey ? 'text' : 'password'"
                    class="input"
                    :placeholder="BYOK_PRESETS[agentConfig.byokProvider].placeholderKey"
                  />
                  <button class="eye-btn" :title="showKey ? 'Hide key' : 'Show key'" @click="showKey = !showKey">
                    <EyeOff v-if="showKey" :size="14" />
                    <Eye v-else :size="14" />
                  </button>
                </div>
              </div>

              <div v-if="agentConfig.byokProvider === 'custom'" class="field">
                <label>Endpoint address</label>
                <input v-model="agentConfig.customBaseUrl" class="input" placeholder="https://api.example.com/v1" />
              </div>

              <div class="field full">
                <label>Model</label>
                <ModelPicker
                  v-model="agentConfig.byokModel"
                  :options="cloudModelOptions"
                  :loading="cloudModels.status === 'loading'"
                  :suggested="BYOK_PRESETS[agentConfig.byokProvider].defaultModel"
                  :placeholder="agentConfig.byokProvider === 'custom' ? 'The model name your endpoint expects' : 'Choose a model'"
                  @open="loadCloudModelsIfNeeded"
                />
                <div class="model-note" :class="{ warn: cloudModels.status === 'error' || cloudModelMissing }">
                  <template v-if="cloudModels.status === 'loading'">
                    Loading the models from {{ BYOK_PRESETS[agentConfig.byokProvider].shortLabel }}…
                  </template>
                  <template v-else-if="cloudModels.status === 'error' && cloudModels.provider === agentConfig.byokProvider">
                    {{ cloudModels.error }}
                    {{ cloudModelOptions.length ? 'Showing a short built-in list for now.' : '' }}
                    <button class="link-btn" @click="refreshCloudModels">Try again</button>
                  </template>
                  <template v-else-if="cloudModelMissing">
                    <code>{{ agentConfig.byokModel }}</code> is not in
                    {{ BYOK_PRESETS[agentConfig.byokProvider].shortLabel }}'s list for this key. It may have been
                    retired. Pick one from the list.
                  </template>
                  <template v-else-if="cloudModels.status === 'ready' && cloudModels.provider === agentConfig.byokProvider">
                    {{ cloudModels.items.length }} models loaded live from
                    {{ BYOK_PRESETS[agentConfig.byokProvider].shortLabel }}.
                    <button class="link-btn" @click="refreshCloudModels">Refresh</button>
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

          <!-- RedLookup MCP -->
          <section class="card">
            <div class="card-head">
              <div>
                <h3>RedLookup MCP Server</h3>
                <div class="sub">Connects Scout directly to live redlookup.com MCP tools alongside your offline 29,967-entry DB.</div>
              </div>
              <span class="pill" :class="{ ok: providerHealth?.redlookup_mcp_online }">
                {{ providerHealth?.redlookup_mcp_online ? 'Connected' : 'Using offline database' }}
              </span>
            </div>
            <input
              v-model="agentConfig.mcpUrl"
              class="input"
              placeholder="http://localhost:3001/mcp or https://redlookup.com/mcp"
            />
          </section>
        </template>

        <!-- 2. MEMORY & SCOUT.MD -->
        <template v-else-if="section === 'memory'">
          <div class="sec-head">
            <div>
              <h1>Memory</h1>
              <p>What Scout remembers about this project between chats.</p>
            </div>
          </div>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>Project instructions</h3>
                <div class="sub">
                  Rules Scout reads at the start of every chat in this folder. Saved as <code>SCOUT.md</code> in your project.
                </div>
              </div>
              <div class="row-actions">
                <button class="btn-ghost" @click="insertScoutMdStarter">
                  <FileText :size="13" /> Insert Starter
                </button>
                <button class="btn-primary" @click="saveScoutMd">
                  <Check :size="13" /> Save
                </button>
              </div>
            </div>
            <textarea
              v-model="scoutMdText"
              rows="6"
              class="textarea"
              placeholder="How your server is set up: framework, database tables, naming rules, things Scout should never do…"
            ></textarea>
          </section>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>Saved notes ({{ memories.length }})</h3>
                <div class="sub">
                  Facts, gotchas and preferences. Scout adds these on its own as it learns your project. You can add or delete them here.
                </div>
              </div>
              <input v-model="memFilter" class="input search-mini" placeholder="Filter notes…" />
            </div>

            <div class="mem-form">
              <div class="mem-form-row">
                <select v-model="newMemCategory" class="input cat-select" aria-label="Kind of note">
                  <option v-for="k in MEMORY_KINDS" :key="k.value" :value="k.value">{{ k.label }}</option>
                </select>
                <input v-model="newMemTitle" class="input flex1" placeholder="Short title" />
              </div>
              <div class="mem-form-row">
                <input v-model="newMemContent" class="input flex1" placeholder="What should Scout remember?" @keydown.enter="addMemory" />
                <button class="btn-primary" @click="addMemory"><Plus :size="13" /> Add Note</button>
              </div>
            </div>

            <div class="mem-grid">
              <div v-for="m in filteredMemories" :key="m.id" class="mem-card">
                <div class="mem-card-top">
                  <span class="cat-pill">{{ memoryKindLabel(m.category) }}</span>
                  <strong>{{ m.title }}</strong>
                  <button class="icon-del" title="Delete this note" @click="removeMemory(m.id)">
                    <Trash2 :size="13" />
                  </button>
                </div>
                <p>{{ m.content }}</p>
              </div>
              <div v-if="filteredMemories.length === 0" class="empty-note">
                {{ memFilter.trim() ? 'No notes match that filter.' : 'Nothing saved yet. Scout adds notes on its own as it learns your project.' }}
              </div>
            </div>
          </section>

          <section v-if="sessions.length" class="card">
            <h3>Past chats ({{ sessions.length }})</h3>
            <div class="session-list">
              <div v-for="s in sessions" :key="s.id" class="session-row">
                <span class="mono">{{ s.id }}</span>
                <span class="muted flex1">{{ s.preview }}</span>
                <span class="pill">{{ s.turns }} turns</span>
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
            <button class="btn-primary" @click="creatingSkill = !creatingSkill">
              <Plus :size="13" /> New Skill
            </button>
          </div>

          <section v-if="creatingSkill" class="card highlighted">
            <div class="card-head">
              <div>
                <h3>New skill for this project</h3>
                <div class="sub">Saved in your project under <code>.scout/skills/</code>, so it travels with the code.</div>
              </div>
              <button class="icon-del" title="Cancel" @click="creatingSkill = false"><X :size="15" /></button>
            </div>
            <div class="form-grid">
              <div class="field">
                <label>Name</label>
                <input v-model="newSkillName" class="input" placeholder="my-server-economy" />
              </div>
              <div class="field">
                <label>When should Scout use it?</label>
                <input v-model="newSkillDesc" class="input" placeholder="Anything touching money, banking or shops on our server" />
              </div>
              <div class="field full">
                <label>Instructions</label>
                <textarea v-model="newSkillBody" rows="5" class="textarea"></textarea>
              </div>
            </div>
            <div class="row-actions" style="justify-content: flex-end;">
              <button class="btn-primary" @click="createSkill">Create Skill</button>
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
                  <span class="pill">{{ sk.source }}</span>
                </div>
                <label class="switch" :title="agentConfig.disabledSkills.includes(sk.name) ? 'Off. Scout will not use this skill' : 'On'">
                  <input
                    type="checkbox"
                    :checked="!agentConfig.disabledSkills.includes(sk.name)"
                    @change="toggleSkillEnabled(sk.name)"
                  />
                  <span class="slider"></span>
                </label>
              </div>
              <p class="desc">{{ sk.description }}</p>
              <button class="link-btn" @click="inspectSkill(sk.name)">Read the guide →</button>
            </div>
          </div>

          <section v-if="previewSkill" class="card highlighted">
            <div class="card-head">
              <div>
                <h3 class="mono">{{ previewSkill.name }}</h3>
                <div class="sub">{{ previewSkill.description }}</div>
              </div>
              <button class="icon-del" title="Close" @click="previewSkill = null"><X :size="15" /></button>
            </div>
            <pre class="skill-preview">{{ previewSkill.body }}</pre>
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
              <div class="seg-inline">
                <button :class="{ active: prefs.theme === 'dark' }" @click="prefs.theme = 'dark'">Saloon Dark</button>
                <button :class="{ active: prefs.theme === 'light' }" @click="prefs.theme = 'light'">Parchment Light</button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Accent color</strong>
                <div class="sub">Used for the active tab, main buttons and highlights.</div>
              </div>
              <div class="swatches">
                <button
                  v-for="s in ACCENT_SWATCHES"
                  :key="s.id"
                  class="swatch"
                  :class="{ active: prefs.accent === s.id }"
                  @click="prefs.accent = s.id"
                >
                  <span class="dot" :style="{ background: s.hex }"></span>
                  <span>{{ s.label }}</span>
                </button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Spacing</strong>
                <div class="sub">Compact fits more on a small screen and hides the sidebar labels.</div>
              </div>
              <div class="seg-inline">
                <button :class="{ active: prefs.density === 'comfortable' }" @click="prefs.density = 'comfortable'">Comfortable</button>
                <button :class="{ active: prefs.density === 'compact' }" @click="prefs.density = 'compact'">Compact</button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Animations</strong>
                <div class="sub">Turn these down if movement is distracting.</div>
              </div>
              <div class="seg-inline">
                <button :class="{ active: prefs.motion === 'playful' }" @click="prefs.motion = 'playful'">Playful</button>
                <button :class="{ active: prefs.motion === 'calm' }" @click="prefs.motion = 'calm'">Calm</button>
                <button :class="{ active: prefs.motion === 'off' }" @click="prefs.motion = 'off'">Off</button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Scout the mascot</strong>
                <div class="sub">How much of Scout you see around the app.</div>
              </div>
              <div class="seg-inline">
                <button :class="{ active: prefs.scoutVisibility === 'lively' }" @click="prefs.scoutVisibility = 'lively'">Lively</button>
                <button :class="{ active: prefs.scoutVisibility === 'logo' }" @click="prefs.scoutVisibility = 'logo'">Logo only</button>
                <button :class="{ active: prefs.scoutVisibility === 'hidden' }" @click="prefs.scoutVisibility = 'hidden'">Hidden</button>
              </div>
            </div>
          </section>

          <section class="card">
            <h3>Saving</h3>
            <div class="pref-row">
              <div>
                <strong>Tidy code when I save</strong>
                <div class="sub">Formats Lua and JSON each time you press Ctrl+S. You can always format by hand with Shift+Alt+F.</div>
              </div>
              <div class="seg-inline">
                <button :class="{ active: prefs.formatOnSave }" @click="prefs.formatOnSave = true">On</button>
                <button :class="{ active: !prefs.formatOnSave }" @click="prefs.formatOnSave = false">Off</button>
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
              <div class="seg-inline">
                <button :class="{ active: prefs.snippetLang === 'lua' }" @click="prefs.snippetLang = 'lua'">Lua</button>
                <button :class="{ active: prefs.snippetLang === 'invoke' }" @click="prefs.snippetLang = 'invoke'">InvokeNative</button>
                <button :class="{ active: prefs.snippetLang === 'js' }" @click="prefs.snippetLang = 'js'">JS</button>
                <button :class="{ active: prefs.snippetLang === 'cs' }" @click="prefs.snippetLang = 'cs'">C#</button>
              </div>
            </div>
            <div class="pref-row">
              <strong>Hash numbers</strong>
              <div class="seg-inline">
                <button :class="{ active: prefs.hashFormat === 'hex' }" @click="prefs.hashFormat = 'hex'">Hex (0x…)</button>
                <button :class="{ active: prefs.hashFormat === 'signed' }" @click="prefs.hashFormat = 'signed'">Signed</button>
                <button :class="{ active: prefs.hashFormat === 'unsigned' }" @click="prefs.hashFormat = 'unsigned'">Unsigned</button>
              </div>
            </div>
            <div class="pref-row">
              <strong>Native names</strong>
              <div class="seg-inline">
                <button :class="{ active: prefs.nativeCase === 'pascal' }" @click="prefs.nativeCase = 'pascal'">CreateObject</button>
                <button :class="{ active: prefs.nativeCase === 'screaming' }" @click="prefs.nativeCase = 'screaming'">CREATE_OBJECT</button>
              </div>
            </div>
          </section>
        </template>

        <!-- 5. KEYBOARD SHORTCUTS EDITOR -->
        <template v-else-if="section === 'shortcuts'">
          <div class="sec-head">
            <div>
              <h1>Keyboard Shortcuts</h1>
              <p>Click a shortcut, then press the keys you want. It takes effect right away.</p>
            </div>
            <button
              class="btn-ghost"
              @click="resetAllShortcuts(); emit('toast', 'All shortcuts are back to their defaults')"
            >
              <RotateCcw :size="13" /> Reset All
            </button>
          </div>

          <section class="card">
            <div class="card-head">
              <h3>Shortcuts you can change</h3>
              <input
                v-model="shortcutFilter"
                class="input compact-search"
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
                    class="sc-record-btn"
                    :class="{ recording: recordingAction === sc.id, customized: Boolean(keybindingOverrides[sc.id]) }"
                    title="Click, then press the new keys (Esc to cancel)"
                    @click="startRecordingShortcut(sc.id)"
                  >
                    {{ recordingAction === sc.id ? 'Press keys…' : getShortcutKeys(sc.id) }}
                  </button>
                  <button
                    v-if="keybindingOverrides[sc.id]"
                    class="sc-reset-btn"
                    title="Reset to default"
                    @click="resetShortcut(sc.id); emit('toast', `Reset ${sc.label} to ${sc.defaultKeys}`)"
                  >
                    <RotateCcw :size="12" />
                  </button>
                </div>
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
                <span class="step-mark"><Check v-if="hmrInstalled || liveReloadConnected" :size="12" /></span>
                <div class="step-body">
                  <strong>Add the helper to your server</strong>
                  <span>
                    Scout adds a small resource called <code>scout-hmr</code> to your server folder. It restarts your
                    resource for you and cleans up leftover prompts, blips and menus.
                  </span>
                </div>
                <button
                  :class="hmrInstalled || liveReloadConnected ? 'btn-ghost' : 'btn-primary'"
                  :disabled="!workspaceRoot"
                  :title="workspaceRoot ? '' : 'Open your server folder first'"
                  @click="emit('install-hmr')"
                >
                  <Zap :size="13" /> {{ hmrInstalled || liveReloadConnected ? 'Add Again' : 'Add to My Server' }}
                </button>
              </div>
              <div class="setup-step" :class="{ done: liveReloadConnected }">
                <span class="step-mark"><Check v-if="liveReloadConnected" :size="12" /></span>
                <div class="step-body">
                  <strong>Start your server</strong>
                  <span>
                    Use Start server in the Server Console panel at the bottom, or start it the way you normally do.
                    This turns green once the helper checks in.
                  </span>
                </div>
              </div>
            </div>
            <div v-if="!workspaceRoot" class="empty-note">
              Open your server folder first.
              <button class="link-btn" @click="emit('open-folder')">Open Folder</button>
            </div>
          </section>

          <section class="card">
            <div class="pref-row">
              <div>
                <strong>Reload when I save</strong>
                <div class="sub">Every Ctrl+S on a Lua file reloads that resource in game. Same switch as the Live pill in the title bar.</div>
              </div>
              <div class="seg-inline">
                <button :class="{ active: autoHmrOnSave }" @click="emit('toggle-auto-hmr', true)">On</button>
                <button :class="{ active: !autoHmrOnSave }" @click="emit('toggle-auto-hmr', false)">Off</button>
              </div>
            </div>
          </section>
        </template>

        <!-- 7. REDLOOKUP DATA -->
        <template v-else-if="section === 'updates'">
          <div class="sec-head">
            <div>
              <h1>Updates</h1>
              <p>Scout IDE keeps itself up to date. You choose when it restarts.</p>
            </div>
            <span v-if="appUpdate.currentVersion" class="pill">Version {{ appUpdate.currentVersion }}</span>
          </div>

          <section class="card" :class="{ highlighted: appUpdate.status === 'available' || appUpdate.status === 'ready' }">
            <div class="card-head">
              <div>
                <h3>{{ updateHeadline }}</h3>
                <div v-if="updateLastChecked" class="sub">{{ updateLastChecked }}</div>
              </div>
              <button v-if="appUpdate.status === 'available'" class="btn-primary" @click="downloadAppUpdate">
                <Download :size="13" /> Update
              </button>
              <button v-else-if="appUpdate.status === 'ready'" class="btn-primary" @click="installAppUpdate">
                <RefreshCw :size="13" /> Restart now
              </button>
              <button v-else class="btn-ghost" :disabled="updateBusy" @click="checkForAppUpdate()">
                <RefreshCw :size="13" /> Check for updates
              </button>
            </div>
            <div v-if="appUpdate.status === 'downloading'" class="install-bar" :class="{ busy: !appUpdate.total }">
              <span
                :style="{ width: appUpdate.total ? `${Math.round((appUpdate.received / appUpdate.total) * 100)}%` : '100%' }"
              ></span>
            </div>
            <template v-if="appUpdate.notes && (appUpdate.status === 'available' || appUpdate.status === 'ready')">
              <h3>What's new in {{ appUpdate.version }}</h3>
              <p class="desc update-notes">{{ appUpdate.notes }}</p>
            </template>
            <p class="desc">
              Updates come from Scout IDE's official releases and are checked against the publisher's signature before
              they install. Your files, settings and models are not touched.
            </p>
          </section>
        </template>

        <template v-else-if="section === 'redlookup'">
          <div class="sec-head">
            <div>
              <h1>RedLookup Data</h1>
              <p>The offline reference Scout searches for natives, objects, peds and controls.</p>
            </div>
            <span class="pill" :class="lookupTotal > 0 ? 'ok' : 'warn'">
              {{ lookupTotal > 0 ? `${lookupTotal.toLocaleString()} entries` : 'Not loaded' }}
            </span>
          </div>

          <section class="card">
            <h3>What's loaded</h3>
            <div v-if="stats" class="stats-grid">
              <div class="stat-tile"><span class="mono big">{{ stats.total.toLocaleString() }}</span><span class="muted">Total</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.natives.toLocaleString() }}</span><span class="muted">Natives</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.objects.toLocaleString() }}</span><span class="muted">Objects</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.peds.toLocaleString() }}</span><span class="muted">Peds</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.controls.toLocaleString() }}</span><span class="muted">Controls</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.blips.toLocaleString() }}</span><span class="muted">Blips</span></div>
            </div>
            <div v-else class="empty-note">Nothing loaded yet. Point Scout at the data folder below, then press Reload Data.</div>
            <div class="field">
              <label>Data folder</label>
              <input v-model="customDataDir" class="input" placeholder="Folder that holds the RedLookup data files" />
              <div class="sub">Where Scout loads its reference from. Change it only if you keep your own copy of the data.</div>
            </div>
            <div class="row-actions">
              <button class="btn-ghost" :disabled="syncing || !customDataDir.trim()" @click="resyncDb">
                <RefreshCw :size="13" :class="{ spin: syncing }" />
                {{ syncing ? 'Loading…' : 'Reload Data' }}
              </button>
            </div>
          </section>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>Autocomplete for natives</h3>
                <div class="sub">
                  Writes a definitions file to <code>.scout/rdr3_natives.lua</code> in your project, so the Lua
                  extension in VS Code and other editors can autocomplete RedM natives too.
                </div>
              </div>
              <button class="btn-ghost" :disabled="generatingStubs || !workspaceRoot" @click="generateStubs">
                <FileText :size="13" />
                {{ generatingStubs ? 'Writing…' : 'Create Definitions File' }}
              </button>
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

.tier-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 10px;
}
.tier-card {
  padding: 12px;
  border-radius: 9px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text);
  text-align: left;
  display: flex;
  flex-direction: column;
  gap: 6px;
  cursor: pointer;
}
.tier-card.active {
  border-color: var(--acc);
  background: var(--acc-soft);
}
.tier-top {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 13px;
}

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
  outline: none;
}
.input:focus,
.textarea:focus {
  border-color: var(--acc);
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
  align-items: center;
  justify-content: space-between;
  gap: 12px;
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

.mono { font-family: var(--mono); }
.muted { color: var(--muted); font-size: 12px; }
.spin { animation: spin 1s linear infinite; }
@keyframes spin { from { transform: rotate(0); } to { transform: rotate(360deg); } }
</style>
