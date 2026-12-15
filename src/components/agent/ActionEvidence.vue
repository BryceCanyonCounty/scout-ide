<script setup lang="ts">
import { CircleCheck, AlertTriangle } from 'lucide-vue-next'
import type { Proof } from '@/core/agent/quote'
defineProps<{ proof: Proof; stale?: boolean }>()
</script>
<template>
  <section class="proof" aria-label="Recorded simulation results">
    <strong>{{ proof.title }}</strong>
    <span :class="{ attention: stale || !proof.verified }">
      <AlertTriangle v-if="stale || !proof.verified" :size="15" /><CircleCheck v-else :size="15" />
      {{
      stale
        ? 'Previous revision · rerun before relying on it'
        : proof.verified
          ? 'Simulation matched the requested change'
          : 'Simulation needs attention'
    }}</span>
    <table>
      <caption>
        Proposed revision
        {{
          proof.revision
        }}
      </caption>
      <tbody>
        <tr v-for="row in proof.results" :key="row.label">
          <th scope="row">{{ row.label }}</th>
          <td>{{ row.observed }}</td>
          <td :class="{ bad: !row.passed }">{{ row.passed ? 'Matched' : 'Check' }}</td>
        </tr>
      </tbody>
    </table>
    <small>{{ proof.detail }}</small>
  </section>
</template>
<style scoped>
.proof {
  container-type:inline-size;
  display:grid;
  grid-template-columns:minmax(0,1fr);
  gap:7px;
  margin:4px 0 16px;
  color:var(--text);
  font:400 12px/1.5 var(--sans);
  overflow-wrap:anywhere;
}
strong { font-size:14px; font-weight:600; }
span { display:flex; gap:6px; align-items:flex-start; font-weight:500; color:var(--ok); }
svg { margin-top:2px; flex:none; }
table { width:100%; border-collapse:collapse; table-layout:fixed; font:inherit; }
th, td { padding:8px 4px; text-align:left; vertical-align:top; border-bottom:1px solid var(--line); }
th { width:28%; font-weight:550; padding-left:0; }
td { color:var(--text2); }
td:last-child { width:70px; color:var(--ok); text-align:right; font-weight:500; }
td.bad, .attention { color:var(--warn); }
small, caption { white-space:pre-line; text-align:left; font-size:11.5px; color:var(--text3); }
caption { padding-bottom:6px; border-bottom:1px solid var(--line); }
@container (max-width:400px) {
  table, caption, tbody { display:block; }
  tr { display:grid; grid-template-columns:minmax(0,1fr) auto; gap:4px 8px; padding:9px 0; border-bottom:1px solid var(--line); }
  th, td, td:last-child { border:0; width:auto; padding:0; }
  td:first-of-type { grid-column:1 / -1; grid-row:2; color:var(--text3); }
}
</style>
