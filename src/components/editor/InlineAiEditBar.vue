<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from 'vue';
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
} from 'lucide-vue-next';
import {
  activeModelDisplayName,
  activeModelId,
  activeProviderId,
  agentConfig,
  enabledSkillNames,
} from '@/composables/useAgentConfig';
import { backend, type Diagnostic } from '@/composables/useBackend';

const props = defineProps<{
  filePath: string;
  fileContent: string;
  selectedText: string;
  diagnostics: Diagnostic[];
  workspaceRoot: string | null;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'preview-diff', payload: { before: string; after: string; instruction: string }): void;
  (e: 'apply', newContent: string): void;
  (e: 'toast', msg: string): void;
}>();

const instruction = ref('');
const inputEl = ref<HTMLInputElement | null>(null);
const running = ref(false);
const errorMsg = ref<string | null>(null);
const proposedCode = ref<string | null>(null);

const fileName = computed(() => props.filePath.split(/[\\/]/).pop() || 'script.lua');
const isSelection = computed(() => props.selectedText.trim().length > 0);
const targetPreviewLines = computed(() =>
  isSelection.value
    ? `${props.selectedText.split('\n').length} selected lines`
    : `${props.fileContent.split('\n').length} lines (full file)`
);

const QUICK_PRESETS = [
  {
    id: 'fix-diags',
    label: 'Fix RedM Diagnostics',
    icon: ShieldCheck,
    prompt: 'Fix all RedM linter errors, warnings, unverified native hashes, and SQL/security issues.',
  },
  {
    id: 'resmon',
    label: '0.00ms Resmon',
    icon: Zap,
    prompt: 'Optimize loops for 0.00ms idle resmon using adaptive Wait(sleep) distance checks.',
  },
  {
    id: 'hmr-cleanup',
    label: 'Add onResourceStop',
    icon: RotateCcw,
    prompt: 'Add complete onResourceStop HMR teardown for all spawned peds, objects, blips, prompts, and NUI focus.',
  },
  {
    id: 'refactor',
    label: 'Clean & Idiomatic Lua 5.4',
    icon: Wrench,
    prompt: 'Refactor cleanly into idiomatic RedM Lua 5.4 using compile-time backtick JOAAT hashes and modern exports.',
  },
];

function extractCodeFromReply(reply: string): string {
  const m = reply.match(/```(?:lua|js|ts|html|css|json|sql)?\s*\n([\s\S]*?)```/i);
  if (m && m[1].trim().length > 0) return m[1].replace(/\n$/, '');
  return reply.trim();
}

async function runInlineEdit(overrideInstruction?: string) {
  const ask = (overrideInstruction ?? instruction.value).trim();
  if (!ask || running.value) return;
  instruction.value = ask;
  running.value = true;
  errorMsg.value = null;

  const targetSnippet = isSelection.value ? props.selectedText : props.fileContent;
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
    isSelection.value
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
      active_file_path: props.filePath,
      active_file_content: props.fileContent,
      selected_text: isSelection.value ? props.selectedText : null,
      redlookup_mcp_url: agentConfig.mcpUrl || null,
      execution_mode: 'plan', // Keep inline edit pure — user explicitly Accepts or Rejects diff!
      thinking_mode: 'fast',
      enabled_skills: enabledSkillNames.value,
      history: [],
      prompt: systemAsk,
    });

    const extracted = extractCodeFromReply(res.reply);
    if (!extracted) {
      errorMsg.value = 'Model returned an empty edit. Try a more specific instruction.';
      return;
    }

    const nextFullContent = isSelection.value
      ? props.fileContent.replace(targetSnippet, extracted)
      : extracted;

    proposedCode.value = nextFullContent;
    emit('preview-diff', {
      before: props.fileContent,
      after: nextFullContent,
      instruction: ask,
    });
  } catch (err) {
    errorMsg.value = String(err);
  } finally {
    running.value = false;
  }
}

function acceptEdit() {
  if (!proposedCode.value) return;
  emit('apply', proposedCode.value);
  emit('close');
}

function discardEdit() {
  proposedCode.value = null;
  emit('close');
}

onMounted(() => {
  nextTick(() => inputEl.value?.focus());
});
</script>

<template>
  <div class="inline-edit-bar" @keydown.esc.stop.prevent="discardEdit">
    <div class="ie-top">
      <div class="ie-brand">
        <Sparkles :size="14" class="ie-spark" />
        <span class="ie-title">Scout Inline Edit</span>
        <span class="ie-scope">{{ fileName }} · {{ targetPreviewLines }}</span>
        <span class="ie-model">{{ activeModelDisplayName }}</span>
      </div>
      <button class="ie-close" title="Close (Esc)" @click="discardEdit">
        <X :size="14" />
      </button>
    </div>

    <div class="ie-input-row">
      <input
        ref="inputEl"
        v-model="instruction"
        type="text"
        class="ie-input"
        :disabled="running"
        placeholder="Describe the edit (e.g. 'add invisible ped fix + onResourceStop cleanup')…"
        @keydown.enter.exact.prevent="proposedCode ? acceptEdit() : runInlineEdit()"
      />
      <button
        v-if="!proposedCode"
        class="ie-btn primary"
        :disabled="running || !instruction.trim()"
        @click="runInlineEdit()"
      >
        <Loader2 v-if="running" :size="13" class="spin" />
        <Sparkles v-else :size="13" />
        <span>{{ running ? 'Generating…' : 'Generate' }}</span>
      </button>
      <template v-else>
        <button class="ie-btn accept" @click="acceptEdit">
          <Check :size="13" /> Accept Diff
        </button>
        <button class="ie-btn" @click="runInlineEdit()">
          <RotateCcw :size="12" /> Retry
        </button>
        <button class="ie-btn danger" @click="discardEdit">
          <Undo2 :size="12" /> Reject
        </button>
      </template>
    </div>

    <div v-if="!proposedCode && !running" class="ie-presets">
      <button
        v-for="p in QUICK_PRESETS"
        :key="p.id"
        class="ie-preset"
        @click="runInlineEdit(p.prompt)"
      >
        <component :is="p.icon" :size="11" />
        <span>{{ p.label }}</span>
      </button>
    </div>

    <div v-if="errorMsg" class="ie-error">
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
  outline: none;
}

.ie-input:focus {
  border-color: var(--accent);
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
