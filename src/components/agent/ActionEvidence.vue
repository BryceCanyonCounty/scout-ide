<script setup lang="ts">
import type { Proof } from '@/core/agent/quote'
defineProps<{ proof: Proof; stale?: boolean }>()
</script>
<template>
  <section class="proof" aria-label="Recorded simulation results">
    <strong>{{ proof.title }}</strong>
    <span>{{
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
  font-size: 12px;
  display: grid;
  gap: 6px;
  margin-block: 8px;
  overflow-wrap: anywhere;
  color: var(--text);
  line-height: 1.45;
}
.proof table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
  font: inherit;
}
.proof th,
.proof td {
  padding: 5px;
  text-align: left;
  vertical-align: top;
  border-bottom: 1px solid var(--border);
}
.proof th {
  width: 29%;
  font-weight: 550;
}
.proof td:last-child {
  width: 66px;
}
.proof .bad {
  color: var(--acc);
}
.proof small,
.proof caption {
  white-space: pre-line;
  text-align: left;
  font-size: 11px;
  color: var(--muted);
}
</style>
