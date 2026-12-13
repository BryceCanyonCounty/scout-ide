<script setup lang="ts">
import { computed } from 'vue'
import { CheckCircle2, Play } from 'lucide-vue-next'
import { usePlayTests } from '@/composables/usePlayTests'
import { framework } from '@/composables/useResourceProject'
import { isTauriRuntime } from '@/composables/useBackend'

const emit = defineEmits<{ save: []; details: [] }>()
const { tests, testing, latest, runTests, subject, problem, stale, selectedCase } = usePlayTests()
const desktop = isTauriRuntime()
const checks = computed(() => {
  const price = subject.value?.price
  if (!price || !Number.isFinite(price) || !tests.value.some(([id]) => id === 'exact')) return []
  return (['exact', 'low'] as const).map((id, i) => ({
    id,
    title: i ? 'Try $1 short' : 'Try a purchase',
    cash: price - i,
    report: latest.value.find((row) => row.id === id),
  }))
})
const complete = computed(() => checks.value.length === 2 && checks.value.every((c) => c.report?.passed))

function check(id: 'exact' | 'low') {
  if (!desktop || testing.value) return
  selectedCase.value = id
  void runTests([id])
}
</script>

<template>
  <section class="guide" aria-label="First sale">
    <h3>Test your counter<span v-if="subject"> · {{ subject.label }} · ${{ subject.price }}</span></h3>
    <p v-if="!checks.length">Choose an item with a price and stock to test a purchase.</p>
    <template v-else>
      <p v-if="!desktop">
        The web preview shows sample replies. Open Scout Desktop to test the shop’s Lua with a simulated buyer.
      </p>
      <p v-else>
        Each test runs your Lua with a fresh simulated buyer. No live money or items change hands.
        <template v-if="framework === 'standalone'">
          In game, Standalone uses this shop’s own wallet and bag, separate from your server economy.
        </template>
        <template v-else>Check the real wallet and inventory on your private server after saving.</template>
      </p>
      <div class="trials">
        <div v-for="trial in checks" :key="trial.id" class="trial">
          <button
            type="button"
            :class="{ primary: desktop && !complete && trial.id === (!checks[0]?.report?.passed ? 'exact' : 'low') }"
            :disabled="!desktop"
            :aria-disabled="testing || !desktop"
            :aria-describedby="'cash-' + trial.id"
            @click="check(trial.id)"
          >
            <CheckCircle2 v-if="trial.report?.passed" :size="14" aria-hidden="true" />
            <Play v-else :size="14" aria-hidden="true" />
            {{ trial.title }}
          </button>
          <span :id="'cash-' + trial.id">Buyer has ${{ trial.cash }}</span>
          <div class="outcome" role="status" aria-atomic="true">
            <template v-if="testing && selectedCase === trial.id">Testing this buyer…</template>
            <template v-else-if="trial.report">
              <strong>{{ trial.report.passed ? 'Passed' : 'Needs review' }}</strong> · {{ trial.report.summary }}
              <div v-for="effect in trial.report.effects" :key="effect.label">
                {{ effect.label }} <b>{{ effect.value }}</b>
              </div>
            </template>
          </div>
        </div>
      </div>
      <p v-if="problem" class="issue">{{ problem }}</p>
      <p v-else-if="stale" role="status">Your shop changed. Test the new version to check both buyers again.</p>
      <div v-if="complete || checks.some((c) => c.report) || problem" class="activity-actions">
        <button v-if="complete" type="button" class="primary" @click="emit('save')">Review and save</button>
        <button type="button" @click="emit('details')">See all tests</button>
      </div>
    </template>
  </section>
</template>

<style scoped>
.guide { margin: 14px 0; }
.guide h3 span { font-weight: 500; }
.trials {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(250px, 100%), 1fr));
  gap: 12px;
}
.trial {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 10px;
  min-width: 0;
}
.outcome:not(:empty) {
  flex: 1 0 100%;
  font-variant-numeric: tabular-nums;
  color: var(--text2);
}
.outcome strong, .outcome b { color: var(--text); }
.guide .activity-actions { margin-top: 12px; }
</style>
