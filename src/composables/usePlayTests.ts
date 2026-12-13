import { computed, ref, shallowRef, watch } from 'vue'
import {
  activityInput,
  activeProduct,
  assembledFiles,
  compiledActivity,
  resourcePath,
} from './useResourceProject'
import { backend, friendlyError, isTauriRuntime } from './useBackend'
import { playActivity } from '@/core/studio/activityTests'
import { availableTests, subjectFor, type PlayResult } from '@/core/studio/play'
import { type CaseId, type InteractionInput, type Product } from '@/core/studio/interaction'
import { revision } from '@/core/studio/literals'

const playRequest = ref(0)
const results = shallowRef<PlayResult[]>([])
const testing = ref(false)
const problem = ref('')
const signature = computed(() => (compiledActivity.value ? revision(JSON.stringify(assembledFiles.value)) : ''))
let generation = 0
const evidence = ref('')
const visibleResults = computed(() => (signature.value === evidence.value ? results.value : []))
const subject = computed(() => subjectFor(activityInput.value, activeProduct.value))
const latest = computed(() => visibleResults.value.filter((r) => r.product === subject.value?.id))
watch(signature, () => {
  problem.value = ''
})
watch(
  [resourcePath, () => activityInput.value?.design.id],
  ([path, id], [oldPath, oldId]) => {
    // Saving a new draft retains its evidence if Studio wrote the same design.
    if (!oldPath && path && id && oldId === id && evidence.value === signature.value) return
    generation++
    results.value = []
    evidence.value = problem.value = ''
  },
  { flush: 'sync' }
)
const selectedCase = ref<CaseId>('exact')
const tests = computed(() =>
  activityInput.value && subject.value ? availableTests(activityInput.value, subject.value) : []
)
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v))

async function runTests(ids: CaseId[], all = false) {
  if (!activityInput.value || !subject.value || testing.value || !compiledActivity.value) return
  if (!isTauriRuntime()) {
    problem.value = 'Use Scout Desktop to run the exported Lua. The web preview can only show sample replies.'
    return
  }
  const captured = signature.value
  const run = generation
  const input: InteractionInput = copy(activityInput.value)
  const snapshot = { ...compiledActivity.value, ...assembledFiles.value }
  if (snapshot.errors.length) {
    problem.value = snapshot.errors.join(' ')
    return
  }
  const products: Product[] =
    all && input.design.products.length ? input.design.products : [copy(subject.value)]
  const plans = products.flatMap((p) =>
    availableTests(input, p)
      .filter(([id]) => ids.includes(id))
      .map(([id]) => ({ p, id }))
  )
  if (!plans.length) return
  testing.value = true
  problem.value = ''
  const complete = visibleResults.value.filter(
    (r) => !plans.some((plan) => plan.id === r.id && plan.p.id === r.product)
  )
  results.value = complete
  evidence.value = captured
  try {
    for (const { p, id } of plans) {
      const report = await playActivity(input, p, id, backend.simulateResource, snapshot)
      if (generation !== run || signature.value !== captured) break
      results.value = [...results.value, report]
    }
  } catch (err) {
    if (generation === run && signature.value === captured) problem.value = friendlyError(err)
  } finally {
    testing.value = false
  }
}

export function usePlayTests() {
  return {
    playRequest,
    subject,
    tests,
    testing,
    runTests,
    problem,
    latest,
    selectedCase,
    visibleResults,
    stale: computed(() => !!results.value.length && evidence.value !== signature.value),
  }
}
