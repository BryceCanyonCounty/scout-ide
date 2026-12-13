<script setup lang="ts">
import { computed } from 'vue'
import { activityRevision, type ActivityProof } from '@/core/agent/activityProof'
const props = defineProps<{ proof: ActivityProof; applied: boolean }>()
const stale = computed(
  () => activityRevision() !== (props.applied ? props.proof.candidate : props.proof.source)
)
</script>
<template>
  <section class="activity-evidence" aria-label="Proposed activity checks">
    <header>
      <strong>{{ proof.name }} · {{ proof.resource }}</strong>
      <span v-if="stale">Earlier version · run the checks again</span>
      <span v-else
        >{{ applied ? 'Current draft' : 'Proposed draft' }} ·
        {{ proof.passed ? 'Local checks matched' : 'Needs attention' }}</span
      >
    </header>
    <p>Simulated player and services. Live game untested.</p>
    <div v-for="trial in proof.trials" :key="trial.id" class="trial">
      <strong>{{ trial.title }} · {{ trial.passed ? 'Matched' : 'Check failed' }}</strong>
      <span>{{ trial.summary }}</span>
      <dl v-if="trial.effects?.length">
        <div v-for="effect in trial.effects" :key="effect.label">
          <dt>{{ effect.label }}</dt>
          <dd>{{ effect.value }}</dd>
        </div>
      </dl>
    </div>
    <details>
      <summary>Check details</summary>
      <span>Generated files · {{ proof.candidate }}</span>
      <span v-for="trial in proof.trials" :key="trial.id"
        >{{ trial.title }} · {{ trial.checks }} assertions</span
      >
    </details>
  </section>
</template>
<style scoped>
.activity-evidence {
  display: grid;
  gap: 6px;
  font-size: 12px;
  margin: 10px 0;
  overflow-wrap: anywhere;
  line-height: 1.5;
}
header,
.trial {
  display: grid;
  gap: 2px;
}
.trial {
  padding: 8px 0;
  border-top: 1px solid var(--line);
}
dl,
dd,
p {
  margin: 0;
}
dl > div {
  display: flex;
  justify-content: space-between;
  gap: 6px;
  flex-wrap: wrap;
}
dl {
  margin-top: 3px;
}
dd {
  font-variant-numeric: tabular-nums;
}
summary {
  cursor: pointer;
  font-weight: 600;
}
details > span {
  display: block;
}
span,
dt,
p {
  color: var(--muted);
}
</style>
