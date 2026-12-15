<script setup lang="ts">
import { ChevronRight, FileCode2, CircleCheck, AlertTriangle } from 'lucide-vue-next';
import ActionEvidence from '@/components/agent/ActionEvidence.vue'
import { computed, onMounted, ref, watch } from 'vue';
import { verifyLuaEdit } from '@/core/workspace/verifyEdits';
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
const checks = ref<Array<{ name: string; passed: boolean; label: string; detail: string }>>([]);
const actionResult = ref<import('@/core/agent/recheck').ReviewResult>()
const failed = computed(() => actionResult.value?.passed === false || checks.value.some(check => !check.passed));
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
        const name = labelFor(edit.path);
        try {
          const report = await verifyLuaEdit(props.root, edit);
          const detail =
            report.syntax_error ||
            report.sim_error ||
            report.natives_note ||
            report.diagnostics[0]?.message ||
            '';
          checks.value.push({
            name,
            passed: report.passed,
            label: report.passed ? 'Lua file checks passed' : 'Checks failed',
            detail: `${report.errors} errors · ${report.warnings} warnings · ${report.unverified_hashes + report.not_natives} unverified natives ${detail}`,
          });
        } catch (e) {
          checks.value.push({ name, passed: false, label: 'Checks unavailable', detail: friendlyError(e) });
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
    <header>
      <h2 id="review-title">{{ source }} · Review changes</h2>
      <p v-if="previewOnly">Check the paths and changed lines. Studio will save these changes together.</p>
      <p v-else-if="proof">These changes were simulated together. Apply or discard them as a set.</p>
      <p v-else>Choose changes to apply. Lua checks cover syntax, lint and simulated startup. Gameplay is untested.</p>
      <p v-if="recheck">The last F5 expectation will run against the selected changes in memory.</p>
      <p v-if="!proof && !previewOnly" class="selection" role="status">{{ selectionLabel }}</p>
    </header>
    <div class="files">
      <ActionEvidence v-if="proof" :proof="proof" />
      <details v-for="c in changes" :key="c.edit.path" :open="!previewOnly || (c.edit.expected !== null && !c.edit.path.endsWith('studio.json'))">
        <summary :title="c.edit.path">
          <ChevronRight :size="15" class="chevron" />
          <FileCode2 :size="16" />
          <strong>{{ labelFor(c.edit.path) }}</strong>
          <span v-if="c.edit.expected === null">New</span>
          <span>{{ c.hunks.length }} {{ c.hunks.length === 1 ? 'change' : 'changes' }}</span>
        </summary>
        <label v-for="h in c.hunks" :key="h.line">
          <span class="line">
            <input v-if="!previewOnly && !proof" v-model="h.selected" type="checkbox" :disabled="busy"
              :aria-label="labelFor(c.edit.path) + ', line ' + h.line" />
            Line {{ h.line }}
          </span>
          <pre v-if="h.before" class="removed">{{ h.before }}</pre>
          <pre v-if="h.after" class="added">{{ h.after }}</pre>
        </label>
      </details>
    </div>
    <div aria-live="polite" class="results">
      <div v-for="check in checks" :key="check.name" class="check" :class="{ passed: check.passed }">
        <CircleCheck v-if="check.passed" :size="16" /><AlertTriangle v-else :size="16" />
        <div><strong>{{ check.name }} · {{ check.label }}</strong><p>{{ check.detail }}</p></div>
      </div>
      <div v-if="actionResult" class="check" :class="{ passed: actionResult.passed }">
        <CircleCheck v-if="actionResult.passed" :size="16" /><AlertTriangle v-else :size="16" />
        <div>
          <strong>{{ actionResult.label }} · {{ actionResult.passed ? 'Matched in simulation' : 'Check failed or unavailable' }}</strong>
          <p>{{ actionResult.detail }}</p>
        </div>
      </div>
      <p v-if="failed">Some checks failed or could not run. Review the results before applying.</p>
      <p v-if="error" role="alert">{{ error }}</p>
    </div>
    <footer>
      <button :disabled="busy" @click="emit('done', [])">{{ previewOnly ? 'Back to Studio' : 'Discard proposal' }}</button>
      <button class="primary" :class="{ warning: failed && checked }" :disabled="busy || !selected.length" @click="apply">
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
dialog[open] {
  margin:auto;
  display:flex;
  flex-direction:column;
  width:min(820px, 94vw);
  max-height:90vh;
  padding:0;
  background:var(--surface);
  color:var(--text);
  border:1px solid var(--line2);
  border-radius:18px;
  box-shadow:var(--shadow);
  font:400 13px/1.5 var(--sans);
}
dialog::backdrop { background:oklch(12% .005 65 / .52); }
header { padding:20px 24px 16px; color:var(--text3); }
h2 { margin:0 0 5px; color:var(--text); font:650 19px/1.35 var(--sans); letter-spacing:-.025em; }
p { margin:0; }
.selection { margin-top:10px; color:var(--text); font-weight:550; font-variant-numeric:tabular-nums; }
.files, .results { overflow:auto; overflow-wrap:anywhere; overscroll-behavior:contain; }
.files { padding:0 22px 18px; min-height:72px; }
details { border:1px solid var(--line2); border-radius:12px; overflow:hidden; }
details + details { margin-top:12px; }
summary, .line, footer { display:flex; align-items:center; gap:9px; }
summary { cursor:pointer; padding:11px 14px; background:var(--subtle); color:var(--text3); font-size:12px; }
summary:hover { background:var(--chip); }
summary svg { flex:none; }
summary strong { flex:1; color:var(--text); font:550 13px/1.5 var(--mono); }
details[open] .chevron { transform:rotate(90deg); }
label { display:block; }
label:has(input) { cursor:pointer; }
.line { padding:8px 16px; font:500 12px var(--sans); color:var(--text3); }
input { width:15px; height:15px; margin:0; accent-color:var(--acc); }
pre {
  position:relative;
  padding:7px 14px 7px 40px;
  white-space:pre-wrap;
  font:12.5px/1.6 var(--mono);
  tab-size:4;
  margin:0;
  user-select:text;
}
pre::before { position:absolute; left:18px; font-weight:600; }
.removed::before { content:'−'; }
.added::before { content:'+'; }
.removed { background:var(--err-bg); color:var(--err); }
.added { background:var(--ok-bg); color:var(--ok); }
label:has(input:not(:checked)) pre { background:var(--bg); color:var(--text3); }
.results { max-height:28vh; flex:none; color:var(--warn); font-size:12px; }
.results:not(:empty) { padding:12px 24px; border-top:1px solid var(--line); }
.results > * + * { margin-top:9px; }
.check { display:flex; gap:10px; }
.check svg { margin-top:1px; flex:none; }
.check p { white-space:pre-wrap; color:var(--text2); }
.passed { color:var(--ok); }
[role="alert"] { color:var(--err); }
footer { flex-wrap:wrap; justify-content:flex-end; padding:14px 22px; border-top:1px solid var(--line); }
button {
  cursor:pointer;
  padding:10px 15px;
  color:var(--text);
  background:var(--chip);
  border:none;
  border-radius:9px;
  font:550 13px var(--sans);
}
.primary { background:var(--acc); color:var(--on-acc); }
.warning { background:var(--warn); color:var(--bg); }
button:enabled:hover { box-shadow:0 0 0 1px var(--text3); }
button:disabled { opacity:.55; cursor:default; }
:is(button, input, summary):focus-visible { outline:2px solid var(--accent-ink); outline-offset:-2px; }
@media (max-height:560px) {
  header, footer { padding-block:10px; }
  .results { max-height:20vh; }
}
</style>
