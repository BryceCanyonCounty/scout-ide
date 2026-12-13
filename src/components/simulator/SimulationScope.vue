<script setup lang="ts">
import type { RunScope, TestAction } from '@/core/studio/simulation'
import { mismatchedEvent } from '@/core/agent/eventRepair'
import ActionTests from './ActionTests.vue'
defineProps<{ scope: RunScope }>()
const emit = defineEmits<{ ask: [repair?: boolean]; run: [action: TestAction] }>()
const when = (ms: number) => new Date(ms).toLocaleTimeString()
</script>
<template>
  <section class="run-scope" aria-label="What ran">
    <header>
      <strong>{{ scope.resource }} · {{ scope.test?.title || scope.action || scope.mode }}</strong>
      <time v-if="scope.at" :datetime="new Date(scope.at).toISOString()">{{ when(scope.at) }}</time>
      <span role="status" :class="{ warning: scope.stale }">{{
        scope.stale ? 'Changed since this run' : 'In-game behavior untested'
      }}</span>
      <button type="button" @click="emit('ask')">Ask Scout why</button>
      <button v-if="mismatchedEvent(scope)" type="button" @click="emit('ask', true)">Review event fix</button>
    </header>
    <p v-if="scope.dirty.length">Used unsaved edits in {{ scope.dirty.join(', ') }}</p>
    <p v-for="warning in scope.warnings" :key="warning" class="warning">{{ warning }}</p>
    <div v-for="side in scope.sides" :key="side.side">
      <p>
        <b>{{ side.side }}</b> · {{ side.loaded.join(' → ') || 'No file finished loading' }}
      </p>
      <p v-if="scope.order[side.side].length !== side.loaded.length">
        Expected {{ scope.order[side.side].join(' → ') }}
      </p>
      <p v-for="check in side.checks" :key="check.action + check.expected">
        {{ check.passed ? 'Passed' : 'Failed' }} · {{ check.action }} · Expected {{ check.expected }} ·
        {{ check.observed }}
      </p>
      <details v-if="scope.action">
        <summary>Observed calls and replies</summary>
        <code v-for="(call, i) in side.observations" :key="i"
          >{{ call.kind }} {{ call.name }} {{ JSON.stringify(call.args) }}</code
        >
      </details>
    </div>
    <ActionTests
      v-if="!scope.stale && (scope.mode === 'resource' || scope.mode === 'scenario') && scope.sides.length"
      :scope="scope"
      @run="emit('run', $event)"
    />
    <details v-if="scope.previous?.length">
      <summary>Earlier runs in this window ({{ scope.previous.length }})</summary>
      <p v-for="(row, i) in scope.previous" :key="i">
        {{ when(row.at) }} · {{ row.summary }} · Rev {{ row.revision }}
        <code v-if="row.detail">{{ row.detail }}</code>
      </p>
    </details>
    <small v-if="scope.sides.length"
      >Framework calls are simulated. Each run starts fresh. Follow a recorded message to test the other side
      separately. No live network delivery. · Rev {{ scope.revision }}</small
    >
  </section>
</template>
<style scoped>
.run-scope {
  padding: 6px 10px 10px;
  border-bottom: 1px solid var(--line);
  font-size: 13px;
  line-height: 1.5;
  overflow-wrap: anywhere;
  color: var(--text);
}
header {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
p {
  margin: 3px 0;
}
b {
  text-transform: capitalize;
}
small,
time,
header span {
  color: var(--muted);
  font-size: 12px;
}
.warning {
  color: var(--warn);
}
button {
  border: 1px solid var(--line);
  border-radius: 5px;
  background: var(--code);
  color: inherit;
  padding: 5px 8px;
  max-width: 100%;
  font: inherit;
}
button,
summary {
  cursor: pointer;
}
button:hover {
  border-color: var(--accent);
}
code {
  display: block;
}
</style>
