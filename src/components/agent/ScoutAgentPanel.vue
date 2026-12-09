<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  ArrowUp,
  Settings,
  Plus,
  ChevronDown,
  ChevronRight,
  CheckCircle2,
  AlertCircle,
  Copy,
  Check,
  CornerDownLeft,
  Undo2,
  FileCode2,
  Sparkles,
  Hammer,
  Compass,
  Cpu,
  KeyRound,
  Play,
  Square,
  Minimize2,
  ShieldCheck,
  AtSign,
  X,
  MapPin,
  AlertTriangle,
  Rocket,
  Diff,
  BookOpenText,
} from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import type { SettingsSection } from '@/components/settings/SettingsTab.vue';
import { mapFeatures } from '@/components/map/mapStudioModel';
import {
  activeModelConfigured,
  activeModelDisplayName,
  activeModelId,
  activeProviderId,
  agentConfig,
  anyModelConfigured,
  slmInstall,
  BYOK_PRESETS,
  cloudConfigured,
  enabledSkillNames,
  localModelInstalled,
  localModelName,
  memories,
  refreshAgentHealth,
  refreshMemoryAndSkills,
  slmStatus,
} from '@/composables/useAgentConfig';
import { askUser } from '@/composables/useConfirm';
import {
  backend,
  friendlyError,
  isTauriRuntime,
  type AgentMessage,
  type AgentStreamEvent,
  type AgentToolTrace,
  type AttachedContext,
  type CheckpointSummary,
  type ContextBudgetInfo,
  type Diagnostic,
  type QuickFileEntry,
  type RedLookupEntry,
} from '@/composables/useBackend';

const props = defineProps<{
  workspaceRoot: string | null;
  activeFilePath: string | null;
  activeFileContent: string | null;
  selectedText: string;
  activeDiagnostics?: Diagnostic[];
  pendingPrompt?: string | null;
}>();

const emit = defineEmits<{
  (e: 'insert-code', code: string): void;
  (e: 'open-file', path: string): void;
  (e: 'inspect-checkpoint-diff', cp: CheckpointSummary): void;
  (e: 'files-edited', paths: string[], quiet?: boolean): void;
  (e: 'open-settings', section?: SettingsSection): void;
  (e: 'consume-pending'): void;
  (e: 'toast', msg: string): void;
}>();

interface ChatItem {
  id: string;
  role: 'user' | 'assistant';
  content: string;
  contextLabel?: string;
  traces?: AgentToolTrace[];
  checkpoints?: CheckpointSummary[];
  provider?: string;
  tracesExpanded?: boolean;
  wasPlanMode?: boolean;
  attachedLabels?: string[];
}

type MdBlock =
  | { type: 'code'; lang: string; code: string }
  | { type: 'heading'; text: string }
  | { type: 'list'; items: string[] }
  | { type: 'paragraph'; text: string };

const sessionId = ref<string>(`session-${Date.now()}`);
const budget = ref<ContextBudgetInfo>({
  estimated_tokens: 0,
  max_tokens: 24000,
  usage_pct: 0,
  compacted: false,
});

const promptText = ref('');
const sending = ref(false);
const stopping = ref(false);
const revertedIds = ref<Set<string>>(new Set());
const liveStatus = ref('');
const liveSteps = ref<AgentStreamEvent[]>([]);
const chat = ref<ChatItem[]>([]);
const chatScrollEl = ref<HTMLElement | null>(null);
const modelMenuOpen = ref(false);
const copiedKey = ref<string | null>(null);

// @Mention Context Picker (@file, @native, @diagnostics, @map)
const mentionMenuOpen = ref(false);
const mentionTab = ref<'file' | 'native' | 'quick'>('quick');
const mentionQuery = ref('');
const mentionFiles = ref<QuickFileEntry[]>([]);
const mentionNatives = ref<RedLookupEntry[]>([]);
const attachedItems = ref<AttachedContext[]>([]);

const filteredMentionFiles = computed(() => {
  const q = mentionQuery.value.trim().toLowerCase();
  if (!q) return mentionFiles.value.slice(0, 12);
  return mentionFiles.value
    .filter((f) => f.name.toLowerCase().includes(q) || f.rel_path.toLowerCase().includes(q))
    .slice(0, 14);
});

async function openMentionMenu(tab: 'quick' | 'file' | 'native' = 'quick') {
  mentionTab.value = tab;
  mentionMenuOpen.value = true;
  mentionQuery.value = '';
  if (tab === 'file' && props.workspaceRoot) {
    try {
      mentionFiles.value = await backend.listWorkspaceFiles(props.workspaceRoot, 800);
    } catch {
      mentionFiles.value = [];
    }
  } else if (tab === 'native') {
    await searchMentionNatives();
  }
}

let nativeSearchTimer: number | undefined;
async function searchMentionNatives() {
  try {
    mentionNatives.value = await backend.searchRedLookup(
      mentionQuery.value.trim() || 'PED',
      undefined,
      undefined,
      12
    );
  } catch {
    mentionNatives.value = [];
  }
}

watch(mentionQuery, () => {
  if (!mentionMenuOpen.value || mentionTab.value !== 'native') return;
  window.clearTimeout(nativeSearchTimer);
  nativeSearchTimer = window.setTimeout(() => searchMentionNatives(), 160);
});

function onComposerInput() {
  if (promptText.value.endsWith('@') && !mentionMenuOpen.value) {
    openMentionMenu('quick');
  }
}

function addAttachment(item: AttachedContext) {
  if (!attachedItems.value.some((a) => a.kind === item.kind && a.label === item.label)) {
    attachedItems.value.push(item);
  }
  if (promptText.value.endsWith('@')) {
    promptText.value = promptText.value.slice(0, -1);
  }
  mentionMenuOpen.value = false;
}

function removeAttachment(idx: number) {
  attachedItems.value.splice(idx, 1);
}

async function attachWorkspaceFile(f: QuickFileEntry) {
  try {
    const content = await backend.readFile(f.path);
    addAttachment({
      kind: 'file',
      label: f.rel_path || f.name,
      content: `File: ${f.path}\n\`\`\`\n${content.slice(0, 4200)}\n\`\`\``,
    });
  } catch (err) {
    emit('toast', `Could not read ${f.name}. ${friendlyError(err)}`);
  }
}

function attachNativeEntry(entry: RedLookupEntry) {
  const sig = `${entry.camel_name || entry.name} (${entry.hash_hex}) [${entry.kind}${entry.namespace ? ' · ' + entry.namespace : ''}]`;
  const details = [
    sig,
    entry.apiset ? `API Set: ${entry.apiset}` : '',
    entry.key_hint ? `Default Key: ${entry.key_hint}` : '',
    entry.params_json ? `Params: ${entry.params_json}` : '',
    entry.return_type ? `Returns: ${entry.return_type}` : '',
    entry.description ? `Docs: ${entry.description}` : '',
  ]
    .filter(Boolean)
    .join('\n');
  addAttachment({
    kind: 'native',
    label: `${entry.camel_name || entry.name} (${entry.hash_hex})`,
    content: details,
  });
}

function attachDiagnosticsContext() {
  const list = props.activeDiagnostics ?? [];
  const text =
    list.length === 0
      ? 'No problems found in the current file.'
      : list
          .map(
            (d) =>
              `Line ${d.line} [${d.code}/${d.severity}]: ${d.message}${d.suggestion ? ` (Fix: ${d.suggestion})` : ''}`
          )
          .join('\n');
  addAttachment({
    kind: 'diagnostics',
    label: `${list.length} ${list.length === 1 ? 'problem' : 'problems'}`,
    content: text,
  });
}

function attachWorldMapContext() {
  const feats = mapFeatures.value;
  const summary = feats
    .map((f) => {
      if (f.kind === 'polyzone') {
        const pts = f.points.map((p) => `vector2(${p.x.toFixed(2)}, ${p.y.toFixed(2)})`).join(', ');
        return `PolyZone "${f.name}": { ${pts} } minZ=${f.minZ} maxZ=${f.maxZ}`;
      }
      if (f.kind === 'blip') {
        return `Blip "${f.label}" (${f.sprite}): vector3(${f.x.toFixed(2)}, ${f.y.toFixed(2)}, ${f.z.toFixed(2)}) heading=${f.heading}`;
      }
      if (f.kind === 'circle') {
        return `CircleZone "${f.name}": vector3(${f.x.toFixed(2)}, ${f.y.toFixed(2)}, ${f.z.toFixed(2)}) radius=${f.radius}`;
      }
      return `BoxZone "${f.name}": vector3(${f.x.toFixed(2)}, ${f.y.toFixed(2)}, ${f.z.toFixed(2)}) ${f.length}x${f.width} heading=${f.heading}`;
    })
    .join('\n');
  addAttachment({
    kind: 'map',
    label: `${feats.length} zones and blips`,
    content: summary || 'No map features placed yet.',
  });
}

function executePlanFromReply() {
  agentConfig.executionMode = 'build';
  sendPrompt(
    'Go ahead with the plan above, one step at a time. Check every Lua file you change in the simulator, verify native hashes with RedLookup, and fix any problems you find.'
  );
}

/** What each of Scout's tools does, in words (the raw ids mean nothing to most people). */
const TOOL_LABELS: Record<string, string> = {
  read_file: 'Read a file',
  list_directory: 'Looked in a folder',
  glob_files: 'Looked for files',
  search_workspace: 'Searched your folder',
  edit_file: 'Edited a file',
  write_file: 'Wrote a file',
  lint_lua_file: 'Checked for problems',
  simulate_lua: 'Ran it in the simulator',
  trigger_hmr_reload: 'Reloaded it in game',
  spawn_subagent: 'Explored your folder',
  redlookup_search: 'Searched RedLookup',
  redlookup_verify_hash: 'Checked a hash',
  redlookup_mcp_call: 'Asked RedLookup',
  load_skill: 'Opened a skill',
  memory_save: 'Saved a note',
  memory_search: 'Looked through notes',
  memory_forget: 'Removed a note',
};
const TOOL_DOING: Record<string, string> = {
  read_file: 'Reading a file',
  list_directory: 'Looking in a folder',
  glob_files: 'Looking for files',
  search_workspace: 'Searching your folder',
  edit_file: 'Editing a file',
  write_file: 'Writing a file',
  lint_lua_file: 'Checking for problems',
  simulate_lua: 'Running it in the simulator',
  trigger_hmr_reload: 'Reloading it in game',
  spawn_subagent: 'Exploring your folder',
  redlookup_search: 'Searching RedLookup',
  redlookup_verify_hash: 'Checking a hash',
  redlookup_mcp_call: 'Asking RedLookup',
  load_skill: 'Opening a skill',
  memory_save: 'Saving a note',
  memory_search: 'Looking through notes',
  memory_forget: 'Removing a note',
};
function toolLabel(tool: string): string {
  return TOOL_LABELS[tool] ?? tool.replace(/_/g, ' ').replace(/^./, (c) => c.toUpperCase());
}
const ATTACH_KIND_LABELS: Record<string, string> = { file: 'File', native: 'RedLookup', diagnostics: 'Problems', map: 'Map' };
function attachLabel(a: { kind: string; label: string }): string {
  return `${ATTACH_KIND_LABELS[a.kind] ?? a.kind}: ${a.label}`;
}

const installProgressLine = computed(() => {
  const p = slmInstall.progress;
  if (!p) return 'Getting ready…';
  const what = p.part === 'model' ? 'the model' : 'the runtime';
  if (p.phase !== 'downloading') return `Finishing ${what}…`;
  return p.total > 0
    ? `Downloading ${what}: ${Math.min(100, Math.round((p.received / p.total) * 100))}%`
    : `Downloading ${what}…`;
});

const activeFileName = computed(() =>
  props.activeFilePath ? props.activeFilePath.split(/[\\/]/).pop() ?? null : null
);

const isReady = computed(() =>
  agentConfig.mode === 'slm' ? Boolean(slmStatus.value?.running) : cloudConfigured.value
);

/** One honest line about the model: what it is and whether it can answer right now. */
const modelStateLabel = computed(() => {
  if (!anyModelConfigured.value) return 'No model set up';
  if (!activeModelConfigured.value) return 'Choose a model';
  if (agentConfig.mode === 'slm' && !slmStatus.value?.running) return `${activeModelDisplayName.value} · not started`;
  return activeModelDisplayName.value;
});

const modelPillLabel = computed(() => {
  if (!anyModelConfigured.value) return 'Set up model';
  if (!activeModelConfigured.value) return 'Choose model';
  return activeModelDisplayName.value;
});

watch(
  () => props.workspaceRoot,
  (ws) => {
    refreshMemoryAndSkills(ws);
  }
);

watch(
  () => props.pendingPrompt,
  (val) => {
    if (val) {
      promptText.value = val;
      emit('consume-pending');
    }
  }
);

function scrollToBottom() {
  nextTick(() => {
    if (chatScrollEl.value) {
      chatScrollEl.value.scrollTop = chatScrollEl.value.scrollHeight;
    }
  });
}

function parseMarkdownBlocks(raw: string): MdBlock[] {
  const blocks: MdBlock[] = [];
  const fenceRe = /```(\w+)?\n([\s\S]*?)```/g;
  let lastIndex = 0;
  let m: RegExpExecArray | null;

  const pushText = (chunk: string) => {
    const lines = chunk.split('\n');
    let para: string[] = [];
    let listItems: string[] = [];

    const flushPara = () => {
      if (para.length) {
        blocks.push({ type: 'paragraph', text: para.join(' ').trim() });
        para = [];
      }
    };
    const flushList = () => {
      if (listItems.length) {
        blocks.push({ type: 'list', items: [...listItems] });
        listItems = [];
      }
    };

    for (const line of lines) {
      const t = line.trim();
      if (!t) {
        flushPara();
        flushList();
      } else if (/^#{1,4}\s+/.test(t)) {
        flushPara();
        flushList();
        blocks.push({ type: 'heading', text: t.replace(/^#{1,4}\s+/, '') });
      } else if (/^[-*•]\s+/.test(t) || /^\d+\.\s+/.test(t)) {
        flushPara();
        listItems.push(t.replace(/^([-*•]|\d+\.)\s+/, ''));
      } else {
        flushList();
        para.push(t);
      }
    }
    flushPara();
    flushList();
  };

  while ((m = fenceRe.exec(raw)) !== null) {
    if (m.index > lastIndex) {
      pushText(raw.slice(lastIndex, m.index));
    }
    blocks.push({
      type: 'code',
      lang: m[1] || 'lua',
      code: m[2].replace(/\n$/, ''),
    });
    lastIndex = fenceRe.lastIndex;
  }
  if (lastIndex < raw.length) {
    pushText(raw.slice(lastIndex));
  }
  return blocks;
}

function formatInlineHtml(text: string): string {
  const esc = text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
  return esc
    .replace(/`([^`]+)`/g, '<code class="inline-code">$1</code>')
    .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
}

function summarizeTraces(traces: AgentToolTrace[]): string {
  if (traces.length === 1) return traces[0].summary || toolLabel(traces[0].tool);
  const failed = traces.filter((t) => !t.ok).length;
  return `${traces.length} steps${failed ? ` · ${failed} did not work` : ''}`;
}

async function copySnippet(code: string, key: string) {
  try {
    await navigator.clipboard.writeText(code);
    copiedKey.value = key;
    window.setTimeout(() => {
      if (copiedKey.value === key) copiedKey.value = null;
    }, 1500);
  } catch {
    emit('toast', 'Could not copy that to the clipboard.');
  }
}

async function toggleLocalScout() {
  try {
    if (slmStatus.value?.running) {
      slmStatus.value = await backend.stopSlm();
      emit('toast', 'Built-in model stopped.');
    } else {
      emit('toast', 'Starting the built-in model. This can take a minute.');
      slmStatus.value = await backend.startSlm();
      emit('toast', 'Built-in model started.');
    }
  } catch (err) {
    emit('toast', `Could not ${slmStatus.value?.running ? 'stop' : 'start'} the built-in model. ${friendlyError(err)}`);
  }
}

// The picker only ever lists models that are really set up, so picking one never dead-ends in Settings.
function pickLocalModel() {
  agentConfig.mode = 'slm';
  agentConfig.slmModel = /lite/i.test(localModelName.value) ? 'scout-1-lite' : 'scout-1';
  modelMenuOpen.value = false;
}

function pickCloudModel() {
  agentConfig.mode = 'byok';
  modelMenuOpen.value = false;
}

function openModelSetup() {
  modelMenuOpen.value = false;
  emit('open-settings', 'ai');
}

async function revertCheckpoint(cp: CheckpointSummary) {
  try {
    const restoredPath = await backend.revertCheckpoint(cp.id);
    revertedIds.value = new Set([...revertedIds.value, cp.id]);
    emit('files-edited', [restoredPath], true);
    emit('toast', `Put ${restoredPath.split(/[\\/]/).pop()} back the way it was.`);
  } catch (err) {
    emit('toast', `Could not undo this edit. ${friendlyError(err)}`);
  }
}

async function compactNow() {
  if (chat.value.length < 2 || sending.value) return;
  const session = sessionId.value;
  const history: AgentMessage[] = chat.value.map((c) => ({ role: c.role, content: c.content }));
  try {
    const res = await backend.compactAgentHistory(history, activeProviderId.value, true);
    if (session !== sessionId.value || sending.value) return;
    budget.value = res.budget;
    chat.value = res.history.map((m, idx) => ({
      id: `cmp-${Date.now()}-${idx}`,
      role: m.role === 'assistant' ? 'assistant' : 'user',
      content: m.content,
    }));
    emit('toast', 'Chat summarized.');
  } catch (err) {
    emit('toast', `Could not summarize this chat. ${friendlyError(err)}`);
  }
}

/** Ask Scout to stop. The run ends at its next safe point and reports what it had done. */
async function stopRun() {
  if (!sending.value || stopping.value) return;
  stopping.value = true;
  liveStatus.value = 'Stopping…';
  try {
    await backend.stopScoutAgent();
  } catch {
    // Nothing to stop, or the run is already ending on its own.
  }
}

async function startNewSession() {
  if (chat.value.length || sending.value) {
    const answer = await askUser({
      title: 'Start a new chat?',
      message: sending.value
        ? 'Scout will stop what it is doing and this chat will be cleared. Files it has already changed stay changed.'
        : 'This chat will be cleared. Files Scout changed stay changed.',
      buttons: [
        { id: 'cancel', label: 'Cancel' },
        { id: 'new', label: 'New Chat', kind: 'primary' },
      ],
    });
    if (answer !== 'new') return;
  }
  if (sending.value) void stopRun();
  chat.value = [];
  liveSteps.value = [];
  sessionId.value = `session-${Date.now()}`;
  budget.value = { estimated_tokens: 0, max_tokens: budget.value.max_tokens, usage_pct: 0, compacted: false };
}

async function sendPrompt(overrideText?: string) {
  const text = (overrideText ?? promptText.value).trim();
  if (!text || sending.value) return;
  if (!activeModelConfigured.value) {
    emit('toast', anyModelConfigured.value ? 'Choose a model first, from the menu under the message box.' : 'Set up a model first, then Scout can answer.');
    if (overrideText) promptText.value = text;
    return;
  }
  promptText.value = '';
  modelMenuOpen.value = false;
  const session = sessionId.value;

  const ctxTag = props.selectedText
    ? `${activeFileName.value || 'selection'} · ${props.selectedText.split('\n').length} lines`
    : activeFileName.value || undefined;

  const sentAttachments = [...attachedItems.value];
  attachedItems.value = [];
  const sentMode = agentConfig.executionMode;

  chat.value.push({
    id: `u-${Date.now()}`,
    role: 'user',
    content: text,
    contextLabel: ctxTag,
    attachedLabels: sentAttachments.map(attachLabel),
  });
  scrollToBottom();

  sending.value = true;
  stopping.value = false;
  liveStatus.value = 'Thinking…';
  liveSteps.value = [];

  const history: AgentMessage[] = chat.value.slice(0, -1).map((c) => ({
    role: c.role,
    content: c.content,
  }));

  try {
    // The built-in model starts itself the first time it is needed.
    if (agentConfig.mode === 'slm' && isTauriRuntime() && !slmStatus.value?.running) {
      liveStatus.value = 'Starting the built-in model. This can take a minute…';
      try {
        slmStatus.value = await backend.startSlm();
      } catch (err) {
        throw new Error(`Could not start the built-in model. ${friendlyError(err)}`);
      }
      if (!stopping.value) liveStatus.value = 'Thinking…';
    }
    if (stopping.value || session !== sessionId.value) {
      if (session === sessionId.value) {
        chat.value.push({ id: `a-${Date.now()}`, role: 'assistant', content: 'Stopped.' });
      }
      return;
    }
    const res = await backend.runScoutAgent({
      provider: activeProviderId.value,
      base_url:
        agentConfig.mode === 'slm'
          ? 'http://127.0.0.1:47322/v1'
          : agentConfig.byokProvider === 'custom'
            ? agentConfig.customBaseUrl || null
            : null,
      model: activeModelId.value,
      api_key: agentConfig.mode === 'byok' ? agentConfig.apiKey || null : null,
      workspace_root: props.workspaceRoot,
      active_file_path: props.activeFilePath,
      active_file_content: props.activeFileContent,
      selected_text: props.selectedText || null,
      redlookup_mcp_url: agentConfig.mcpUrl || null,
      session_id: sessionId.value,
      execution_mode: sentMode,
      thinking_mode: agentConfig.thinkingMode,
      enabled_skills: enabledSkillNames.value,
      attached_context: sentAttachments.length ? sentAttachments : null,
      history,
      prompt: text,
    });

    // Files changed on disk whatever happened to the chat in the meantime.
    if (res.edited_files.length > 0) {
      emit('files-edited', res.edited_files);
    }
    refreshMemoryAndSkills(props.workspaceRoot);
    // "New chat" was pressed while Scout worked: this answer belongs to a chat that is gone.
    if (session !== sessionId.value) return;
    budget.value = res.budget;
    chat.value.push({
      id: `a-${Date.now()}`,
      role: 'assistant',
      content: res.reply,
      traces: res.traces,
      checkpoints: res.checkpoints,
      provider: res.provider_used,
      tracesExpanded: false,
      wasPlanMode: sentMode === 'plan' && !stopping.value,
    });
    scrollToBottom();
  } catch (err) {
    if (session !== sessionId.value) return;
    chat.value.push({
      id: `e-${Date.now()}`,
      role: 'assistant',
      content: `**Scout could not answer.**\n\n${friendlyError(err)}\n\nYou can start the built-in model or add an API key in Settings, under Models.`,
    });
    scrollToBottom();
  } finally {
    sending.value = false;
    stopping.value = false;
    liveStatus.value = '';
  }
}

let unlistenStream: UnlistenFn | null = null;
function handleOutsideClick() {
  if (modelMenuOpen.value) modelMenuOpen.value = false;
  if (mentionMenuOpen.value) mentionMenuOpen.value = false;
}
/** Escape closes an open menu first; with none open, it stops Scout. */
function onPanelEscape(e: KeyboardEvent) {
  if (modelMenuOpen.value || mentionMenuOpen.value) {
    modelMenuOpen.value = false;
    mentionMenuOpen.value = false;
    e.stopPropagation();
  } else if (sending.value) {
    void stopRun();
  }
}

onMounted(async () => {
  window.addEventListener('click', handleOutsideClick);
  // Listen before anything slow, so the first progress lines of a run are never missed.
  if (isTauriRuntime()) {
    try {
      unlistenStream = await listen<AgentStreamEvent>('scout-agent-event', (ev) => {
        if (!sending.value || stopping.value) return;
        const p = ev.payload;
        liveStatus.value = p.kind === 'tool_start' && p.tool ? `${TOOL_DOING[p.tool] ?? toolLabel(p.tool)}…` : p.message;
        if (p.kind === 'tool_done' || p.kind === 'verify' || p.kind === 'checkpoint' || p.kind === 'compacted') {
          liveSteps.value = [...liveSteps.value.slice(-10), p];
          scrollToBottom();
        }
      });
    } catch {
      // Without live progress the answer still arrives when Scout finishes.
    }
  }
  try {
    await Promise.all([refreshAgentHealth(), refreshMemoryAndSkills(props.workspaceRoot)]);
  } catch {
    // The setup card explains what is missing.
  }
});

onBeforeUnmount(() => {
  window.removeEventListener('click', handleOutsideClick);
  unlistenStream?.();
  if (sending.value) void backend.stopScoutAgent().catch(() => {});
});
</script>

<template>
  <div class="agent-shell" @keydown.escape="onPanelEscape">
    <!-- Minimal Modern Single-Row Header (Cursor / Claude Code / Zed style) -->
    <header class="agent-header">
      <div class="header-left">
        <span
          class="status-dot"
          :class="{ ready: isReady }"
          role="img"
          :aria-label="isReady ? 'Ready to answer' : 'Not ready yet'"
          :title="isReady ? 'Ready to answer' : 'Not ready yet'"
        ></span>
        <span class="header-title">{{ modelStateLabel }}</span>
      </div>
      <div class="header-actions">
        <button
          v-if="chat.length >= 2"
          class="hdr-btn"
          :disabled="sending"
          :title="`Summarize This Chat to Free Up Room (${budget.usage_pct}% full)`"
          aria-label="Summarize this chat to free up room"
          @click="compactNow"
        >
          <Minimize2 :size="13" />
        </button>
        <button class="hdr-btn" title="New Chat" aria-label="New chat" @click="startNewSession">
          <Plus :size="14" />
        </button>
        <button
          class="hdr-btn"
          title="Scout Settings"
          aria-label="Scout settings"
          @click="emit('open-settings', 'ai')"
        >
          <Settings :size="13" />
        </button>
      </div>
    </header>

    <!-- Clean Breathable Message Thread -->
    <div ref="chatScrollEl" class="thread">
      <!-- Empty Welcome State -->
      <div v-if="chat.length === 0" class="empty-state">
        <Scout :size="44" :mood="sending ? 'fetching' : 'idle'" />
        <h3 class="empty-title">What are we building, partner?</h3>
        <p v-if="activeModelConfigured" class="empty-sub">
          <strong>{{ activeModelDisplayName }}</strong> · {{ enabledSkillNames.length }} {{ enabledSkillNames.length === 1 ? 'skill' : 'skills' }} · {{ memories.length }} {{ memories.length === 1 ? 'note' : 'notes' }}
        </p>
        <div v-else class="setup-card">
          <KeyRound :size="15" class="setup-ico" />
          <div class="setup-text">
            <template v-if="slmInstall.running">
              <strong>Installing the built-in model…</strong>
              <span>{{ installProgressLine }}</span>
            </template>
            <template v-else>
              <strong>{{ anyModelConfigured ? 'Pick a model to start' : 'Scout needs a model first' }}</strong>
              <span>{{ anyModelConfigured ? 'Use the model menu below the message box.' : 'Install the built-in Scout model or add your own API key.' }}</span>
            </template>
          </div>
          <button v-if="slmInstall.running" class="setup-btn" @click="openModelSetup">View</button>
          <button v-else-if="!anyModelConfigured" class="setup-btn" @click="openModelSetup">Set Up</button>
        </div>

        <div class="starter-list">
          <button
            class="starter-card"
            :disabled="!activeModelConfigured || !activeFilePath"
            :title="!activeFilePath ? 'Open a file first' : undefined"
            @click="sendPrompt('Check this file for bugs, slow loops, wrong native hashes and anything that is not cleaned up when the resource stops.')"
          >
            <ShieldCheck :size="14" class="starter-icon" />
            <div>
              <strong>Check This File</strong>
              <span>{{ activeFilePath ? 'Find bugs, slow loops and missing cleanup' : 'Open a file to use this' }}</span>
            </div>
          </button>
          <button
            class="starter-card"
            :disabled="!activeModelConfigured"
            @click="sendPrompt('Add a hold prompt using bcc-utils, clean it up when the resource stops, and test it in the simulator.')"
          >
            <Sparkles :size="14" class="starter-icon" />
            <div>
              <strong>Add a Hold Prompt</strong>
              <span>Scout writes it and tests it in the simulator</span>
            </div>
          </button>
          <button
            class="starter-card"
            :disabled="!activeModelConfigured || !workspaceRoot"
            :title="!workspaceRoot ? 'Open a folder first' : undefined"
            @click="sendPrompt('Look through the resources in my folder and save notes about the frameworks and conventions they use. Do not change any files.')"
          >
            <Compass :size="14" class="starter-icon" />
            <div>
              <strong>Learn My Server</strong>
              <span>{{ workspaceRoot ? 'Scout reads your resources and saves notes about them' : 'Open a folder to use this' }}</span>
            </div>
          </button>
        </div>

        <div class="empty-links">
          <button @click="emit('open-settings', 'memory')">Notes</button>
          <span>·</span>
          <button @click="emit('open-settings', 'skills')">Skills ({{ enabledSkillNames.length }})</button>
          <span>·</span>
          <button @click="emit('open-settings', 'ai')">Models</button>
        </div>
      </div>

      <!-- Conversation Turns -->
      <template v-for="item in chat" :key="item.id">
        <!-- User Bubble -->
        <div v-if="item.role === 'user'" class="turn-user">
          <div v-if="item.contextLabel || item.attachedLabels?.length" class="turn-ctx-row">
            <div v-if="item.contextLabel" class="turn-ctx">
              <FileCode2 :size="11" />
              <span>{{ item.contextLabel }}</span>
            </div>
            <span v-for="(al, ai) in item.attachedLabels" :key="ai" class="turn-ctx-tag">{{ al }}</span>
          </div>
          <div class="turn-user-text">{{ item.content }}</div>
        </div>

        <!-- Assistant Turn -->
        <div v-else class="turn-assistant">
          <!-- Collapsible Tool-Call Activity Bar (Claude Code / Cursor style) -->
          <div v-if="item.traces?.length" class="tool-accordion">
            <button class="tool-summary" :aria-expanded="Boolean(item.tracesExpanded)" @click="item.tracesExpanded = !item.tracesExpanded">
              <ChevronDown v-if="item.tracesExpanded" :size="13" />
              <ChevronRight v-else :size="13" />
              <AlertCircle v-if="item.traces.some((t) => !t.ok)" :size="12" class="err" />
              <CheckCircle2 v-else :size="12" class="ok" />
              <span>{{ summarizeTraces(item.traces) }}</span>
            </button>
            <div v-if="item.tracesExpanded" class="tool-timeline">
              <div v-for="(tr, ti) in item.traces" :key="ti" class="tl-step">
                <CheckCircle2 v-if="tr.ok" :size="11" class="ok" />
                <AlertCircle v-else :size="11" class="err" />
                <span class="tl-name">{{ toolLabel(tr.tool) }}</span>
                <span class="tl-msg">{{ tr.summary }}</span>
              </div>
            </div>
          </div>

          <!-- Rendered Markdown Blocks -->
          <div class="md-body">
            <template v-for="(blk, bi) in parseMarkdownBlocks(item.content)" :key="bi">
              <h4 v-if="blk.type === 'heading'" class="md-h">{{ blk.text }}</h4>
              <p v-else-if="blk.type === 'paragraph'" class="md-p" v-html="formatInlineHtml(blk.text)"></p>
              <ul v-else-if="blk.type === 'list'" class="md-ul">
                <li v-for="(li, lidx) in blk.items" :key="lidx" v-html="formatInlineHtml(li)"></li>
              </ul>
              <div v-else-if="blk.type === 'code'" class="code-card">
                <div class="code-head">
                  <span class="code-lang">{{ blk.lang }}</span>
                  <div class="code-actions">
                    <button @click="copySnippet(blk.code, `${item.id}-${bi}`)">
                      <Check v-if="copiedKey === `${item.id}-${bi}`" :size="11" />
                      <Copy v-else :size="11" />
                      {{ copiedKey === `${item.id}-${bi}` ? 'Copied' : 'Copy' }}
                    </button>
                    <button class="accent-btn" @click="emit('insert-code', blk.code)">
                      <CornerDownLeft :size="11" /> Insert
                    </button>
                  </div>
                </div>
                <pre class="code-pre"><code>{{ blk.code }}</code></pre>
              </div>
            </template>
          </div>

          <!-- Inline Checkpoint File Cards (1-Click Open / Revert) -->
          <div v-if="item.checkpoints?.length" class="edit-cards">
            <div v-for="cp in item.checkpoints" :key="cp.id" class="edit-card">
              <FileCode2 :size="12" class="ok" />
              <button class="edit-name" @click="emit('open-file', cp.path)">
                {{ cp.path.split(/[\\/]/).pop() }}
              </button>
              <span class="edit-tag">{{ revertedIds.has(cp.id) ? 'Undone' : 'Edited' }}</span>
              <button
                class="diff-cp-btn"
                title="See what Scout changed in this file"
                @click="emit('inspect-checkpoint-diff', cp)"
              >
                <Diff :size="11" /> See Changes
              </button>
              <button
                v-if="!revertedIds.has(cp.id)"
                class="revert-btn"
                title="Put this file back the way it was before this edit"
                @click="revertCheckpoint(cp)"
              >
                <Undo2 :size="11" /> Undo
              </button>
            </div>
          </div>

          <!-- 1-Click Execute Plan CTA when reply came from Plan mode -->
          <div v-if="item.wasPlanMode && !sending" class="plan-exec-bar">
            <button class="plan-exec-btn" @click="executePlanFromReply">
              <Rocket :size="12" /> Do This Plan
            </button>
          </div>
        </div>
      </template>

      <!-- Live Streaming Activity Card -->
      <div v-if="sending" class="live-card" role="status" aria-live="polite">
        <div class="live-top">
          <Scout :size="20" mood="fetching" />
          <span class="live-label">{{ liveStatus || 'Scout is working…' }}</span>
          <button class="live-stop" :disabled="stopping" @click="stopRun">
            <Square :size="9" /> {{ stopping ? 'Stopping…' : 'Stop' }}
          </button>
        </div>
        <div v-if="liveSteps.length" class="tool-timeline">
          <div v-for="(ev, idx) in liveSteps" :key="idx" class="tl-step">
            <CheckCircle2 v-if="ev.ok !== false" :size="11" class="ok" />
            <AlertCircle v-else :size="11" class="err" />
            <span v-if="ev.tool" class="tl-name">{{ toolLabel(ev.tool) }}</span>
            <span class="tl-msg">{{ ev.message }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- Modern Elevated Pill Composer (Cursor / Claude Code / Codex style) -->
    <div class="composer-wrap">
      <div class="composer-card">
        <!-- Context Chips + Removable @Mention Attachments -->
        <div v-if="activeFileName || selectedText || attachedItems.length" class="ctx-chips">
          <span v-if="activeFileName" class="ctx-chip">
            <FileCode2 :size="11" /> {{ activeFileName }}
          </span>
          <span v-if="selectedText" class="ctx-chip accent">
            {{ selectedText.split('\n').length }} lines selected
          </span>
          <span v-for="(att, idx) in attachedItems" :key="`${att.kind}-${att.label}`" class="ctx-chip mention">
            <span>{{ attachLabel(att) }}</span>
            <button class="chip-x" title="Remove" :aria-label="`Remove ${att.label}`" @click.stop="removeAttachment(idx)">
              <X :size="10" />
            </button>
          </span>
        </div>

        <!-- Floating @Mention Context Popover -->
        <div v-if="mentionMenuOpen" class="mention-popover" role="dialog" aria-label="Attach to your message" @click.stop>
          <div class="mention-tabs">
            <button :class="{ active: mentionTab === 'quick' }" :aria-pressed="mentionTab === 'quick'" @click="openMentionMenu('quick')">All</button>
            <button :class="{ active: mentionTab === 'file' }" :aria-pressed="mentionTab === 'file'" @click="openMentionMenu('file')">Files</button>
            <button :class="{ active: mentionTab === 'native' }" :aria-pressed="mentionTab === 'native'" @click="openMentionMenu('native')">RedLookup</button>
            <button class="mention-x" aria-label="Close" @click="mentionMenuOpen = false"><X :size="12" /></button>
          </div>

          <div v-if="mentionTab === 'quick'" class="mention-list">
            <button class="mention-row" @click="openMentionMenu('file')">
              <FileCode2 :size="13" />
              <div><strong>A File</strong><span>Any file in your folder</span></div>
            </button>
            <button class="mention-row" @click="openMentionMenu('native')">
              <BookOpenText :size="13" />
              <div><strong>From RedLookup</strong><span>A native, ped, object or control with its hash</span></div>
            </button>
            <button class="mention-row" @click="attachDiagnosticsContext">
              <AlertTriangle :size="13" />
              <div><strong>This File's Problems</strong><span>{{ activeDiagnostics?.length ?? 0 }} found in the open file</span></div>
            </button>
            <button class="mention-row" @click="attachWorldMapContext">
              <MapPin :size="13" />
              <div><strong>Zones and Blips</strong><span>{{ mapFeatures.length }} placed on the map</span></div>
            </button>
          </div>

          <template v-else-if="mentionTab === 'file'">
            <input
              v-model="mentionQuery"
              type="text"
              class="mention-search"
              placeholder="Type a file name…"
              aria-label="Find a file to attach"
            />
            <div class="mention-list">
              <div v-if="!workspaceRoot" class="mention-empty">Open a folder first.</div>
              <div v-else-if="!filteredMentionFiles.length" class="mention-empty">No files match.</div>
              <button
                v-for="f in filteredMentionFiles"
                :key="f.path"
                class="mention-row"
                @click="attachWorkspaceFile(f)"
              >
                <FileCode2 :size="12" />
                <div><strong>{{ f.name }}</strong><span>{{ f.rel_path }}</span></div>
              </button>
            </div>
          </template>

          <template v-else>
            <input
              v-model="mentionQuery"
              type="text"
              class="mention-search"
              placeholder="Search natives, peds, objects, controls…"
              aria-label="Search RedLookup"
            />
            <div class="mention-list">
              <div v-if="!mentionNatives.length" class="mention-empty">
                {{ mentionQuery.trim() ? 'Nothing matches.' : 'Type to search.' }}
              </div>
              <button
                v-for="n in mentionNatives"
                :key="n.id"
                class="mention-row"
                @click="attachNativeEntry(n)"
              >
                <BookOpenText :size="12" />
                <div>
                  <strong>{{ n.camel_name || n.name }}</strong>
                  <span>{{ n.hash_hex }} · {{ n.kind }}{{ n.namespace ? ' · ' + n.namespace : '' }}</span>
                </div>
              </button>
            </div>
          </template>
        </div>

        <textarea
          v-model="promptText"
          rows="2"
          class="composer-input"
          aria-label="Message to Scout"
          :placeholder="
            agentConfig.executionMode === 'plan'
              ? 'Ask Scout for a plan. Type @ to attach a file or native.'
              : 'Ask Scout to write, change or fix something. Type @ to attach a file or native.'
          "
          @input="onComposerInput"
          @keydown.enter.exact.prevent="sendPrompt()"
        ></textarea>

        <!-- Integrated Bottom Control Bar Inside Composer -->
        <div class="composer-bar">
          <div class="bar-left">
            <!-- @ Context Mention Button -->
            <button
              class="pill-ctl"
              title="Attach a file, a native, this file's problems or your map zones"
              :aria-expanded="mentionMenuOpen"
              @click.stop="mentionMenuOpen ? (mentionMenuOpen = false) : openMentionMenu('quick')"
            >
              <AtSign :size="11" />
              <span>Attach</span>
            </button>

            <!-- Build / Plan Single Toggle Pill -->
            <button
              class="pill-ctl"
              :class="{ plan: agentConfig.executionMode === 'plan' }"
              title="Build: Scout edits your files. Plan: Scout only suggests."
              :aria-label="agentConfig.executionMode === 'build' ? 'Build mode: Scout edits your files. Switch to Plan.' : 'Plan mode: Scout only suggests. Switch to Build.'"
              @click="agentConfig.executionMode = agentConfig.executionMode === 'build' ? 'plan' : 'build'"
            >
              <Hammer v-if="agentConfig.executionMode === 'build'" :size="11" />
              <Compass v-else :size="11" />
              <span>{{ agentConfig.executionMode === 'build' ? 'Build' : 'Plan' }}</span>
            </button>

            <!-- Unified Model Picker Popover Trigger -->
            <div class="picker-anchor" @click.stop>
              <button
                class="pill-ctl model-ctl"
                :class="{ attention: !activeModelConfigured }"
                :title="activeModelConfigured ? 'Change Model' : 'No model is set up yet'"
                :aria-expanded="modelMenuOpen"
                @click="modelMenuOpen = !modelMenuOpen"
              >
                <Cpu v-if="agentConfig.mode === 'slm'" :size="11" />
                <KeyRound v-else :size="11" />
                <span class="model-label">{{ modelPillLabel }}</span>
                <ChevronDown :size="11" />
              </button>

              <!-- Model picker: lists ONLY models that are actually set up on this machine / in this session -->
              <div v-if="modelMenuOpen" class="model-popover" role="dialog" aria-label="Choose a model">
                <template v-if="anyModelConfigured">
                  <div class="pop-sec">Ready to use</div>
                  <div v-if="localModelInstalled" class="pop-row-split">
                    <button
                      class="pop-item"
                      :class="{ active: agentConfig.mode === 'slm' }"
                      @click="pickLocalModel"
                    >
                      <Cpu :size="13" class="pop-ico" />
                      <div class="pop-text">
                        <strong>{{ localModelName }}</strong>
                        <span>{{ slmStatus?.running ? 'Running on this PC' : 'On this PC · starts when you send a message' }}</span>
                      </div>
                      <Check v-if="agentConfig.mode === 'slm'" :size="13" class="pop-check" />
                    </button>
                    <button class="pop-run-btn" @click="toggleLocalScout">
                      <Square v-if="slmStatus?.running" :size="10" />
                      <Play v-else :size="10" />
                      {{ slmStatus?.running ? 'Stop' : 'Start' }}
                    </button>
                  </div>
                  <button
                    v-if="cloudConfigured"
                    class="pop-item"
                    :class="{ active: agentConfig.mode === 'byok' }"
                    @click="pickCloudModel"
                  >
                    <KeyRound :size="13" class="pop-ico" />
                    <div class="pop-text">
                      <strong>{{ BYOK_PRESETS[agentConfig.byokProvider].label }}</strong>
                      <span>{{ agentConfig.byokModel }}</span>
                    </div>
                    <Check v-if="agentConfig.mode === 'byok'" :size="13" class="pop-check" />
                  </button>

                  <div class="pop-divider"></div>
                  <div class="pop-think-row">
                    <span>Thinking</span>
                    <div class="pop-seg" role="group" aria-label="Thinking">
                      <button
                        :class="{ active: agentConfig.thinkingMode === 'fast' }"
                        :aria-pressed="agentConfig.thinkingMode === 'fast'"
                        @click="agentConfig.thinkingMode = 'fast'"
                      >
                        Quick
                      </button>
                      <button
                        :class="{ active: agentConfig.thinkingMode === 'deep' }"
                        :aria-pressed="agentConfig.thinkingMode === 'deep'"
                        @click="agentConfig.thinkingMode = 'deep'"
                      >
                        Thorough
                      </button>
                    </div>
                  </div>
                </template>

                <div v-else class="pop-empty">
                  <strong>No model set up yet</strong>
                  <span>Install the built-in Scout model, or add an API key for Claude, OpenAI, Gemini or OpenRouter.</span>
                </div>

                <button
                  class="pop-footer-btn"
                  :class="{ primary: !anyModelConfigured }"
                  @click="openModelSetup"
                >
                  <span>{{ anyModelConfigured ? 'Add or Manage Models' : 'Set Up a Model' }}</span>
                  <ChevronRight :size="12" />
                </button>
              </div>
            </div>
          </div>

          <div class="bar-right">
            <span
              v-if="budget.usage_pct > 0"
              class="ctx-pct"
              :title="`Chat memory: ${budget.usage_pct}% full`"
              :aria-label="`Chat memory: ${budget.usage_pct}% full`"
            >
              {{ budget.usage_pct }}%
            </span>
            <button
              v-if="sending"
              class="send-circle stop"
              :disabled="stopping"
              :title="stopping ? 'Stopping…' : 'Stop (Esc)'"
              aria-label="Stop Scout"
              @click="stopRun"
            >
              <Square :size="11" />
            </button>
            <button
              v-else
              class="send-circle"
              :disabled="!promptText.trim() || !activeModelConfigured"
              :title="activeModelConfigured ? 'Send (Enter)' : 'Set up a model first'"
              aria-label="Send"
              @click="sendPrompt()"
            >
              <ArrowUp :size="15" />
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.agent-shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  background: var(--bar);
}

/* Minimal 36px Header */
.agent-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 36px;
  padding: 0 10px 0 12px;
  border-bottom: 1px solid var(--line);
  flex-shrink: 0;
}
.header-left {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
}
.status-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--faint);
  flex-shrink: 0;
}
.status-dot.ready {
  background: var(--ok);
  box-shadow: 0 0 6px var(--ok);
}
.header-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text);
}
.header-sub {
  font-family: var(--mono);
  font-size: 10.5px;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.header-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}
.hdr-btn {
  width: 26px;
  height: 26px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
}
.hdr-btn:hover {
  background: var(--subtle);
  color: var(--text);
}

/* Breathable Thread */
.thread {
  flex: 1;
  overflow-y: auto;
  padding: 14px 12px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.empty-state {
  margin: auto 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  gap: 10px;
  padding: 8px 4px;
}
.empty-title {
  margin: 2px 0 0;
  font-family: var(--fell);
  font-style: italic;
  font-weight: 400;
  font-size: 17px;
  color: var(--text);
}
.empty-sub {
  margin: 0;
  font-size: 11.5px;
  color: var(--muted);
}
.starter-list {
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 6px;
}
.starter-card {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  padding: 9px 11px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--line);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 140ms, background 140ms;
}
.starter-card:hover {
  border-color: var(--acc-border);
  background: var(--subtle);
}
.starter-icon {
  color: var(--acc);
  margin-top: 2px;
  flex-shrink: 0;
}
.starter-card strong {
  display: block;
  font-size: 12px;
  font-weight: 600;
}
.starter-card span {
  display: block;
  font-size: 11px;
  color: var(--muted);
  margin-top: 1px;
}
.empty-links {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 6px;
  font-size: 11px;
  color: var(--faint);
}
.empty-links button {
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  cursor: pointer;
  padding: 2px 4px;
}
.empty-links button:hover {
  color: var(--acc);
}

/* User Message */
.turn-user {
  align-self: flex-end;
  max-width: 92%;
  padding: 9px 12px;
  border-radius: 12px 12px 4px 12px;
  background: var(--surface);
  border: 1px solid var(--line2);
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.turn-ctx {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-family: var(--mono);
  font-size: 10px;
  color: var(--acc);
}
.turn-user-text {
  font-size: 12.5px;
  line-height: 1.45;
  color: var(--text);
  white-space: pre-wrap;
}

/* Assistant Message */
.turn-assistant {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

/* Collapsible Tool Accordion */
.tool-accordion {
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line);
  overflow: hidden;
}
.tool-summary {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 9px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  cursor: pointer;
  text-align: left;
}
.tool-summary:hover {
  color: var(--text);
}
.tool-timeline {
  padding: 6px 10px 8px;
  border-top: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.tl-step {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11px;
}
.tl-name {
  font-family: var(--mono);
  color: var(--text);
  flex-shrink: 0;
}
.tl-msg {
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* Clean Markdown Typography */
.md-body {
  display: flex;
  flex-direction: column;
  gap: 8px;
  font-size: 12.5px;
  line-height: 1.55;
  color: var(--text2);
}
.md-h {
  margin: 4px 0 0;
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}
.md-p {
  margin: 0;
}
.md-ul {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.md-body :deep(.inline-code) {
  font-family: var(--mono);
  font-size: 11px;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--code);
  border: 1px solid var(--line);
  color: var(--text);
}

/* Styled Code Card */
.code-card {
  border-radius: 9px;
  background: var(--code);
  border: 1px solid var(--line2);
  overflow: hidden;
}
.code-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 5px 9px;
  background: var(--surface);
  border-bottom: 1px solid var(--line);
}
.code-lang {
  font-family: var(--mono);
  font-size: 10.5px;
  text-transform: uppercase;
  color: var(--faint);
}
.code-actions {
  display: flex;
  gap: 5px;
}
.code-actions button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: transparent;
  color: var(--muted);
  font-size: 10.5px;
  cursor: pointer;
}
.code-actions button:hover {
  color: var(--text);
  border-color: var(--acc-border);
}
.code-actions button.accent-btn {
  background: var(--acc-soft);
  border-color: var(--acc-border);
  color: var(--acc);
  font-weight: 600;
}
.code-pre {
  margin: 0;
  padding: 9px 10px;
  overflow-x: auto;
  font-family: var(--mono);
  font-size: 11px;
  line-height: 1.48;
  color: var(--text);
  white-space: pre-wrap;
  word-break: break-word;
}

/* Checkpoint File Edit Cards */
.edit-cards {
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.edit-card {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 9px;
  border-radius: 8px;
  background: var(--surface);
  border: 1px solid var(--line2);
  font-size: 11.5px;
}
.edit-name {
  border: none;
  background: transparent;
  color: var(--text);
  font-family: var(--mono);
  font-size: 11.5px;
  cursor: pointer;
  padding: 0;
}
.edit-name:hover { color: var(--acc); text-decoration: underline; }
.edit-tag {
  font-family: var(--mono);
  font-size: 10px;
  color: var(--ok);
  margin-left: auto;
}
.diff-cp-btn,
.revert-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--muted);
  font-size: 10.5px;
  cursor: pointer;
}
.diff-cp-btn:hover {
  border-color: var(--acc-border);
  color: var(--acc);
}
.revert-btn:hover {
  border-color: var(--warn-line);
  color: var(--warn);
}

/* Live Working Card */
.live-card {
  padding: 9px 11px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--acc-border);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.live-top {
  display: flex;
  align-items: center;
  gap: 8px;
}
.live-label {
  font-size: 12px;
  color: var(--acc);
}

/* Floating Modern Pill Composer */
.composer-wrap {
  padding: 8px 10px 10px;
  flex-shrink: 0;
}
.composer-card {
  position: relative;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--line2);
  padding: 8px 9px 7px;
  display: flex;
  flex-direction: column;
  gap: 6px;
  transition: border-color 140ms;
}
.composer-card:focus-within {
  border-color: var(--acc);
}
.ctx-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}
.ctx-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 6px;
  background: var(--code);
  border: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 10px;
  color: var(--muted);
}
.ctx-chip.accent {
  background: var(--acc-soft);
  border-color: var(--acc-border);
  color: var(--acc);
}
.composer-input {
  width: 100%;
  resize: none;
  border: none;
  background: transparent;
  color: var(--text);
  font-family: var(--sans);
  font-size: 12.5px;
  line-height: 1.45;
  outline: none;
}
.composer-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding-top: 2px;
  min-width: 0;
}
.bar-left,
.bar-right {
  display: flex;
  align-items: center;
  gap: 5px;
}
.bar-left { flex: 1 1 auto; min-width: 0; overflow: hidden; }
.bar-right { flex-shrink: 0; }
.pill-ctl {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px 8px;
  border-radius: 999px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--text2);
  font-size: 11px;
  cursor: pointer;
}
.pill-ctl:hover {
  border-color: var(--acc-border);
  color: var(--text);
}
.pill-ctl.plan {
  background: var(--info-bg);
  border-color: var(--info-line);
  color: var(--info);
}
.model-ctl {
  max-width: 155px;
  min-width: 0;
  flex: 0 1 auto;
}
.picker-anchor { min-width: 0; display: flex; }
.model-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}
.ctx-pct {
  font-family: var(--mono);
  font-size: 10px;
  color: var(--faint);
}
.send-circle {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  border: none;
  background: var(--acc);
  color: var(--on-acc);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
}
.send-circle:disabled {
  opacity: 0.35;
  cursor: default;
}
.send-circle.stop {
  background: var(--text);
  color: var(--bg, var(--surface));
}
.live-stop {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 9px;
  border-radius: 6px;
  border: 1px solid var(--err-line);
  background: var(--err-bg);
  font-size: 11.5px;
  font-weight: 600;
  color: var(--err);
  cursor: pointer;
  transition: background 140ms var(--ease), color 140ms var(--ease), border-color 140ms var(--ease);
}
.live-stop:hover:not(:disabled) { background: var(--err); color: var(--bg); border-color: var(--err); }
.live-stop:disabled { opacity: 0.6; }
.starter-card:disabled { opacity: 0.5; cursor: default; }
.hdr-btn:disabled { opacity: 0.4; cursor: default; }

/* Upward Model Picker Popover — anchored cleanly to composer card width (zero viewport clipping) */
.picker-anchor {
  position: static;
}
.model-popover {
  position: absolute;
  bottom: calc(100% + 8px);
  left: 0;
  right: 0;
  padding: 6px;
  border-radius: 11px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  z-index: 1500;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.pop-sec {
  padding: 4px 8px 2px;
  font-size: 9.5px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--faint);
}
.pop-row-split {
  display: flex;
  align-items: center;
  gap: 4px;
}
.pop-item {
  flex: 1;
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 8px;
  border: none;
  border-radius: 7px;
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.pop-item:hover {
  background: var(--subtle);
}
.pop-item.active {
  background: var(--acc-soft);
  color: var(--acc);
}
.pop-item strong {
  display: block;
  font-size: 11.5px;
}
.pop-item span {
  display: block;
  font-size: 10px;
  color: var(--muted);
}
.pop-run-btn {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 4px 7px;
  border-radius: 6px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  font-size: 10px;
  font-weight: 600;
  cursor: pointer;
  flex-shrink: 0;
}
.pop-divider {
  height: 1px;
  background: var(--line);
  margin: 4px 2px;
}
.pop-think-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 4px 8px;
  font-size: 11px;
  color: var(--muted);
}
.pop-seg {
  display: flex;
  gap: 2px;
  padding: 2px;
  border-radius: 6px;
  background: var(--code);
}
.pop-seg button {
  padding: 2px 7px;
  border: none;
  border-radius: 4px;
  background: transparent;
  color: var(--muted);
  font-size: 10.5px;
  cursor: pointer;
}
.pop-seg button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
}
.pop-footer-btn {
  margin-top: 3px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 8px;
  border: none;
  border-radius: 7px;
  background: var(--subtle);
  color: var(--text2);
  font-size: 11px;
  cursor: pointer;
}
.pop-footer-btn:hover {
  color: var(--acc);
}
.pop-footer-btn.primary {
  background: var(--acc);
  color: var(--on-acc);
  font-weight: 600;
}
.pop-footer-btn.primary:hover { color: var(--on-acc); filter: brightness(1.08); }
.pop-item { gap: 9px; justify-content: flex-start; }
.pop-ico { flex-shrink: 0; color: var(--muted); }
.pop-item.active .pop-ico { color: var(--acc); }
.pop-text { flex: 1; min-width: 0; }
.pop-text span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pop-check { flex-shrink: 0; color: var(--acc); }
.pop-empty {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 8px 8px 6px;
}
.pop-empty strong { font-size: 12px; color: var(--text); }
.pop-empty span { font-size: 11px; line-height: 1.45; color: var(--muted); }
.pill-ctl.attention {
  border-color: var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
}

/* First-run: say plainly that a model is missing, with the one action that fixes it */
.setup-card {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 10px;
  border-radius: 10px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  text-align: left;
}
.setup-ico { flex-shrink: 0; color: var(--acc); }
.setup-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.setup-text strong { font-size: 12px; color: var(--text); }
.setup-text span { font-size: 11px; line-height: 1.4; color: var(--muted); }
.setup-btn {
  flex-shrink: 0;
  height: 26px;
  padding: 0 11px;
  border: none;
  border-radius: 7px;
  background: var(--acc);
  color: var(--on-acc);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.setup-btn:hover { filter: brightness(1.08); }

.ok { color: var(--ok); flex-shrink: 0; }
.err { color: var(--err); flex-shrink: 0; }

.turn-ctx-row {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  margin-bottom: 5px;
}
.turn-ctx-tag {
  font-size: 10px;
  font-family: var(--font-mono);
  padding: 1px 6px;
  border-radius: 5px;
  background: rgba(212, 162, 76, 0.14);
  color: var(--gold);
  border: 1px solid rgba(212, 162, 76, 0.25);
}
.ctx-chip.mention {
  background: rgba(212, 162, 76, 0.13);
  border-color: rgba(212, 162, 76, 0.35);
  color: var(--gold);
}
.chip-x {
  background: transparent;
  border: none;
  color: inherit;
  cursor: pointer;
  padding: 0 1px;
  display: inline-flex;
  opacity: 0.75;
}
.chip-x:hover { opacity: 1; }
.plan-exec-bar {
  margin-top: 8px;
}
.plan-exec-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 6px 11px;
  border-radius: 7px;
  border: 1px solid rgba(235, 111, 108, 0.45);
  background: rgba(235, 111, 108, 0.14);
  color: var(--acc);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.plan-exec-btn:hover {
  background: rgba(235, 111, 108, 0.24);
}
.composer-card {
  position: relative;
}
.mention-popover {
  position: absolute;
  left: 8px;
  right: 8px;
  bottom: calc(100% + 6px);
  z-index: 40;
  background: var(--elev);
  border: 1px solid var(--line2);
  border-radius: 10px;
  box-shadow: 0 14px 36px rgba(0, 0, 0, 0.55);
  overflow: hidden;
  display: flex;
  flex-direction: column;
}
.mention-tabs {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 6px 8px;
  border-bottom: 1px solid var(--line);
  background: var(--bar);
}
.mention-tabs button {
  padding: 3px 8px;
  border: 1px solid transparent;
  border-radius: 5px;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.mention-tabs button.active {
  background: var(--acc-soft);
  border-color: var(--acc-border);
  color: var(--acc);
}
.mention-tabs .mention-x {
  margin-left: auto;
  padding: 3px;
}
.mention-search {
  margin: 6px 8px 4px;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 11.5px;
}
.mention-list {
  max-height: 210px;
  overflow-y: auto;
  padding: 4px 6px 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.mention-row {
  display: flex;
  align-items: center;
  gap: 8px;
  text-align: left;
  padding: 6px 8px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--text);
  cursor: pointer;
}
.mention-row:hover {
  background: var(--subtle);
}
.mention-row strong {
  display: block;
  font-size: 11.5px;
}
.mention-row span {
  display: block;
  font-size: 10px;
  color: var(--muted);
  font-family: var(--font-mono);
}
.mention-empty {
  padding: 12px;
  font-size: 11px;
  color: var(--muted);
  text-align: center;
}
</style>
