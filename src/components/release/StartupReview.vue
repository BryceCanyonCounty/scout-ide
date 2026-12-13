<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { backend, type ReleaseAuditReport, type StartupPlan } from '@/composables/useBackend'

const props = defineProps<{ report: ReleaseAuditReport; dirty?: string[]; changes?: string[] }>()
const preview = ref<StartupPlan | null>(null)
const result = ref('')
const busy = ref(false)
const failure = ref('')
const approved = ref(false)
const normalize = (s: string) => s.replace(/\\/g, '/').toLowerCase()
const isConfig = (s: string) => preview.value && normalize(s) === normalize(preview.value.config_path)
const unsaved = computed(() => props.dirty?.some(isConfig))
let seq = 0
function discard() {
  preview.value = null
  approved.value = false
  failure.value = ''
  result.value = ''
  seq++
}
watch(
  () => props.changes,
  (paths) => {
    if (!busy.value && paths?.some(isConfig)) {
      discard()
      failure.value = 'Server settings changed. Preview startup again.'
    }
  },
  { flush: 'sync' }
)
watch(() => props.report, discard)
async function review(apply = false) {
  if (busy.value || (apply && (!preview.value || !approved.value || unsaved.value))) return
  const token = apply ? preview.value?.token : undefined
  discard()
  const request = seq
  const report = props.report
  busy.value = true
  try {
    const next = await backend.startupPlan(report.target_dir, report.digest, token)
    if (request !== seq) return
    if (apply) {
      result.value =
        next.action === 'add'
          ? 'Added startup lines. The next server start will read them. Preview again to remove them.'
          : 'Removed Scout’s startup lines. This leaves any running session and saved data alone.'
    } else preview.value = next
  } catch (e) {
    if (request === seq) failure.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <section class="startup" aria-label="Test server startup">
    <h4>Test server startup</h4>
    <p>
      For an installed copy under <code>resources</code>. This edits only startup settings. Review migrations
      and dependencies first.
    </p>
    <template v-if="preview">
      <code>{{ preview.config_path }}</code>
      <pre
        :aria-label="preview.action === 'add' ? 'Lines to add' : 'Lines to remove'"
      ><span v-for="line in preview.lines" :key="line">{{ preview.action==='add'?'+':'−' }} {{ line }}</span></pre>
      <p v-if="preview.includes_other_files">
        Other configuration files are loaded. Check them for existing startup rules.
      </p>
      <p v-if="preview.action === 'add' && preview.absent_dependencies.length">
        Check startup order for {{ preview.absent_dependencies.join(', ') }}. No individual start lines found in
        this file.
      </p>
      <p v-if="unsaved" role="alert">Save or close your server.cfg changes before continuing.</p>
      <label
        ><input v-model="approved" type="checkbox" />I’ve checked the path and startup order on my private test
        server.</label
      >
      <button :disabled="!approved || unsaved || busy" type="button" @click="review(true)">
        {{ preview.action === 'add' ? 'Enable on next start' : 'Remove startup lines' }}
      </button>
      <button type="button" @click="discard">Cancel</button>
    </template>
    <button v-else :disabled="busy" type="button" @click="review()">
      {{ busy ? 'Checking…' : 'Preview server.cfg change' }}
    </button>
    <p v-if="failure" role="alert">{{ failure }}</p>
    <p v-if="result" role="status">{{ result }}</p>
  </section>
</template>
<style scoped>
.startup {
  border: 1px solid var(--border);
  padding: 14px;
  border-radius: 8px;
  font-size: 13px;
  line-height: 1.55;
  overflow-wrap: anywhere;
}
h4 {
  margin: 0;
}
p {
  margin: 5px 0 10px;
}
pre {
  padding: 10px;
  background: var(--bg-0);
  overflow: auto;
}
pre span,
label {
  display: block;
}
label {
  margin-bottom: 10px;
}
input {
  vertical-align: middle;
  margin: 0 8px 0 0;
}
button {
  padding: 6px 10px;
  color: var(--text-1);
  background: var(--bg-2);
  border: 1px solid var(--border);
  border-radius: 5px;
  margin-right: 6px;
  cursor: pointer;
}
button:disabled {
  opacity: 0.6;
  cursor: default;
}
button:enabled:hover {
  border-color: var(--accent);
}
p[role='alert'] {
  color: var(--warning, var(--text-1));
}
</style>
