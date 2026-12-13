import { localName } from '@/core/agent/modelIdentity';
import { computed, reactive, ref, watch } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  backend,
  friendlyError,
  isTauriRuntime,
  type CloudModel,
  type MemoryEntry,
  type LocalModelProgress,
  type ProviderHealth,
  type SkillSummary,
  type ModelInstallAction,
  type SlmInstallPlan,
  type SlmInstallProgress,
  type SlmStatus,
} from '@/composables/useBackend';

export type AgentMode = 'slm' | 'byok';
export type ScoutModelTier = 'scout-1' | 'scout-1-lite';
export type ByokProvider = 'anthropic' | 'openai' | 'openrouter' | 'gemini' | 'custom';

// The real model list is loaded live from the provider (see `refreshCloudModels`).
// `models` here is only the offline fallback shown before a key is added or when the
// provider can't be reached, and `defaultModel` is the suggested starting choice.
// IDs checked against each provider's own model list on 2026-12-09.
export const BYOK_PRESETS: Record<
  ByokProvider,
  { label: string; shortLabel: string; defaultModel: string; placeholderKey: string; models: string[] }
> = {
  anthropic: {
    label: 'Anthropic (Claude)',
    shortLabel: 'Claude',
    defaultModel: 'claude-opus-5-5',
    placeholderKey: 'sk-ant-...',
    models: ['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-haiku-5-5', 'claude-fable-5-2'],
  },
  openai: {
    label: 'OpenAI',
    shortLabel: 'OpenAI',
    // Scout talks to OpenAI through the Responses API, which is where its current
    // models do tool calling.
    defaultModel: 'gpt-6.2-sol',
    placeholderKey: 'sk-...',
    models: ['gpt-6.2-sol', 'gpt-6.2-astra', 'gpt-6.1-terra', 'gpt-6-luna'],
  },
  openrouter: {
    label: 'OpenRouter',
    shortLabel: 'OpenRouter',
    defaultModel: 'anthropic/claude-opus-5.5',
    placeholderKey: 'sk-or-v1-...',
    models: [
      'anthropic/claude-opus-5.5',
      'anthropic/claude-sonnet-5.5',
      'openai/gpt-6.2-sol',
      'google/gemini-4-hydrogen',
    ],
  },
  gemini: {
    label: 'Google Gemini',
    shortLabel: 'Gemini',
    defaultModel: 'gemini-4-hydrogen',
    placeholderKey: 'AIza...',
    models: ['gemini-4-hydrogen', 'gemini-4-neon', 'gemini-4-carbon', 'gemini-3.5-flash-lite'],
  },
  custom: {
    label: 'Other (OpenAI-compatible)',
    shortLabel: 'Custom',
    defaultModel: '',
    placeholderKey: 'Optional API key',
    models: [],
  },
};

/** Defaults that earlier versions saved. Nobody chose these by hand, so they move to the current default. */
const RETIRED_DEFAULTS = new Set([
  'claude-sonnet-4-20250514',
  'gpt-4.1',
  'anthropic/claude-sonnet-4',
  'gemini-2.5-pro',
  'custom-model',
]);

const STORAGE_KEY = 'scout-ide:agent-cfg:v1';

interface PersistedConfig {
  mode: AgentMode;
  slmModel: ScoutModelTier;
  byokProvider: ByokProvider;
  byokModel: string;
  /** The model last chosen for each provider, so switching back restores it. */
  byokModels: Partial<Record<ByokProvider, string>>;
  customBaseUrl: string;
  mcpUrl: string;
  executionMode: 'build' | 'plan';
  thinkingMode: 'fast' | 'deep';
  disabledSkills: string[];
}

const defaultPersisted: PersistedConfig = {
  mode: 'slm',
  slmModel: 'scout-1',
  byokProvider: 'anthropic',
  byokModel: BYOK_PRESETS.anthropic.defaultModel,
  byokModels: {},
  customBaseUrl: '',
  mcpUrl: 'http://localhost:3001/mcp',
  executionMode: 'build',
  thinkingMode: 'fast',
  disabledSkills: [],
};

function loadConfig(): PersistedConfig {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...defaultPersisted };
    const saved: unknown = JSON.parse(raw);
    if (!saved || typeof saved !== 'object' || Array.isArray(saved)) return { ...defaultPersisted };
    const cfg: PersistedConfig = { ...defaultPersisted, ...saved };
    // Whatever an earlier version or a hand edit left there: a value this version cannot use goes
    // back to its default, so the settings page always opens.
    const fallBack = <K extends keyof PersistedConfig>(key: K, usable: boolean) => {
      if (!usable) cfg[key] = defaultPersisted[key];
    };
    fallBack('mode', cfg.mode === 'slm' || cfg.mode === 'byok');
    fallBack('slmModel', cfg.slmModel === 'scout-1' || cfg.slmModel === 'scout-1-lite');
    fallBack('executionMode', cfg.executionMode === 'build' || cfg.executionMode === 'plan');
    fallBack('thinkingMode', cfg.thinkingMode === 'fast' || cfg.thinkingMode === 'deep');
    fallBack('customBaseUrl', typeof cfg.customBaseUrl === 'string');
    fallBack('mcpUrl', typeof cfg.mcpUrl === 'string');
    fallBack('disabledSkills', Array.isArray(cfg.disabledSkills) && cfg.disabledSkills.every((s) => typeof s === 'string'));
    fallBack('byokModels', Boolean(cfg.byokModels) && typeof cfg.byokModels === 'object' && !Array.isArray(cfg.byokModels));
    if (typeof cfg.byokProvider !== 'string' || !Object.hasOwn(BYOK_PRESETS, cfg.byokProvider)) {
      cfg.byokProvider = defaultPersisted.byokProvider;
      cfg.byokModel = defaultPersisted.byokModel;
    }
    if (typeof cfg.byokModel !== 'string' || RETIRED_DEFAULTS.has(cfg.byokModel)) {
      cfg.byokModel = BYOK_PRESETS[cfg.byokProvider].defaultModel;
    }
    return cfg;
  } catch {
    return { ...defaultPersisted };
  }
}

export const agentConfig = reactive<PersistedConfig & { apiKey: string }>({
  ...loadConfig(),
  // A key typed in this session. Never put in localStorage: it is saved in Windows Credential
  // Manager instead, and after a restart the backend reads it from there, so it stays out of the page.
  apiKey: '',
});

/** Providers with a saved key (Windows Credential Manager, or a DPAPI-sealed file when it is full). Only the names come back, never the keys. */
export const savedKeyProviders = ref<Set<ByokProvider>>(new Set());
/** Why the last key could not be saved, or ''. */
export const keySaveError = ref('');

async function loadSavedKeyProviders() {
  if (!isTauriRuntime()) return;
  try {
    savedKeyProviders.value = new Set((await backend.savedApiKeys()) as ByokProvider[]);
  } catch {
    // Nothing saved can be read: keys typed this session still work.
  }
}
void loadSavedKeyProviders();

let keySaveTimer: ReturnType<typeof setTimeout> | undefined;
/** The key the timer is waiting to save, with the provider it was typed for. */
let keySaveWaiting: { provider: ByokProvider; key: string } | null = null;
/** Bumped for a provider by Remove Key, so a save of its key that was already on its way cannot bring the key back. */
const keySaveGeneration: Partial<Record<ByokProvider, number>> = {};
/** Saves and removals run one after another. This is the end of that line; it never rejects. */
let keySaveInFlight: Promise<void> = Promise.resolve();
/** The key last saved for each provider, so coming back to a provider does not save the same key again. */
const lastSavedKey: Partial<Record<ByokProvider, string>> = {};

/** Send the waiting key to be saved now, behind anything already on its way. */
function saveWaitingKey() {
  clearTimeout(keySaveTimer);
  const waiting = keySaveWaiting;
  keySaveWaiting = null;
  if (!waiting) return;
  const { provider, key } = waiting;
  const generation = keySaveGeneration[provider] ?? 0;
  const removed = () => generation !== (keySaveGeneration[provider] ?? 0);
  keySaveInFlight = keySaveInFlight.then(async () => {
    // Removed while this save waited its turn or was on its way: the removal wins.
    if (removed()) return;
    try {
      await backend.saveApiKey(provider, key);
      if (removed()) return;
      lastSavedKey[provider] = key;
      savedKeyProviders.value = new Set([...savedKeyProviders.value, provider]);
      keySaveError.value = '';
    } catch (err) {
      if (removed()) return;
      // The user may have moved on to another provider: say whose key it was.
      const whose = provider === agentConfig.byokProvider ? 'the key' : `the ${BYOK_PRESETS[provider].shortLabel} key`;
      keySaveError.value = `Could not save ${whose}. ${friendlyError(err)}`;
    }
  });
}

// Save a typed key once typing stops. Provider and key are read together, so a key is only
// ever saved under the provider it was typed for.
watch(
  () => [agentConfig.byokProvider, agentConfig.apiKey.trim()] as const,
  ([provider, key], [previousProvider]) => {
    // Switching provider must not lose the key just typed for the one being left: save it now.
    if (provider !== previousProvider) saveWaitingKey();
    clearTimeout(keySaveTimer);
    keySaveWaiting = null;
    if (!key || key === lastSavedKey[provider] || !isTauriRuntime()) return;
    keySaveWaiting = { provider, key };
    keySaveTimer = setTimeout(saveWaitingKey, 800);
  }
);

/**
 * Remove a provider's saved key, and the copy typed this session. Returns false, with the
 * reason in `keySaveError`, when the saved key could not be removed.
 */
export async function forgetSavedKey(provider: ByokProvider): Promise<boolean> {
  if (keySaveWaiting?.provider === provider) {
    clearTimeout(keySaveTimer);
    keySaveWaiting = null;
  }
  keySaveGeneration[provider] = (keySaveGeneration[provider] ?? 0) + 1;
  delete lastSavedKey[provider];
  sessionKeys[provider] = '';
  if (agentConfig.byokProvider === provider) agentConfig.apiKey = '';
  // Take a place in the line: a save already sent finishes first, so the removal is the last
  // word on that key, and a key typed after this is saved after it.
  const removal = keySaveInFlight.then(() => backend.forgetApiKey(provider));
  keySaveInFlight = removal.catch(() => undefined);
  try {
    await removal;
  } catch (err) {
    // The key may still be saved: show what really is, then say why.
    await loadSavedKeyProviders();
    keySaveError.value = `Could not remove the key. ${friendlyError(err)}`;
    return false;
  }
  const next = new Set(savedKeyProviders.value);
  next.delete(provider);
  savedKeyProviders.value = next;
  keySaveError.value = '';
  return true;
}

// Each provider's key, for this session only. `agentConfig.apiKey` is always the key of
// the provider that is selected, so a key is only ever sent to the provider it belongs to.
const sessionKeys = reactive<Partial<Record<ByokProvider, string>>>({});

export function providerHasKey(id: ByokProvider): boolean {
  const key = id === agentConfig.byokProvider ? agentConfig.apiKey : sessionKeys[id];
  return Boolean(key && key.trim()) || savedKeyProviders.value.has(id);
}

/** Switch cloud provider, putting away this provider's key and model and bringing back the other's. */
export function selectByokProvider(id: ByokProvider) {
  const from = agentConfig.byokProvider;
  if (from === id) return;
  sessionKeys[from] = agentConfig.apiKey;
  agentConfig.byokModels = { ...agentConfig.byokModels, [from]: agentConfig.byokModel };
  agentConfig.byokProvider = id;
  agentConfig.apiKey = sessionKeys[id] ?? '';
  agentConfig.byokModel = agentConfig.byokModels[id] || BYOK_PRESETS[id].defaultModel;
}

watch(
  () => ({
    mode: agentConfig.mode,
    slmModel: agentConfig.slmModel,
    byokProvider: agentConfig.byokProvider,
    byokModel: agentConfig.byokModel,
    byokModels: agentConfig.byokModels,
    customBaseUrl: agentConfig.customBaseUrl,
    mcpUrl: agentConfig.mcpUrl,
    executionMode: agentConfig.executionMode,
    thinkingMode: agentConfig.thinkingMode,
    disabledSkills: agentConfig.disabledSkills,
  }),
  (val) => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(val));
    } catch {
      // ignore storage errors
    }
  },
  { deep: true }
);

export const slmStatus = ref<SlmStatus | null>(null);
export const providerHealth = ref<ProviderHealth | null>(null);
export const memories = ref<MemoryEntry[]>([]);
export const skills = ref<SkillSummary[]>([]);
export const scoutMdText = ref<string>('');

export const activeProviderId = computed(() =>
  agentConfig.mode === 'slm' ? 'slm' : agentConfig.byokProvider
);

export const activeModelId = computed(() =>
  agentConfig.mode === 'slm' ? slmStatus.value?.model_alias || agentConfig.slmModel : agentConfig.byokModel
);

/** The built-in model file AND its runtime are really on this machine (or already running). */
export const localModelInstalled = computed(() =>
  Boolean(
    slmStatus.value?.running ||
      (slmStatus.value?.model_present && slmStatus.value?.llama_server_present)
  )
);

/** Name of the local model that is actually installed (the backend detects the tier from the file). */
export const localModelName = computed(() => localName(slmStatus.value));

/** The selected cloud provider has what it needs to answer: a key typed in, a saved key, or a custom endpoint. */
export const cloudConfigured = computed(
  () =>
    agentConfig.byokModel.trim().length > 0 &&
    (agentConfig.apiKey.trim().length > 0 ||
      savedKeyProviders.value.has(agentConfig.byokProvider) ||
      (agentConfig.byokProvider === 'custom' && agentConfig.customBaseUrl.trim().length > 0))
);

/** At least one model could answer a prompt right now (after a Start click, for the local one). */
export const anyModelConfigured = computed(() => localModelInstalled.value || cloudConfigured.value);

/** The model that is currently selected is one that is actually set up. */
export const activeModelConfigured = computed(() =>
  agentConfig.mode === 'slm' ? localModelInstalled.value : cloudConfigured.value
);

export const activeModelDisplayName = computed(() => {
  if (agentConfig.mode === 'slm') {
    if (localModelInstalled.value || slmStatus.value?.custom) return localModelName.value;
    return agentConfig.slmModel === 'scout-1-lite' ? 'Scout 1.0 Lite' : 'Scout 1.0';
  }
  const m = agentConfig.byokModel.trim();
  if (!m) return 'No model chosen';
  return m.includes('/') ? m.split('/').pop()! : m;
});

// ── Live model list ─────────────────────────────────────────────────────────
// Each provider can say which models a key may use, so the list never needs
// hand-maintaining. It loads when a key (or custom endpoint) is present.

export const cloudModels = reactive<{
  /** Which provider `items` belongs to. */
  provider: ByokProvider | null;
  status: 'idle' | 'loading' | 'ready' | 'error';
  items: CloudModel[];
  error: string;
}>({ provider: null, status: 'idle', items: [], error: '' });

/** We have what the provider needs before it will list models. OpenRouter's list is public. */
export const canListCloudModels = computed(() => {
  const p = agentConfig.byokProvider;
  if (p === 'openrouter') return true;
  if (p === 'custom') return agentConfig.customBaseUrl.trim().length > 0;
  return agentConfig.apiKey.trim().length > 0 || savedKeyProviders.value.has(p);
});

let cloudModelsRequest = 0;
/** Set while the debounced reload below is waiting to fire. */
let cloudModelsTimer: ReturnType<typeof setTimeout> | undefined;

export async function refreshCloudModels() {
  const provider = agentConfig.byokProvider;
  const key = agentConfig.apiKey.trim();
  const baseUrl = provider === 'custom' ? agentConfig.customBaseUrl.trim() : '';
  const request = ++cloudModelsRequest;
  if (cloudModels.provider !== provider) cloudModels.items = [];
  cloudModels.provider = provider;
  cloudModels.error = '';
  if (!canListCloudModels.value) {
    cloudModels.status = 'idle';
    cloudModels.items = [];
    return;
  }
  cloudModels.status = 'loading';

  /**
   * The answer is only wanted if it is the newest request AND the user is still on the same
   * provider, key and endpoint. Switching provider waits 700 ms before it asks again, so
   * without the second check a slow answer for the old provider would land on the new one
   * (and could set the old provider's model on it).
   */
  const stillWanted = () => {
    if (request !== cloudModelsRequest) return false; // a newer request owns the state now
    const same =
      agentConfig.byokProvider === provider &&
      agentConfig.apiKey.trim() === key &&
      (provider !== 'custom' || agentConfig.customBaseUrl.trim() === baseUrl);
    if (!same) {
      // Nobody is waiting for this answer. If a reload is already queued, leave "loading" for
      // it to finish; otherwise go back to idle so the next look at the list asks afresh.
      cloudModels.items = [];
      if (cloudModelsTimer === undefined) cloudModels.status = 'idle';
    }
    return same;
  };

  try {
    const items = await backend.listCloudModels(provider, key || null, provider === 'custom' ? baseUrl : null);
    if (!stillWanted()) return;
    cloudModels.items = items;
    cloudModels.status = 'ready';
    // Nothing chosen yet: start on the suggested model if this key has it.
    if (!agentConfig.byokModel.trim()) {
      const suggested = items.find((m) => m.id === BYOK_PRESETS[provider].defaultModel) ?? items[0];
      if (suggested && provider !== 'custom') agentConfig.byokModel = suggested.id;
    }
  } catch (err) {
    if (!stillWanted()) return;
    cloudModels.items = [];
    cloudModels.status = 'error';
    cloudModels.error = friendlyError(err);
  }
}

/** What the model field offers: the provider's live list, or the short built-in list until that loads. */
export const cloudModelOptions = computed<CloudModel[]>(() => {
  const provider = agentConfig.byokProvider;
  if (cloudModels.provider === provider && cloudModels.items.length) return cloudModels.items;
  return BYOK_PRESETS[provider].models.map((id) => ({ id, label: id, context: null }));
});

/** The live list loaded and the chosen model is not in it (retired, mistyped, or not on this key). */
export const cloudModelMissing = computed(() => {
  const m = agentConfig.byokModel.trim();
  return (
    Boolean(m) &&
    cloudModels.status === 'ready' &&
    cloudModels.provider === agentConfig.byokProvider &&
    cloudModels.items.length > 0 &&
    !cloudModels.items.some((o) => o.id === m)
  );
});

// Reload when the provider, key or endpoint changes. Debounced so typing a key
// does not fire a request per keystroke; skipped while the built-in model is in use.
watch(
  () => [
    agentConfig.mode,
    agentConfig.byokProvider,
    agentConfig.apiKey,
    agentConfig.customBaseUrl,
    savedKeyProviders.value.has(agentConfig.byokProvider),
  ],
  () => {
    const wasQueued = cloudModelsTimer !== undefined;
    clearTimeout(cloudModelsTimer);
    cloudModelsTimer = undefined;
    if (agentConfig.mode !== 'byok') {
      // The queued reload will not happen now, so nothing may be left waiting on it.
      if (wasQueued && cloudModels.status === 'loading') cloudModels.status = 'idle';
      return;
    }
    cloudModelsTimer = setTimeout(() => {
      cloudModelsTimer = undefined;
      refreshCloudModels();
    }, 700);
  },
  { immediate: true }
);

export const enabledSkillNames = computed(() =>
  skills.value.filter((s) => !agentConfig.disabledSkills.includes(s.name)).map((s) => s.name)
);

export function toggleSkillEnabled(name: string) {
  if (agentConfig.disabledSkills.includes(name)) {
    agentConfig.disabledSkills = agentConfig.disabledSkills.filter((n) => n !== name);
  } else {
    agentConfig.disabledSkills = [...agentConfig.disabledSkills, name];
  }
}

let healthRequest = 0;
export async function refreshAgentHealth() {
  const request = ++healthRequest;
  const previous = slmStatus.value;
  await Promise.all([
    backend.checkAiProviders(agentConfig.mcpUrl).then(health => {
      if (request === healthRequest) providerHealth.value = health;
    }),
    backend.getSlmStatus().then(status => {
      if (request === healthRequest && slmStatus.value === previous) slmStatus.value = status;
    }),
  ]);
}

export const choosingLocalModel = ref(false);
export const localModelChange = ref<'starting' | 'stopping' | ''>('');
export const localModelStarting = computed(() =>
  localModelChange.value === 'starting' || Boolean(slmStatus.value?.loading)
);
export const localModelBusy = computed(() =>
  choosingLocalModel.value || Boolean(localModelChange.value) || Boolean(slmStatus.value?.loading)
);

export const localModelProgress = ref<LocalModelProgress | null>(null);
export const modelProgressLabel = computed(() => {
  const p = localModelProgress.value;
  if (!p) return '';
  if (p.total > 0 && p.done < p.total)
    return `Checking model file · ${Math.floor((100 * p.done) / p.total)}%`;
  return p.launching ? 'Waiting for the local runtime…' : 'Checking the local file…';
});

async function trackLocalOperation<T>(operation: Promise<T>): Promise<T> {
  let open = true;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const poll = async () => {
    const progress = await backend.localModelProgress().catch(() => null);
    if (!open) return;
    localModelProgress.value = progress;
    timer = setTimeout(poll, 300);
  };
  timer = setTimeout(poll, 150);
  try {
    return await operation;
  } finally {
    open = false;
    clearTimeout(timer);
    localModelProgress.value = null;
  }
}

/** A late cancel belongs only to its own operation. It cannot stop a ready model. */
export function cancelModelOperation() {
  const operation = localModelProgress.value;
  return operation ? backend.cancelLocalOperation(operation.generation) : Promise.resolve(false);
}

/** The digest belongs to the returned snapshot only. Do not cache it as
 * part of the active model status or change the current inference target. */
export async function inspectInstalledModel() {
  if (slmInstall.running || localModelBusy.value || slmStatus.value?.running || slmStatus.value?.custom)
    return null;
  choosingLocalModel.value = true;
  try {
    return await trackLocalOperation(backend.inspectInstalledModel());
  } finally {
    choosingLocalModel.value = false;
  }
}

/** Serialise model changes across Settings, the panel and auto-start. */
export async function chooseLocalModel(reset = false): Promise<boolean> {
  if (slmInstall.running || localModelBusy.value || slmStatus.value?.running) return false;
  choosingLocalModel.value = true;
  try {
    const file = reset ? null : await backend.pickLocalModel();
    if (!file && !reset) return false;
    slmStatus.value = await trackLocalOperation(backend.selectLocalModel(file));
    slmInstall.error = '';
    return true;
  } finally {
    choosingLocalModel.value = false;
  }
}

let startPromise: Promise<SlmStatus> | undefined;
export function startLocalModel(): Promise<SlmStatus> {
  if (startPromise) return startPromise;
  if (localModelBusy.value || slmInstall.running)
    return Promise.reject(new Error('Wait for the current model operation to finish.'));
  localModelChange.value = 'starting';
  startPromise = trackLocalOperation(backend.startSlm()).then(status => {
    slmStatus.value = status;
    if (!status.running) throw new Error('The local model did not start.');
    return status;
  }).catch(error => {
    void refreshAgentHealth().catch(() => {});
    throw error;
  }).finally(() => {
    startPromise = undefined;
    localModelChange.value = '';
  });
  return startPromise;
}

export async function stopLocalModel() {
  if (localModelBusy.value) return;
  localModelChange.value = 'stopping';
  try {
    slmStatus.value = await backend.stopSlm();
  } finally {
    localModelChange.value = '';
  }
}

// ── One-click install of the built-in model ─────────────────────────────────
// Lives here, not in the Settings page, so a download keeps going (and keeps
// reporting) if the user wanders off to another tab.

export const slmInstall = reactive<{
  plan: SlmInstallPlan | null;
  running: boolean;
  progress: SlmInstallProgress | null;
  error: string;
}>({ plan: null, running: false, progress: null, error: '' });

/** Ask what Install would download, so the button can show the size up front. */
export async function loadSlmInstallPlan() {
  try {
    slmInstall.plan = await backend.slmInstallPlan();
  } catch {
    slmInstall.plan = null; // offline, or not the desktop app: Install still explains itself when pressed
  }
}

/** Returns true when everything the install could fetch is now in place. */
export async function installLocalModel(action: ModelInstallAction = 'missing'): Promise<boolean> {
  const current = slmStatus.value;
  if (slmInstall.running || localModelBusy.value || current?.custom || current?.running) return false;
  if (action === 'previous' && !current?.release?.can_revert) return false;
  slmInstall.running = true;
  slmInstall.error = '';
  slmInstall.progress = null;
  let unlisten: UnlistenFn | undefined;
  let ok = false;
  try {
    if (isTauriRuntime()) {
      unlisten = await listen<SlmInstallProgress>('scout-slm-install', (ev) => {
        slmInstall.progress = ev.payload;
      });
    }
    slmStatus.value = await backend.slmInstall(action);
    ok = true;
  } catch (err) {
    const msg = friendlyError(err);
    slmInstall.error = /cancelled/i.test(msg) ? '' : msg;
  } finally {
    unlisten?.();
    slmInstall.running = false;
    slmInstall.progress = null;
  }
  await Promise.allSettled([refreshAgentHealth(), loadSlmInstallPlan()]);
  return ok;
}

export function cancelLocalModelInstall() {
  backend.slmInstallCancel().catch(() => {});
}

let memoryGeneration = 0
let memoryRoot: string | null | undefined
export async function refreshMemoryAndSkills(workspaceRoot: string | null) {
  const id = ++memoryGeneration
  if (memoryRoot !== workspaceRoot) {
    memories.value = []
    skills.value = []
    scoutMdText.value = ''
    memoryRoot = workspaceRoot
  }
  const previous = scoutMdText.value
  const [mems, sks, rules] = await Promise.all([
    backend.listMemories(workspaceRoot),
    backend.listSkills(workspaceRoot),
    workspaceRoot ? backend.readScoutMd(workspaceRoot) : Promise.resolve(''),
  ])
  if (memoryGeneration !== id) return
  memories.value = mems
  skills.value = sks
  if (scoutMdText.value === previous) {
    scoutMdText.value = rules ?? ''
  }
}
