<script setup lang="ts">
import { stageSource, anchors as links } from '@/core/studio/activityPath'
import { computed, ref, watch } from 'vue'
import {
  activityTrace,
  traceAdvice,
  replayRows,
  clearReplays,
  replaySelection,
  type ActivityTrace,
} from '@/core/studio/liveTrace'
import {
  assembledFiles,
  compiledActivity,
  resourceName,
  resourceIsExisting,
  resourcePath,
} from '@/composables/useResourceProject'
const emit = defineEmits<{ jump: [target: { filePath: string; line: number }]; ask: [] }>()
const filter = ref('')
const requested = computed({
  get: () => (replaySelection.value?.resource === resourceName.value ? replaySelection.value.requestId : ''),
  set: (requestId: string) => {
    replaySelection.value = requestId ? { resource: resourceName.value, requestId } : null
  },
})
const choices = computed(() => [
  ...new Set(
    activityTrace.value
      .filter((r) => r.resource === resourceName.value)
      .map((r) => r.requestId)
      .reverse()
  ),
])
const rows = computed(() => replayRows(resourceName.value))
const visible = computed(() =>
  rows.value.filter((r) =>
    [r.side, r.stage, r.code].join(' ').toLowerCase().includes(filter.value.toLowerCase())
  )
)
const revision = computed(() => compiledActivity.value?.revision)
watch(resourcePath, () => {
  filter.value = ''
  replaySelection.value = null
})
const advice = computed(() => traceAdvice(rows.value))
function source(row: ActivityTrace) {
  if (row.revision !== revision.value || !resourcePath.value || !links[row.stage]) return
  const target = stageSource(row.stage, assembledFiles.value, row.side)
  if (!target) return
  const { line } = target
  const rel = resourceIsExisting.value ? 'scout/' + row.side + '.lua' : row.side + '/main.lua'
  emit('jump', { filePath: resourcePath.value + '/' + rel, line })
}
</script>
<template>
  <section aria-label="Live action replay">
    <div class="section-heading">
      <h3>Why didn’t this work?</h3>
      <span class="scope">Live action replay</span>
    </div>
    <p v-if="requested && !rows.length" role="status">
      This replay is no longer in the log. Choose a different action.
    </p>
    <p v-else role="status">{{ advice }}</p>
    <details :open="!choices.length">
      <summary>Connect a private test server</summary>
      <ol>
        <li>Save the resource. Start the private server with the updated Live Reload companion.</li>
        <li>Choose Inspect, then Live Debug. Enable debugging for this server.</li>
        <li>Connect through RedM. Try the activity and return here to review the request.</li>
      </ol>
    </details>
    <template v-if="choices.length">
      <label
        >Action<select v-model="requested">
          <option value="">Latest action</option>
          <option v-for="id in choices" :key="id">{{ id }}</option>
        </select></label
      >
      <p v-if="rows.some((r) => r.revision !== revision)" class="issue">
        This action includes a different revision. Save, reload and try again before comparing.
      </p>
      <label>Filter events<input v-model="filter" placeholder="Stage, result or side" /></label>
      <p v-if="!visible.length && rows.length" role="status">No events match this filter.</p>
      <ol class="events">
        <li v-for="r in visible" :key="r.seq">
          <button
            type="button"
            :disabled="!resourcePath || r.revision !== revision || !links[r.stage]"
            @click="source(r)"
          >
            {{ r.side }} · {{ r.stage }} · {{ r.code }}
          </button>
          <small>{{ r.time }} · {{ r.revision }}</small>
        </li>
      </ol>
      <p>Client events are observations from a test player. Confirm payments in the server journal.</p>
      <div class="activity-actions">
        <button type="button" :disabled="!rows.length" @click="emit('ask')">
          Ask Scout about this activity
        </button>
        <button type="button" @click="clearReplays(resourceName)">Clear this script’s replays</button>
      </div>
    </template>
  </section>
</template>
<style scoped>
ol {
  padding-left: 20px;
  color: var(--text2);
}
.events {
  padding: 0;
  list-style: none;
  max-height: 320px;
  overflow: auto;
}
.events li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 5px;
  padding: 5px;
}
.events small {
  font-size: 12px;
  color: var(--muted);
}
</style>
