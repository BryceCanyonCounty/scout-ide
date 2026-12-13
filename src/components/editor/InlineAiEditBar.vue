<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  Sparkles,
  X,
  Check,
  Undo2,
  Loader2,
  ShieldCheck,
  Zap,
  Wrench,
  RotateCcw,
  Info,
} from 'lucide-vue-next';
import {
  activeModelConfigured,
  activeModelDisplayName,
  activeModelId,
  activeProviderId,
  agentConfig,
  enabledSkillNames,
  refreshAgentHealth,
  slmStatus,
} from '@/composables/useAgentConfig';
import { backend, friendlyError, type Diagnostic } from '@/composables/useBackend';

const props = defineProps<{
  filePath: string;
  fileContent: string;
  selectedText: string;
  diagnostics: Diagnostic[];
  workspaceRoot: string | null;
  /**
   * Where the selection starts and ends in the file, as character offsets (the numbers the editor
   * reports). Optional. With them, the edit goes exactly where the selection is; without them it
   * goes to the first place the selected text appears.
   */
  selectionFrom?: number;
  selectionTo?: number;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'preview-diff', payload: { before: string; after: string; instruction: string }): void;
  (e: 'apply', newContent: string): void;
  (e: 'toast', msg: string): void;
}>();

/** A suggested edit, with the file and text it was made for. */
interface Proposal {
  filePath: string;
  before: string;
  after: string;
}

const rootEl = ref<HTMLElement | null>(null);
const instruction = ref('');
const inputEl = ref<HTMLInputElement | null>(null);
const running = ref(false);
const errorMsg = ref<string | null>(null);
const proposal = ref<Proposal | null>(null);
/** Only the newest request may show its result; closing the bar cancels the one in flight. */
let runToken = 0;

const fileName = computed(() => props.filePath.split(/[\\/]/).pop() || 'script.lua');
const isSelection = computed(() => props.selectedText.trim().length > 0);
const scopeLabel = computed(() => {
  if (isSelection.value) {
    const n = props.selectedText.split('\n').length;
    return n === 1 ? '1 selected line' : `${n} selected lines`;
  }
  const n = props.fileContent.split('\n').length;
  return n === 1 ? 'whole file (1 line)' : `whole file (${n} lines)`;
});

/**
 * No model can answer, and we know that for sure. For the built-in model that needs its status to
 * have been read at least once; until then we do not claim anything.
 */
const noModel = computed(
  () => !activeModelConfigured.value && (agentConfig.mode !== 'slm' || slmStatus.value !== null)
);

// `prompt` is what Scout is asked to do. It is also shown in the box and above the changes,
// so it is written the way a person would say it.
const QUICK_PRESETS = [
  {
    id: 'fix-diags',
    label: 'Fix the Problems',
    icon: ShieldCheck,
    prompt: 'Fix every problem found in this code: errors, warnings, wrong native hashes, and unsafe database or event code.',
  },
  {
    id: 'resmon',
    label: 'Make It Lighter',
    icon: Zap,
    prompt: 'Make this code use less of the game and server. Loops should wait longer whenever nothing nearby needs them.',
  },
  {
    id: 'hmr-cleanup',
    label: 'Add Cleanup',
    icon: RotateCcw,
    prompt: 'Add cleanup for when the resource stops: remove every ped, object, blip and prompt this code creates, and release interface focus.',
  },
  {
    id: 'refactor',
    label: 'Tidy Up',
    icon: Wrench,
    prompt: 'Tidy this code up without changing what it does. Use backtick names instead of GetHashKey, and the current framework exports.',
  },
];

function extractCodeFromReply(reply: string): string {
  const m = reply.match(/```(?:lua|js|ts|html|css|json|sql)?\s*\n([\s\S]*?)```/i);
  if (m && m[1].trim().length > 0) return m[1].replace(/\n$/, '');
  return reply.trim();
}

/**
 * The most file text (in characters) a model can rewrite in one go: the whole file goes in,
 * and the whole file has to come back out. Mirrors max_context_for_provider in the backend;
 * the built-in model is also limited by the length of one reply.
 */
function wholeFileLimitChars(provider: string): number {
  const windowTokens: Record<string, number> = {
    slm: 24_000,
    anthropic: 160_000,
    gemini: 180_000,
    openai: 120_000,
    openrouter: 120_000,
  };
  const tokens = provider === 'slm' ? 7_000 : Math.min((windowTokens[provider] ?? 32_000) * 0.35, 12_000);
  return Math.floor(tokens * 3.5);
}

/** The run in flight, so closing the bar can stop it. */
let currentRunId: string | null = null;

function stopCurrentRun() {
  if (currentRunId) void backend.stopScoutAgent(currentRunId).catch(() => {});
  currentRunId = null;
}

const toLf = (s: string) => s.replace(/\r\n/g, '\n');
const toCrlf = (s: string) => s.replace(/\r?\n/g, '\r\n');

/** Give new text the same kind of line endings as the file it goes into. */
function matchLineEndings(text: string, file: string): string {
  return file.includes('\r\n') ? toCrlf(text) : text;
}

/** Turn an editor offset (every line break counts as one character) into an offset in text that uses "\r\n". */
function offsetInCrlfText(content: string, editorOffset: number): number {
  let i = 0;
  let seen = 0;
  while (seen < editorOffset && i < content.length) {
    i += content[i] === '\r' && content[i + 1] === '\n' ? 2 : 1;
    seen++;
  }
  return i;
}

/**
 * Put `replacement` where the selection is and return the new file text, or null when the selected
 * text cannot be found.
 *
 * The text is joined by hand or through a replacer function, never with a replacement string:
 * `"…".replace(a, b)` gives `$&`, `$'`, `` $` `` and `$$` in `b` a special meaning, and generated Lua
 * is free to contain them.
 */
function replaceSelection(
  content: string,
  selected: string,
  replacement: string,
  from?: number,
  to?: number
): string | null {
  const usesCrlf = content.includes('\r\n');
  const insert = matchLineEndings(replacement, content);

  if (typeof from === 'number' && typeof to === 'number' && from >= 0 && to > from) {
    // 1. The offsets point straight at the selection.
    if (to <= content.length && content.slice(from, to) === selected) {
      return content.slice(0, from) + insert + content.slice(to);
    }
    // 2. The file uses "\r\n" but the editor counted each line break as one character.
    if (usesCrlf) {
      const start = offsetInCrlfText(content, from);
      const end = offsetInCrlfText(content, to);
      if (toLf(content.slice(start, end)) === toLf(selected)) {
        return content.slice(0, start) + insert + content.slice(end);
      }
    }
  }

  // 3. No usable offsets: the first place the selected text appears.
  if (content.includes(selected)) return content.replace(selected, () => insert);
  const selectedCrlf = toCrlf(selected);
  if (usesCrlf && content.includes(selectedCrlf)) {
    return content.replace(selectedCrlf, () => insert);
  }
  return null;
}

async function runInlineEdit(overrideInstruction?: string) {
  const ask = (overrideInstruction ?? instruction.value).trim();
  if (!ask || running.value || noModel.value) return;
  instruction.value = ask;
  // A whole-file edit sends the whole file and gets the whole file back. Too big for the
  // chosen model, it would come back cut short, so ask for a selection instead.
  if (!isSelection.value && props.fileContent.length > wholeFileLimitChars(activeProviderId.value)) {
    errorMsg.value = `This file is too big for ${activeModelDisplayName.value} to rewrite in one go. Select the part you want changed, then try again.`;
    return;
  }
  running.value = true;
  errorMsg.value = null;
  const token = ++runToken;
  const runId = `inline-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  currentRunId = runId;

  // Everything the answer will be applied to is fixed now. The file, the selection or even the
  // open tab can change while Scout is working, and the result must not land on any of those.
  const basePath = props.filePath;
  const baseContent = props.fileContent;
  const selected = isSelection.value ? props.selectedText : null;
  const selFrom = props.selectionFrom;
  const selTo = props.selectionTo;

  const diagSummary =
    props.diagnostics.length > 0
      ? props.diagnostics
          .slice(0, 12)
          .map((d) => `Line ${d.line} [${d.code}/${d.severity}]: ${d.message}`)
          .join('\n')
      : 'None';

  const systemAsk = [
    `Inline code edit task for ${fileName.value}.`,
    `Instruction: ${ask}`,
    `Current Diagnostics:\n${diagSummary}`,
    selected !== null
      ? 'Return ONLY the updated replacement code for the Selected Code inside a single ```lua``` code block. No commentary outside the block.'
      : 'Return ONLY the complete updated file content inside a single ```lua``` code block. Preserve unaffected logic and include zero commentary outside the block.',
  ].join('\n\n');

  try {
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
      active_file_path: basePath,
      active_file_content: baseContent,
      selected_text: selected,
      redlookup_mcp_url: agentConfig.mcpUrl || null,
      execution_mode: 'plan', // Keep inline edit pure — user explicitly Accepts or Rejects diff!
      thinking_mode: 'fast',
      enabled_skills: enabledSkillNames.value,
      history: [],
      prompt: systemAsk,
      run_id: runId,
      origin: 'inline',
      // The whole file, uncut, when the whole file is to be rewritten.
      full_file: selected === null,
    });
    if (token !== runToken) return;

    const extracted = extractCodeFromReply(res.reply);
    if (!extracted) {
      errorMsg.value = 'Scout did not suggest a change. Try describing it in more detail.';
      return;
    }

    const nextFullContent =
      selected !== null
        ? replaceSelection(baseContent, selected, extracted, selFrom, selTo)
        : matchLineEndings(
            // The reply loses its last line break; keep the one the file ends with.
            /\n$/.test(baseContent) && !/\n$/.test(extracted) ? `${extracted}\n` : extracted,
            baseContent
          );
    if (nextFullContent === null) {
      errorMsg.value = 'Scout could not find the selected text in the file. Select it again, then press Try Again.';
      return;
    }
    if (nextFullContent === baseContent) {
      errorMsg.value = 'Scout did not suggest a change. Try describing it in more detail.';
      return;
    }

    proposal.value = { filePath: basePath, before: baseContent, after: nextFullContent };
    emit('preview-diff', {
      before: baseContent,
      after: nextFullContent,
      instruction: ask,
    });
  } catch (err) {
    if (token !== runToken) return;
    errorMsg.value = `Scout could not make this edit. ${friendlyError(err)}`;
  } finally {
    if (currentRunId === runId) currentRunId = null;
    if (token === runToken) running.value = false;
  }
}

function acceptEdit() {
  const p = proposal.value;
  if (!p) return;
  // The suggestion replaces the whole file text, so it is only safe on the exact text it was made from.
  if (p.filePath !== props.filePath) {
    errorMsg.value = 'This suggestion was made for a different file, so it was not applied. Press Try Again to ask for this file.';
    return;
  }
  if (p.before !== props.fileContent) {
    errorMsg.value = 'The file changed after Scout made this suggestion, so it was not applied. Press Try Again for a fresh one.';
    return;
  }
  emit('apply', p.after);
  emit('close');
}

function discardEdit() {
  runToken++;
  stopCurrentRun();
  proposal.value = null;
  emit('close');
}

/** What had the keyboard before the bar opened (normally the editor). */
let opener: HTMLElement | null = null;

onMounted(() => {
  opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  nextTick(() => inputEl.value?.focus());
  // Make sure we know whether the built-in model is there before saying it is not.
  if (agentConfig.mode === 'slm' && slmStatus.value === null) {
    refreshAgentHealth().catch(() => {
      /* status stays unknown: the bar stays usable and a failed request explains itself */
    });
  }
});

onBeforeUnmount(() => {
  runToken++;
  stopCurrentRun();
  // Hand the keyboard back, but only if it is still in the bar and the opener is still on screen.
  const active = document.activeElement;
  if (
    rootEl.value &&
    active instanceof Node &&
    rootEl.value.contains(active) &&
    opener &&
    opener !== document.body &&
    opener.isConnected
  ) {
    opener.focus();
  }
});
</script>

<template>
  <div
    ref="rootEl"
    class="inline-edit-bar"
    role="group"
    aria-label="Ask Scout"
    :aria-busy="running"
    @keydown.esc.stop.prevent="discardEdit"
  >
    <div class="ie-top">
      <div class="ie-brand">
        <Sparkles :size="14" class="ie-spark" />
        <span class="ie-title">Ask Scout</span>
        <span class="ie-scope">{{ fileName }} · {{ scopeLabel }}</span>
        <span v-if="!noModel" class="ie-model" title="The model that will answer">{{ activeModelDisplayName }}</span>
      </div>
      <button type="button" class="ie-close" title="Close (Esc)" aria-label="Close" @click="discardEdit">
        <X :size="14" />
      </button>
    </div>

    <div v-if="noModel" class="ie-notice" role="status">
      <Info :size="14" class="ie-notice-icon" />
      <span>
        Scout needs a model before it can edit your code. Open Settings and choose Models to
        install the built-in model or add an API key, then come back here.
      </span>
    </div>

    <div class="ie-input-row">
      <input
        ref="inputEl"
        v-model="instruction"
        type="text"
        class="ie-input"
        :disabled="running"
        aria-label="What should Scout change?"
        placeholder="What should Scout change? For example: add a cooldown to this command"
        @keydown.enter.exact.prevent="proposal ? acceptEdit() : runInlineEdit()"
      />
      <button
        v-if="!proposal"
        type="button"
        class="ie-btn primary"
        :disabled="running || noModel || !instruction.trim()"
        :title="noModel ? 'Set up a model in Settings first' : 'Scout shows what it would change. Nothing is changed until you press Apply.'"
        @click="runInlineEdit()"
      >
        <Loader2 v-if="running" :size="13" class="spin" />
        <Sparkles v-else :size="13" />
        <span>{{ running ? 'Working…' : 'Show Changes' }}</span>
      </button>
      <template v-else>
        <button type="button" class="ie-btn accept" :disabled="running" title="Put these changes in the file" @click="acceptEdit">
          <Check :size="13" /> Apply
        </button>
        <button type="button" class="ie-btn" :disabled="running" title="Ask again for a different suggestion" @click="runInlineEdit()">
          <Loader2 v-if="running" :size="12" class="spin" />
          <RotateCcw v-else :size="12" />
          {{ running ? 'Working…' : 'Try Again' }}
        </button>
        <button type="button" class="ie-btn danger" title="Leave the file as it is" @click="discardEdit">
          <Undo2 :size="12" /> Discard
        </button>
      </template>
    </div>

    <div v-if="!proposal && !running && !noModel" class="ie-presets" role="group" aria-label="Common requests">
      <button
        v-for="p in QUICK_PRESETS"
        :key="p.id"
        type="button"
        class="ie-preset"
        :title="p.prompt"
        @click="runInlineEdit(p.prompt)"
      >
        <component :is="p.icon" :size="11" />
        <span>{{ p.label }}</span>
      </button>
    </div>

    <div v-if="errorMsg" class="ie-error" role="alert">
      {{ errorMsg }}
    </div>
  </div>
</template>

<style scoped>
.inline-edit-bar {
  position: relative;
  z-index: 25;
  margin: 8px 12px 4px;
  padding: 10px 12px;
  background: linear-gradient(180deg, rgba(32, 26, 26, 0.98), rgba(22, 18, 18, 0.99));
  border: 1px solid rgba(235, 111, 108, 0.45);
  border-radius: 10px;
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.52), 0 0 0 1px rgba(235, 111, 108, 0.12);
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.ie-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.ie-brand {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.ie-spark {
  color: var(--accent);
  flex-shrink: 0;
}

.ie-title {
  font-size: 12px;
  font-weight: 700;
  color: var(--text-1);
}

.ie-scope {
  font-size: 11px;
  font-family: var(--font-mono);
  color: var(--text-3);
  background: var(--bg-2);
  border: 1px solid var(--border);
  border-radius: 5px;
  padding: 1px 6px;
}

.ie-model {
  font-size: 10.5px;
  color: var(--gold);
  background: rgba(212, 162, 76, 0.12);
  border: 1px solid rgba(212, 162, 76, 0.25);
  border-radius: 5px;
  padding: 1px 6px;
}

.ie-close {
  background: transparent;
  border: none;
  color: var(--text-3);
  cursor: pointer;
  padding: 3px;
  border-radius: 5px;
  display: inline-flex;
}

.ie-close:hover {
  background: var(--bg-2);
  color: var(--text-1);
}

.ie-input-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.ie-input {
  flex: 1;
  background: var(--bg-0);
  border: 1px solid var(--border-strong);
  border-radius: 7px;
  color: var(--text-1);
  padding: 7px 10px;
  font-size: 12.5px;
}

.ie-input:focus {
  border-color: var(--accent);
}

/* Visible keyboard focus on everything in the bar */
.ie-input:focus-visible,
.ie-btn:focus-visible,
.ie-preset:focus-visible,
.ie-close:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}

.ie-notice {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  font-size: 12px;
  line-height: 1.45;
  color: var(--text-1);
  background: rgba(212, 162, 76, 0.12);
  border: 1px solid rgba(212, 162, 76, 0.3);
  border-radius: 7px;
  padding: 7px 9px;
}

.ie-notice-icon {
  color: var(--gold);
  flex-shrink: 0;
  margin-top: 2px;
}

.ie-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 11px;
  border-radius: 7px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  white-space: nowrap;
}

.ie-btn:hover:not(:disabled) {
  border-color: var(--border-strong);
  background: var(--bg-3);
}

.ie-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.ie-btn.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: #140f0f;
}

.ie-btn.accept {
  background: #2f9e66;
  border-color: #36b575;
  color: #071910;
}

.ie-btn.danger:hover {
  border-color: #e05d5d;
  color: #ff8e8e;
}

.ie-presets {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.ie-preset {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 8px;
  border-radius: 6px;
  background: var(--bg-2);
  border: 1px solid var(--border);
  color: var(--text-2);
  font-size: 11px;
  cursor: pointer;
}

.ie-preset:hover {
  border-color: rgba(235, 111, 108, 0.45);
  color: var(--text-1);
}

.ie-error {
  font-size: 11.5px;
  color: #ff8e8e;
  background: rgba(224, 93, 93, 0.12);
  border: 1px solid rgba(224, 93, 93, 0.35);
  border-radius: 6px;
  padding: 6px 9px;
}

.spin {
  animation: ie-spin 0.9s linear infinite;
}

@keyframes ie-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
