import { computed, reactive, ref, watch } from 'vue';
import {
  backend,
  type MemoryEntry,
  type ProviderHealth,
  type SessionSummary,
  type SkillSummary,
  type SlmStatus,
} from '@/composables/useBackend';

export type AgentMode = 'slm' | 'byok';
export type ScoutModelTier = 'scout-1' | 'scout-1-lite';
export type ByokProvider = 'anthropic' | 'openai' | 'openrouter' | 'gemini' | 'custom';

export const BYOK_PRESETS: Record<
  ByokProvider,
  { label: string; shortLabel: string; defaultModel: string; placeholderKey: string; models: string[] }
> = {
  anthropic: {
    label: 'Anthropic (Claude)',
    shortLabel: 'Claude',
    defaultModel: 'claude-sonnet-4-20250514',
    placeholderKey: 'sk-ant-...',
    models: ['claude-sonnet-4-20250514', 'claude-3-7-sonnet-20250219', 'claude-3-5-haiku-20241022'],
  },
  openai: {
    label: 'OpenAI',
    shortLabel: 'OpenAI',
    defaultModel: 'gpt-4.1',
    placeholderKey: 'sk-...',
    models: ['gpt-4.1', 'gpt-4.1-mini', 'o3-mini'],
  },
  openrouter: {
    label: 'OpenRouter',
    shortLabel: 'OpenRouter',
    defaultModel: 'anthropic/claude-sonnet-4',
    placeholderKey: 'sk-or-v1-...',
    models: ['anthropic/claude-sonnet-4', 'openai/gpt-4.1', 'google/gemini-2.5-pro'],
  },
  gemini: {
    label: 'Google Gemini',
    shortLabel: 'Gemini',
    defaultModel: 'gemini-2.5-pro',
    placeholderKey: 'AIza...',
    models: ['gemini-2.5-pro', 'gemini-2.5-flash'],
  },
  custom: {
    label: 'Custom OpenAI-Compatible',
    shortLabel: 'Custom',
    defaultModel: 'custom-model',
    placeholderKey: 'Optional API key',
    models: [],
  },
};

const STORAGE_KEY = 'scout-ide:agent-cfg:v1';

interface PersistedConfig {
  mode: AgentMode;
  slmModel: ScoutModelTier;
  byokProvider: ByokProvider;
  byokModel: string;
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
    return { ...defaultPersisted, ...JSON.parse(raw) };
  } catch {
    return { ...defaultPersisted };
  }
}

export const agentConfig = reactive<PersistedConfig & { apiKey: string }>({
  ...loadConfig(),
  apiKey: '', // Strictly session memory only — never persisted to localStorage or disk!
});

watch(
  () => ({
    mode: agentConfig.mode,
    slmModel: agentConfig.slmModel,
    byokProvider: agentConfig.byokProvider,
    byokModel: agentConfig.byokModel,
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
export const sessions = ref<SessionSummary[]>([]);
export const skills = ref<SkillSummary[]>([]);
export const scoutMdText = ref<string>('');

export const activeProviderId = computed(() =>
  agentConfig.mode === 'slm' ? 'slm' : agentConfig.byokProvider
);

export const activeModelId = computed(() =>
  agentConfig.mode === 'slm' ? agentConfig.slmModel : agentConfig.byokModel
);

export const activeModelDisplayName = computed(() => {
  if (agentConfig.mode === 'slm') {
    return agentConfig.slmModel === 'scout-1-lite' ? 'Scout 1.0 Lite' : 'Scout 1.0';
  }
  const m = agentConfig.byokModel;
  return m.includes('/') ? m.split('/').pop()! : m;
});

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

export async function refreshAgentHealth() {
  const [h, s] = await Promise.all([
    backend.checkAiProviders(agentConfig.mcpUrl),
    backend.getSlmStatus(),
  ]);
  providerHealth.value = h;
  slmStatus.value = s;
}

export async function refreshMemoryAndSkills(workspaceRoot: string | null) {
  const [mems, sess, sks] = await Promise.all([
    backend.listMemories(workspaceRoot),
    backend.listEpisodicSessions(workspaceRoot),
    backend.listSkills(workspaceRoot),
  ]);
  memories.value = mems;
  sessions.value = sess;
  skills.value = sks;
  if (workspaceRoot) {
    scoutMdText.value = (await backend.readScoutMd(workspaceRoot)) ?? '';
  }
}
