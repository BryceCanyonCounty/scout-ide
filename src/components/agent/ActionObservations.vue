<script setup lang="ts">
import { computed } from 'vue'
import type { AgentToolTrace } from '@/composables/useBackend'
import { actionObservations } from '@/core/agent/observations'

const props = defineProps<{ traces: AgentToolTrace[]; revision?: string }>()
const rows = computed(() => actionObservations(props.traces, props.revision))
</script>

<template>
  <section class="observations" aria-label="Recorded action attempts">
    <strong>Local simulation</strong>
    <p>These steps record what happened. Expected results and live gameplay are unchecked.</p>
    <div v-for="(row, i) in rows" :key="i" class="attempt">
      <small v-if="row.scope" :class="{ warn: row.stale }">{{ row.scope }}</small>
      <code>{{ row.request }}</code>
      <span v-if="row.message" :class="{ warn: !row.executed }">{{ row.message }}</span>
      <span v-for="(line, j) in row.lines.slice(0, 3)" :key="j">{{ line }}</span>
      <details v-if="row.lines.length > 3">
        <summary>{{ row.lines.length - 3 }} more recorded outputs</summary>
        <span v-for="(line, j) in row.lines.slice(3)" :key="j">{{ line }}</span>
      </details>
    </div>
  </section>
</template>

<style scoped>
.observations {
  color: var(--text);
  line-height: 1.45;
  font-size: 12px;
  overflow-wrap: anywhere;
  margin-block: 10px;
}
.observations p,
.observations small {
  color: var(--muted);
  margin: 2px 0;
}
.attempt {
  border-block-start: 1px solid var(--border);
  padding-block: 6px;
  display: grid;
  gap: 3px;
}
.attempt small {
  font-size: 11px;
}
.attempt code {
  font-size: 12px;
  white-space: pre-wrap;
}
.attempt span {
  display: block;
  white-space: pre-wrap;
}
.attempt summary {
  cursor: pointer;
}
.attempt .warn {
  color: var(--acc);
}
</style>
