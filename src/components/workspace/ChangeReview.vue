<script setup lang="ts">
import ActionEvidence from '@/components/agent/ActionEvidence.vue'
import { computed, onMounted, ref, watch } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { friendlyError, type FileEdit, type CheckpointSummary } from '@/composables/useBackend';
import { plan, selectedEdits } from '@/core/workspace/review';

const props = defineProps<{
  root: string;
  previewOnly?: boolean;
  proof?:import('@/core/agent/quote').Proof;
  recheck?:import('@/core/workspace/review').ReviewGuard['recheck'];
  source: string;
  edits: FileEdit[];
  commit: (edits: FileEdit[]) => Promise<CheckpointSummary[]>;
}>();
const emit = defineEmits<{ accept: []; done: [result: CheckpointSummary[]] }>();
function labelFor(path: string) {
  const folder = props.root.replace(/\\/g, '/').replace(/\/+$/, '') + '/';
  const file = path.replace(/\\/g, '/');
  return file.toLowerCase().startsWith(folder.toLowerCase()) ? file.slice(folder.length) : file;
}
const dialog = ref<HTMLDialogElement>();
const changes = ref(props.edits.map(plan));
const selected = computed(() => selectedEdits(changes.value));
const selectionLabel=computed(()=>{
  let total=0, count=0
  for (const change of changes.value) for(const hunk of change.hunks) {
    total++
    if(hunk.selected) count++
  }
  const files=selected.value.length
  return `${count} of ${total} ${total===1?'change':'changes'} selected across ${files} ${files===1?'file':'files'}`
})
const busy = ref(false);
const error = ref('');
const checks = ref<string[]>([]);
const actionResult = ref<import('@/core/agent/recheck').ReviewResult>()
const failed = computed(()=>actionResult.value?.passed===false || checks.value.some(line=>line.includes('· Checks failed')||line.includes('· Checks unavailable')))
const checked = ref(false);
watch(selected, () => {
  checks.value = [];
  actionResult.value=undefined;
  checked.value = false;
  error.value = '';
});
onMounted(() => dialog.value?.showModal());
async function apply() {
  if (busy.value || !selected.value.length) return;
  if(props.previewOnly){emit('accept');return}
  busy.value = true;
  error.value = '';
  try {
    if (!checked.value) {
      for (const edit of selected.value) {
        if (!/\.lua$/i.test(edit.path)) continue;
        const name = edit.path.split(/[\\/]/).pop();
        try {
          const report = await invoke<{
            passed: boolean;
            syntax_error?: string;
            sim_error?: string;
            errors: number;
            warnings: number;
            unverified_hashes: number;
            not_natives: number;
            natives_note?: string;
            diagnostics: { message: string }[];
          }>('verify_proposal', { root: props.root, path: edit.path, content: edit.content });
          const detail =
            report.syntax_error ||
            report.sim_error ||
            report.natives_note ||
            report.diagnostics[0]?.message ||
            '';
          checks.value.push(
            `${name} · ${report.passed ? 'Lua file checks passed' : 'Checks failed'} · ${report.errors} errors · ${report.warnings} warnings · ${report.unverified_hashes + report.not_natives} unverified natives ${detail}`
          );
        } catch (e) {
          checks.value.push(`${name} · Checks unavailable · ${friendlyError(e)}`);
        }
      }
      if (props.recheck) {
        try { actionResult.value=await props.recheck(selected.value) }
        catch(e) { actionResult.value={label:'Last F5 check',passed:false,detail:friendlyError(e)} }
      }
      checked.value = true;
      if (checks.value.length || props.recheck) return;
    }
    if (actionResult.value?.stillCurrent && !await actionResult.value.stillCurrent()) {
      actionResult.value = undefined;
      checked.value = false;
      checks.value = [];
      throw Error('The files loaded by this proposal changed. Run the checks again.');
    }
    emit('done', await props.commit(selected.value));
  } catch (e) {
    error.value = friendlyError(e);
  } finally {
    busy.value = false;
  }
}
</script>
<template>
  <dialog
    ref="dialog"
    aria-labelledby="review-title"
    @cancel.prevent="!busy && emit('done', [])"
    @keydown.stop
  >
    <h2 id="review-title">{{ source }} · Review changes</h2>
    <p v-if="previewOnly">Studio will save these changes together. Check the paths and changed lines. You can go back without writing files.</p>
    <p v-else-if="proof">These changes were simulated together. Apply or discard them as a set.</p>
    <p v-else>Choose which changes to apply. File checks cover syntax, lint and simulated startup. Gameplay is untested.</p>
    <p v-if="recheck">The last F5 expectation will run against the selected changes in memory.</p>
    <p v-if="!proof&&!previewOnly" class="selection" role="status">{{ selectionLabel }}</p>
    <div class="files">
      <ActionEvidence v-if="proof" :proof="proof" />
      <details v-for="c in changes" :key="c.edit.path" :open="!previewOnly || (c.edit.expected !== null && !c.edit.path.endsWith('studio.json'))">
        <summary :title="c.edit.path">
          {{ c.edit.expected === null ? 'New · ' : '' }}{{ labelFor(c.edit.path) }}
        </summary>
        <label v-for="h in c.hunks" :key="h.line">
          <input v-if="!previewOnly && !proof" v-model="h.selected" type="checkbox" :disabled="busy" /> Line {{ h.line }}
          <pre v-if="h.before" class="removed">{{ h.before }}</pre>
          <pre v-if="h.after" class="added">{{ h.after }}</pre>
        </label>
      </details>
    </div>
    <div aria-live="polite" class="results">
      <p v-for="(check, i) in checks" :key="i" :class="{ passed: check.includes('· Lua file checks passed') }">
        {{ check }}
      </p>
      <div v-if="actionResult" class="action-check" :class="{passed:actionResult.passed}">
        <strong>{{ actionResult.label }} · {{ actionResult.passed?'Matched in simulation':'Check failed or unavailable' }}</strong>
        <div>{{ actionResult.detail }}</div>
      </div>
      <p v-if="failed">Review the failed or unavailable checks. You can discard these edits or explicitly apply them with the risks shown above.</p>
      <p v-if="error" role="alert">{{ error }}</p>
    </div>
    <footer>
      <button :disabled="busy" @click="emit('done', [])">{{ previewOnly ? 'Back to Studio' : 'Discard proposal' }}</button>
      <button class="primary" :disabled="busy || !selected.length" @click="apply">
        {{
          previewOnly ? 'Save ' + selected.length + (selected.length === 1 ? ' file' : ' files') : busy
            ? 'Working…'
            : !checked && (recheck || selected.some((e) => /\.lua$/i.test(e.path)))
              ? 'Check selected Lua'
              : (failed?'Apply despite warnings to ':'Apply to ') + selected.length + (selected.length === 1 ? ' file' : ' files')
        }}
      </button>
    </footer>
  </dialog>
</template>
<style scoped>
.selection { font-weight:600; margin:0; font-variant-numeric:tabular-nums }
dialog[open] {
  margin: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
  width: min(860px, 92vw);
  max-height: 88vh;
  background: var(--surface);
  color: var(--text);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  padding: 20px;
  border-radius: 10px;
}
dialog::backdrop {
  background: #0009;
}
.files,
.results {
  overflow: auto;
  overflow-wrap: anywhere;
}
.results {
  max-height: 22vh;
  color: var(--warn);
  flex-shrink: 0;
}
.action-check { white-space:pre-wrap; overflow-wrap:anywhere; }
.passed {
  color: var(--ok);
}
h2,
p {
  margin: 0;
}
h2 {
  font-size: 18px;
}
p {
  line-height: 1.5;
}
details {
  padding: 8px;
  border: 1px solid var(--line2);
  border-radius: var(--radius-md);
}
details + details {
  margin-top: 8px;
}
summary,
label,
button {
  cursor: pointer;
  padding: 6px;
  display: block;
}
summary {
  display: list-item;
  font-weight: bold;
}
pre {
  padding: 5px 12px;
  white-space: pre-wrap;
  font: 12px/1.55 var(--mono);
  margin: 6px 0 0;
  border-radius: var(--radius-sm);
}
.removed {
  background: var(--err-bg);
  color: var(--err);
  border-left: 3px solid var(--err-line);
}
.added {
  background: var(--ok-bg);
  color: var(--ok);
  border-left: 3px solid var(--ok-line);
}
footer {
  display: flex;
  justify-content: space-between;
}
button {
  color: var(--text);
  background: var(--subtle);
  border: 1px solid var(--line2);
  border-radius: 5px;
  padding: 7px 12px;
}
button.primary {
  background: var(--acc);
  color: var(--on-acc);
  border-color: var(--acc);
  font-weight: 600;
}
button:enabled:hover {
  box-shadow: 0 0 0 1px var(--acc);
}
button:disabled {
  opacity: 0.55;
}
</style>
