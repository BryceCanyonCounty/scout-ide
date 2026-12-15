<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { backend, friendlyError, isTauriRuntime } from '@/composables/useBackend'
import { trainingExample, type TeachingTurn } from '@/core/agent/trainingExample'
const props = defineProps<{ item: TeachingTurn; question: string; undone: boolean }>()
const open = ref(false)
const approved = ref(false)
const includeText = ref(false)
const correction = ref('')
const assessment = ref('unknown')
const status = ref('')
const busy = ref(false)
const body = computed(() =>
  JSON.stringify(
    trainingExample(
      props.question,
      props.item,
      includeText.value,
      assessment.value,
      correction.value,
      props.undone
    ),
    null,
    2
  )
)
watch(body, () => {
  approved.value = false
  status.value = ''
})
async function save() {
  if (busy.value || !approved.value) return
  busy.value = true
  const snapshot = body.value
  try {
    const path = await backend.pickSavePath('scout-example-' + Date.now() + '.json')
    if (!path || !approved.value || snapshot !== body.value) return
    if (!path.toLowerCase().endsWith('.json')) throw Error('Choose a new .json file.')
    await backend.createFile(path, snapshot + '\n')
    status.value = 'Saved locally. Nothing was uploaded or added to training.'
  } catch (e) {
    status.value = friendlyError(e)
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <details v-if="isTauriRuntime()" class="example" @toggle="open = ($event.target as HTMLDetailsElement).open">
    <summary>Review a local example</summary>
    <template v-if="open">
      <p>
        Save a single turn for offline evaluation. Nothing is sent to a service. Other turns, file contents from
        reads and game logs are excluded.
      </p>
      <label
        >Did this solve the task?
        <select v-model="assessment">
          <option value="unknown">Unsure</option>
          <option value="correct">Yes</option>
          <option value="partial">Partly</option>
          <option value="incorrect">No</option>
        </select>
      </label>
      <label
        ><input type="checkbox" v-model="includeText" />Include text, edit excerpts, tool summaries and
        simulation output after automatic redaction</label
      >
      <template v-if="includeText">
        <p>Redaction can miss names, custom code or credentials. Turn this off if anything private remains.</p>
        <label
          >Correction or preferred answer <textarea v-model="correction" maxlength="2400"></textarea>
        </label>
      </template>
      <pre tabindex="0" aria-label="Exact local JSON preview">{{ body }}</pre>
      <label
        ><input type="checkbox" v-model="approved" />I reviewed the example and want to save it locally.</label
      >
      <button type="button" :disabled="!approved || busy" @click="save">Save local JSON…</button>
      <p role="status">{{ status }}</p>
    </template>
  </details>
</template>
<style scoped>
.example { font:400 12px/1.5 var(--sans); color:var(--text2); }
summary { padding:7px 0; cursor:pointer; color:var(--text3); }
summary:hover { color:var(--text); }
label { display:block; margin:12px 0; }
label:has(input) { display:flex; gap:8px; align-items:flex-start; cursor:pointer; }
input { flex:none; accent-color:var(--acc); margin:3px 0 0; }
p { margin:4px 0; color:var(--text3); }
textarea, select, button, pre {
  display:block;
  width:100%;
  margin-top:6px;
  padding:8px;
  color:var(--text);
  background:var(--surface);
  border:1px solid var(--line2);
  border-radius:8px;
  font:inherit;
}
textarea { resize:vertical; min-height:72px; }
select, button { cursor:pointer; }
button { font-weight:550; background:var(--chip); }
button:enabled:hover { border-color:var(--accent-ink); }
button:disabled { opacity:.5; cursor:default; }
pre {
  white-space:pre-wrap;
  user-select:text;
  max-height:220px;
  overflow:auto;
  background:var(--code);
  font:11px/1.55 var(--mono);
}
:focus-visible { outline:2px solid var(--accent-ink); outline-offset:1px; }
</style>
