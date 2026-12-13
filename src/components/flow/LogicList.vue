<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { changesAccounts } from './accountTrial'
import { flowNodes, flowEdges, flowStudioState, type FlowNode, type FlowEdge } from './flowModel'
import { allowConnection, pinType, runBranch, type BranchFailure } from './branchTest'
import { backend, isTauriRuntime } from '@/composables/useBackend'
import { revision } from '@/core/studio/literals'
import { mapFeatures } from '@/components/map/mapStudioModel'
import { createFlowNode } from './flowModel'
import { parseTemplate, exportTemplate } from './packs'
import { planGraph } from './graph'
import type { SourcedFlowNode } from './luaFlowImport'
const props = defineProps<{ resource: string; describe: (n: FlowNode) => string }>()
const emit = defineEmits<{
  history: []
  edit: [n: FlowNode]
  source: [n: SourcedFlowNode, stop: boolean]
  remove: [id: string]
}>()
const lanes = ['client', 'server'] as const
const trigger = ref('')
const pick = ref('')
const message = ref('')
const library = ref<string[]>([])
const key = 'scout:workshop:actions:1'
try {
  const items = JSON.parse(localStorage.getItem(key) || '[]')
  if (Array.isArray(items)) library.value = items.filter((s) => typeof s === 'string').slice(0, 20)
} catch {
  /* local storage optional */
}
const templates = computed(() =>
  library.value.flatMap((data) => {
    try {
      return [{ data, ...parseTemplate(data) }]
    } catch {
      return []
    }
  })
)
const input = computed(() => ({
  resource: props.resource,
  framework: flowStudioState.framework,
  driver: flowStudioState.dbDriver,
  nodes: flowNodes.value,
  edges: flowEdges.value,
}))
const entries = computed(() => flowNodes.value.filter((n) => n.category === 'trigger' && !('source' in n)))
watch(
  entries,
  (rows) => {
    if (!rows.some((n) => n.id === trigger.value)) trigger.value = rows[0]?.id || ''
  },
  { immediate: true }
)
const rev = computed(() => revision(JSON.stringify([input.value, trigger.value])))
const seen = ref<string[]>([])
const interrupted = ref('')
const chain = computed(() =>
  planGraph(flowNodes.value, flowEdges.value, flowStudioState.framework).chains.find(
    (c) => c.nodes[0]?.id === trigger.value
  )
)
const hasAccount = computed(() => chain.value?.nodes.some(changesAccounts))
const hasRead = computed(() => chain.value?.nodes.some((n) => n.kind === 'db_select'))
const hasWrite = computed(() => chain.value?.nodes.some((n) => ['db_insert', 'db_update'].includes(n.kind)))
const running = ref(false)
watch(rev, () => {
  message.value = ''
  seen.value = []
  interrupted.value = ''
})
const wires = (n: FlowNode) => flowEdges.value.filter((e) => e.from === n.id)
const compatible = (n: FlowNode) =>
  flowNodes.value.filter((t) => allowConnection(n, t) && !wires(n).some((e) => e.to === t.id))
const names = computed(() => [
  ...new Set(mapFeatures.value.flatMap((p) => Object.values(p.events ?? {})).filter(Boolean)),
])
function connect(n: FlowNode, event: Event) {
  const field = event.target as HTMLSelectElement
  const target = compatible(n).find((t) => t.id === field.value)
  field.value = ''
  if (!target) return
  emit('history')
  flowEdges.value.push({ id: crypto.randomUUID(), from: n.id, to: target.id })
}
function swap(n: FlowNode) {
  emit('history')
  const [a, b] = wires(n)
  a.branch = a.branch === 'empty' ? 'rows' : 'empty'
  b.branch = a.branch === 'rows' ? 'empty' : 'rows'
}
function condition(n: FlowNode, e: FlowEdge, i: number) {
  return n.kind === 'if_rows'
    ? (e.branch || (!i ? 'rows' : 'empty')) === 'rows'
      ? 'Rows found'
      : 'Empty'
    : 'Next'
}
function store(data: string[]) {
  library.value = data
  try {
    localStorage.setItem(key, JSON.stringify(data))
  } catch {
    message.value = 'Available during this session only.'
  }
}
function save() {
  try {
    const { nodes, edges, framework, driver } = input.value
    const chain = planGraph(nodes, edges, framework).chains.find((c) => c.nodes[0]?.id === trigger.value)
    if (!chain) return
    const text = exportTemplate(
      props.describe(chain.nodes[0]).slice(0, 100),
      chain.nodes,
      chain.edges,
      framework,
      driver
    )
    store([text, ...library.value.filter((s) => s !== text)].slice(0, 20))
    message.value = 'Saved a reusable action on this computer.'
  } catch (e) {
    message.value = String(e)
  }
}
function reuse() {
  const tpl = templates.value.find((t) => t.data === pick.value)
  if (!tpl) return
  const ids = new Map(tpl.nodes.map((n) => [n.id, crypto.randomUUID()]))
  const x = Math.min(...tpl.nodes.map((n) => n.x))
  const y = Math.max(0, ...flowNodes.value.map((n) => n.y)) + 160
  emit('history')
  for (const node of tpl.nodes) {
    const n = createFlowNode(node.kind, node.x - x + 50, node.y + y)
    n.id = ids.get(node.id)!
    n.config = { ...node.config }
    flowNodes.value.push(n)
  }
  for (const edge of tpl.edges)
    flowEdges.value.push({ ...edge, id: crypto.randomUUID(), from: ids.get(edge.from)!, to: ids.get(edge.to)! })
  pick.value = ''
}
async function test(rows: boolean, failure?: BranchFailure) {
  if (!isTauriRuntime()) {
    message.value = 'Open Scout Desktop to execute Lua branches.'
    return
  }
  const start = rev.value
  running.value = true
  seen.value = []
  interrupted.value = ''
  message.value = ''
  try {
    const trace = await runBranch(
      JSON.parse(JSON.stringify(input.value)),
      trigger.value,
      rows,
      backend.simulateResource,
      failure
    )
    if (start !== rev.value) return
    seen.value = trace.seen
    interrupted.value = trace.failed || ''
    const halted = flowNodes.value.find((n) => n.id === trace.failed)
    const what =
      failure === 'approval'
        ? 'The server declined the request before any steps ran.'
        : halted
          ? 'Stopped at ' +
            props.describe(halted) +
            ' after a simulated ' +
            failure +
            ' failure. No success reply.'
          : 'Observed ' +
            trace.seen.length +
            ' steps' +
            (hasRead.value ? (trace.rows ? ' with one matching row.' : ' with no rows.') : '.')
    const effects = trace.effects.length
      ? ' Account changes · ' +
        trace.effects.join(', ') +
        (halted ? '. Earlier changes still took effect.' : '.')
      : hasAccount.value
        ? ' The wallet and bag were unchanged.'
        : ''
    message.value = what + effects + ' Simulated locally. No live records changed.'
  } catch (e) {
    if (start === rev.value) message.value = String(e)
  } finally {
    running.value = false
  }
}
function removeSelection() {
  store(library.value.filter((s) => s !== pick.value))
  pick.value = ''
}
</script>
<template>
  <section class="logic-list" aria-label="Logic steps by side">
    <div class="controls">
      <select v-model="trigger" aria-label="Action to test">
        <option v-for="n in entries" :key="n.id" :value="n.id">{{ describe(n) }}</option>
      </select>
      <button :disabled="!trigger || running" @click="test(true)">
        {{ hasRead ? 'Test with rows' : hasAccount ? 'Test with approval' : 'Test action' }}
      </button>
      <button v-if="hasRead" :disabled="!trigger || running" @click="test(false)">Test empty</button>
      <button v-if="hasAccount" :disabled="running" @click="test(true, 'approval')">Test denied</button>
      <button v-if="hasAccount" :disabled="running" @click="test(true, 'account')">Test failed transfer</button>
      <button v-if="hasRead" :disabled="running" @click="test(true, 'read')">Test failed read</button>
      <button v-if="hasWrite" :disabled="running" @click="test(true, 'write')">Test failed write</button>
      <button :disabled="!trigger" @click="save">Save reusable action</button>
      <template v-if="templates.length">
        <select v-model="pick" aria-label="Reusable actions">
          <option value="">Choose an action</option>
          <option v-for="t in templates" :key="t.data" :value="t.data">
            {{ t.label }} · {{ t.framework }}
          </option>
        </select>
        <button :disabled="!pick" @click="reuse">Add a copy</button>
        <button :disabled="!pick" @click="removeSelection">Forget</button>
      </template>
    </div>
    <p v-if="hasAccount">
      Uses a simulated player with enough funds and items. Successful runs use a test approval. A real server
      needs its own eligibility check.
    </p>
    <p v-if="names.length">Map events available · {{ names.join(', ') }}</p>
    <p role="status">{{ running ? 'Running the Lua action…' : message }}</p>
    <div class="lanes">
      <div v-for="side in lanes" :key="side">
        <h3>{{ side === 'client' ? 'Player · RedM' : 'Server · FXServer' }}</h3>
        <article
          v-for="n in flowNodes.filter((n) => n.side === side)"
          :key="n.id"
          :class="{ seen: seen.includes(n.id), interrupted: interrupted === n.id }"
        >
          <small
            >{{ pinType(n) }} {{ seen.includes(n.id) ? ' · Observed #' + (1 + seen.indexOf(n.id)) : '' }}</small
          >
          <strong>{{ describe(n) }}</strong>
          <span v-if="interrupted === n.id">Stopped here · simulated failure</span>
          <div class="controls">
            <button @click="emit('edit', n)">Edit</button>
            <button @click="emit('source', n, false)">Source</button>
            <button @click="emit('source', n, true)">Toggle breakpoint</button>
          </div>
          <template v-if="!('source' in n)">
            <p v-for="(wire, i) in wires(n)" :key="wire.id">
              {{ condition(n, wire, i) }} → {{ flowNodes.find((t) => t.id === wire.to)?.title }}
              <button @click="emit('remove', wire.id)">Disconnect</button>
            </p>
            <button v-if="n.kind === 'if_rows' && wires(n).length === 2" @click="swap(n)">Swap outcomes</button>
            <select v-if="compatible(n).length" :aria-label="'Connect ' + n.title" @change="connect(n, $event)">
              <option value="">Connect to…</option>
              <option v-for="t in compatible(n)" :key="t.id" :value="t.id">{{ describe(t) }}</option>
            </select>
          </template>
        </article>
      </div>
    </div>
  </section>
</template>
<style scoped>
.logic-list {
  padding: 16px;
  overflow: auto;
  color: var(--text);
  font-size: 13px;
  line-height: 1.5;
  min-width: 0;
  width: 100%;
}
.logic-list .controls {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}
.logic-list .lanes {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(320px, 100%), 1fr));
  gap: 18px;
}
.logic-list article {
  display: grid;
  gap: 7px;
  background: var(--surface);
  border: 1px solid var(--line);
  border-radius: 6px;
  padding: 12px;
  margin-top: 8px;
  overflow-wrap: anywhere;
  min-width: 0;
}
.logic-list article.seen {
  border-color: var(--ok);
  background: var(--ok-bg);
}
.logic-list select,
.logic-list button {
  max-width: 100%;
  min-width: 0;
  padding: 6px 9px;
  border-radius: 5px;
  color: var(--text);
  background: var(--chip);
  border: 1px solid var(--line2);
  font: inherit;
  cursor: pointer;
}
.logic-list article.interrupted {
  border-color: var(--warn);
}
.logic-list :focus-visible {
  outline: 2px solid var(--acc);
}
.logic-list button:disabled {
  opacity: 0.65;
  cursor: default;
}
.logic-list p,
.logic-list small {
  font-size: 12px;
  color: var(--text2);
}
</style>
