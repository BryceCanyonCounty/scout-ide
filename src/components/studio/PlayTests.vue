<script setup lang="ts">
import { studioSuites } from '@/core/studio/extensions'
import { computed, watch } from 'vue'
import { Play, CheckCircle2, AlertCircle, Bookmark } from 'lucide-vue-next'
import { usePlayTests } from '@/composables/usePlayTests'
import { selectedProductId, interaction, framework, compiledActivity } from '@/composables/useResourceProject'
import { cases, type CaseId } from '@/core/studio/interaction'
defineProps<{ developer: boolean }>()
const emit = defineEmits<{ ask: [] }>()
const { subject, tests, testing, runTests, problem, latest, selectedCase, visibleResults, stale } =
  usePlayTests()
const suites = computed(() =>
  studioSuites.value.filter((s) => s.tests.every((id) => tests.value.some(([i]) => i === id)))
)
const pinned = computed(
  () => (interaction.value?.tests.filter((id) => tests.value.some(([t]) => id === t)) as CaseId[]) ?? []
)
watch(
  tests,
  (t) => {
    if (t.length && !t.some(([id]) => id === selectedCase.value)) selectedCase.value = t[0][0]
  },
  { immediate: true }
)
function toggle() {
  const d = interaction.value
  if (!d) return
  d.tests = d.tests.includes(selectedCase.value)
    ? d.tests.filter((id) => id !== selectedCase.value)
    : [...d.tests, selectedCase.value]
}
const report = computed(() => latest.value.find((r) => r.id === selectedCase.value))
const displayStep = (value: unknown) => {
  const e = value as { stage: string; code: string }
  return e.stage + ' · ' + e.code
}
const messages: Record<string, string> = {
  above: 'One dollar extra. The player should have one dollar left.',
  role: 'The job does not match. No payment should be made.',
  queue:
    'Interrupt a receipt update, retry the write, then repeat the original request. Expect one charge and one grant.',
  enter: 'Approach the location. Check the message appears once.',
  outside: 'Stay beyond the boundary. Expect no notice.',
  talk: 'Open the menu and check the selected answer.',
  pickup: 'Pick up a parcel and repeat the delivery. Expect one reward.',
  reconnect: 'Reconnect after pickup. Check progress and complete the delivery once.',
  make: 'Use the required ingredients. Expect one finished batch.',
  materials: 'Start one unit short. Preserve the remaining supplies.',
  restore: 'Reject the finished item. Expect ingredients and payment back.',
  lease: 'Start a rental. Reconnect and verify the remaining time and one payment.',
  expire: 'Reconnect after the end time. Do not restore the rental.',
  offer: 'Quote the selected item on a mock Feather service. Check that one payment request follows.',
  changed: 'Change the quote by one minor currency unit. Expect no payment request.',
  setup: 'Leave a shop or offer ID blank. Check that payment is blocked.',
  exact: 'The buyer has exactly the listed price. Expect one charge, one grant and a receipt.',
  low: 'The buyer is one dollar short. Expect no charge or item.',
  full: 'Inventory rejects the item before payment. Expect the same balance.',
  sold: 'The last unit has already gone. Keep the wallet and bag unchanged.',
  invalid: 'Request an item outside the catalog. The server should refuse it.',
  far: 'Order from beyond the counter. The player should have to move closer.',
  closed: 'Try the counter outside opening hours. The shop should decline the order.',
  storage: 'Interrupt the initial receipt write. The payment should stop before any charge.',
  forged: 'Send a different price, quantity and item. Only the server catalog should determine the order.',
  grant: 'The bag accepted the check but rejected the item. Expect a refund.',
  throw: 'The inventory service stops before granting. Confirm the refund.',
  receipt: 'The purchase succeeds but writing the final receipt fails. Keep the pending receipt for retry.',
  recovery: 'The grant and refund fail. Keep the order number and block further payment.',
  disconnect: 'The character disconnects during payment. Keep the record for reconciliation.',
  two: 'Two deliberate orders have separate IDs and two effects.',
  duplicate: 'The same purchase is sent twice. Expect one charge and one grant.',
  retry: 'Start a fresh server simulation with the saved wallet and journal. Retry the original purchase.',
}
function runSuite(ids: CaseId[]) {
  if (!ids.length) return
  selectedCase.value = ids[0]
  void runTests(ids)
}

function showResult(product: string, id: CaseId) {
  selectedProductId.value = product
  selectedCase.value = id
}
</script>
<template>
  <section class="play-tools" aria-label="Play tests">
    <div class="section-heading">
      <h3>{{ interaction?.recipe === 'shop' ? 'Try a purchase' : 'Play tests' }}</h3>
      <span class="scope">Local simulation</span>
    </div>
    <p v-if="framework === 'feather'">
      Use a private server with matching Feather Shops offers. The external checkout requires installed
      services.
    </p>
    <p v-if="!tests.length">Add a choice to run this test.</p>
    <template v-else>
      <div class="fields">
        <label v-if="interaction?.products.length"
          >Choice<select v-model="selectedProductId">
            <option v-for="p in interaction?.products" :key="p.id" :value="p.id">
              {{ p.label }}{{ interaction.recipe === 'dialogue' ? '' : ' · $' + p.price }}
            </option>
          </select></label
        >
        <label
          >Situation<select v-model="selectedCase">
            <option v-for="[id, label] in tests" :key="id" :value="id">{{ label }}</option>
          </select></label
        >
      </div>
      <p>{{ messages[selectedCase] || 'Confirm the server response, balance, inventory and receipt.' }}</p>
      <div class="activity-actions">
        <button type="button" class="primary" :disabled="testing" @click="runTests([selectedCase])">
          <Play :size="14" />{{ testing ? 'Testing…' : 'Run test' }}
        </button>
        <button type="button" :aria-pressed="pinned.includes(selectedCase)" @click="toggle">
          <Bookmark :size="14" />{{ pinned.includes(selectedCase) ? 'Saved case' : 'Save case' }}
        </button>
        <button
          v-for="s in suites"
          :key="s.ref"
          type="button"
          :disabled="testing"
          :title="s.owner + ' · ' + s.tests.join(', ')"
          @click="runSuite(s.tests)"
        >
          {{ s.label }} · {{ s.tests.length }} tests
        </button>
        <button type="button" :disabled="testing || !pinned.length" @click="runTests(pinned, true)">
          Run saved for all
        </button>
      </div>
      <p>Uses the exported Lua with a simulated player, inventory and storage. Live gameplay untested.</p>
      <p v-if="stale" role="status">The design changed. Run the test again.</p>
      <p v-if="problem" class="issue" role="alert">{{ problem }}</p>
      <article v-if="report" class="play-report" aria-live="polite">
        <h4>
          <component :is="report.passed ? CheckCircle2 : AlertCircle" :size="16" />
          {{ report.passed ? 'Expected result observed' : 'Unexpected result' }} · {{ subject?.label }}
        </h4>
        <p>{{ report.summary }}</p>
        <dl v-if="report.effects?.length" class="effects">
          <div v-for="effect in report.effects" :key="effect.label">
            <dt>{{ effect.label }}</dt>
            <dd>{{ effect.value }}</dd>
          </div>
        </dl>
        <button type="button" @click="emit('ask')">Ask Scout why</button>
        <details :open="developer">
          <summary>Observed checks</summary>
          <p v-if="compiledActivity">Design revision <code>{{ compiledActivity.revision }}</code></p>
          <div class="stages">
            <span
              v-for="(event, i) in report.result.evidence?.observations.filter(
                (o) => o.kind === 'local' && o.name.endsWith(':scout:trace')
              )"
              :key="i"
            >
              {{ displayStep(event.args[0]) }}
            </span>
          </div>
          <code v-for="(c, i) in report.result.evidence?.checks" :key="i"
            >{{ c.passed ? 'Pass' : 'Failed' }} · {{ c.action }} · {{ c.expected }} · {{ c.observed }}</code
          >
        </details>
      </article>
      <details v-if="visibleResults.length > 1">
        <summary>
          {{ visibleResults.filter((r) => r.passed).length }} of {{ visibleResults.length }} local cases matched
        </summary>
        <button
          v-for="r in visibleResults"
          :key="r.product + r.id"
          type="button"
          @click="showResult(r.product, r.id)"
        >
          {{ r.passed ? 'Pass' : 'Failed' }} ·
          {{ interaction?.products.find((p) => p.id === r.product)?.label }} ·
          {{ cases.find((c) => c[0] === r.id)?.[1] }}
        </button>
      </details>
    </template>
  </section>
</template>
