import type { SimResult } from '@/composables/useBackend'
import {
  type FlowNode,
  type FlowEdge,
  type RedmFrameworkTarget,
  type RedmDbDriver,
  compileFlowGraph,
} from './flowModel'
import { changesAccounts, trialAccount, trialEffects, type AccountFailure } from './accountTrial'
import { planGraph } from './graph'
import { actionOutput, type Step, type Scenario } from '@/core/studio/simulation'
export type FlowTest = {
  resource: string
  framework: RedmFrameworkTarget
  driver: RedmDbDriver
  nodes: FlowNode[]
  edges: FlowEdge[]
}
export function pinType(n: FlowNode) {
  if (n.kind === 'if_rows') return 'Rows → found / empty'
  if (n.kind === 'db_select') return 'Character → rows'
  if (n.kind === 'trigger_local') return 'Location ID → request'
  if (n.kind === 'trigger_nui') return 'Button data → request'
  if (n.category === 'trigger') return 'Start → request'
  if (n.side === 'client') return 'Response → player'
  return 'Request → result'
}
export function allowConnection(a: FlowNode, b: FlowNode) {
  if (a === b || 'source' in a || 'source' in b || b.category === 'trigger') return false
  if (b.kind === 'if_rows') return a.kind === 'db_select'
  if (a.kind === 'repeat_action') return b.category === 'action'
  return !(a.category === 'action' && b.side === 'server')
}
const mock = `
function GetPlayerIdentifierByType() return 'license:test' end
local function query()
  if ScoutFail=='read' then return nil end
  return ScoutRows
end
local function write()
  if ScoutFail=='write' then error('Simulated write interruption') end
  return 1
end
MySQL={query={await=query},insert={await=write},update={await=write}}
DB={query=query,insert=write,exec=write}
exports=setmetatable({
    ['feather-sql']={query=query,insert=write,update=write},
    ['feather-core']={RequireSession=function()return {ok=true,value={characterId=1}}end},
    ['vorp_core']={GetCore=function()return {getUser=function()return {getUsedCharacter={charIdentifier=1}}end}end},
    ['rsg-core']={GetCoreObject=function()return {Functions={GetPlayer=function()return {PlayerData={citizenid=1}}end}}end}
},{__index=exports})
`
export type BranchFailure = 'read' | 'write' | AccountFailure
export async function runBranch(
  input: FlowTest,
  trigger: string,
  rows: boolean,
  run: (res: string, scenario: Scenario) => Promise<SimResult>,
  failure?: BranchFailure
) {
  const { resource, framework, driver, nodes, edges } = input
  const graph = planGraph(nodes, edges, framework)
  if (graph.issues.length) throw Error(graph.issues[0].message)
  const chain = graph.chains.find((c) => c.nodes[0]?.id === trigger)
  if (!chain) throw Error('Choose a generated trigger first.')
  const start = chain.nodes[0]
  const hasAccount = chain.nodes.some(changesAccounts)
  if ((failure === 'approval' || failure === 'account') && !hasAccount)
    throw Error('Connect a wallet or inventory step first.')
  const problem = failure === 'approval' || failure === 'account' ? failure : 'database'
  const expected = new Set<string>()
  function plan(withRows: boolean) {
    expected.clear()
    if (failure === 'approval') return 'approval'
    expected.add(start.id)
    for (const node of chain!.nodes.slice(1)) {
      const active = chain!.edges.some((edge) => {
        if (edge.to !== node.id || !expected.has(edge.from)) return false
        const source = chain!.nodes.find((n) => n.id === edge.from)
        if (source?.kind !== 'if_rows') return true
        const branch =
          edge.branch || (chain!.edges.filter((e) => e.from === edge.from)[0] === edge ? 'rows' : 'empty')
        return (branch === 'rows') === withRows
      })
      if (!active) continue
      if (failure === 'account' && changesAccounts(node)) return node.id
      if (
        (failure === 'read' && node.kind === 'db_select') ||
        (failure === 'write' && ['db_insert', 'db_update'].includes(node.kind))
      )
        return node.id
      expected.add(node.id)
    }
  }
  let failed = plan(rows)
  if (failure && !failed) {
    rows = !rows
    failed = plan(rows)
    if (!failed) throw Error('Connect a ' + failure + ' step to this action first.')
  }
  const compiled = compileFlowGraph(nodes, edges, framework, driver, resource)
  if (compiled.issues.length) throw Error(compiled.issues[0].message)
  const selected = compileFlowGraph(chain.nodes, chain.edges, framework, driver, resource)
  const name = start.config.serverEvent || start.config.eventName
  function assertRun(r: SimResult) {
    if (!r.ok || !r.evidence?.checks.length || r.evidence.checks.some((c) => !c.passed))
      throw Error(
        r.error ||
          r.evidence?.checks.find((c) => !c.passed)?.observed ||
          'The simulator did not observe the expected action.'
      )
  }
  const client = [{ path: 'client.lua', code: selected.clientLua }]
  let args: unknown[] = [{}]
  if (start.side === 'client') {
    const action: Step = { kind: 'command', name: start.config.command, expect: [{ kind: 'server', name }] }
    if (start.kind === 'trigger_nui')
      Object.assign(action, { kind: 'nui', name: start.config.callbackName, args: [{}] })
    if (start.kind === 'trigger_local')
      Object.assign(action, { kind: 'event', name: start.config.localEvent, args: ['sample-place'] })
    const task: Scenario = { side: 'client', scripts: client, actions: [action] }
    if (start.kind === 'trigger_prompt') {
      task.coords = start.config.coords.split(',').map(Number)
      task.completed = 'hold'
      task.control = Number(start.config.controlHash)
      action.kind = 'startup'
      action.name = ''
      action.expect.push({ kind: 'prompt', name: String(task.control), args: ['hold'] })
    }
    const request = await run(resource, task)
    assertRun(request)
    const sent = actionOutput(request, 'client').find((o) => o.kind === 'server' && o.name === name)
    if (!sent) throw Error('The selected action sent no request.')
    args = sent.args
  }
  const resourceKey = resource.replace(/[^a-zA-Z0-9_-]/g, '') || 'scout_flow'
  const event = resourceKey + ':scout:failed'
  const prefix = resourceKey + ':scout:step:'
  const logged: Step['expect'] = [
    { kind: 'local', name: event, ...(failed ? { args: [failed, problem] } : { count: 0 }) },
  ]
  const expectedReply = failed ? { ok: false, step: failed, code: problem } : { ok: true }
  const server = await run(resource, {
    side: 'server',
    dispatch_local: hasAccount,
    scripts: [
      {
        path: 'fixtures.lua',
        code:
          "ScoutFail='" +
          (failure ?? '') +
          "'\nScoutRows=" +
          (rows ? '{{id=1}}' : '{}') +
          '\n' +
          mock +
          (hasAccount || chain.nodes.some((n) => n.config.requireJob)
            ? trialAccount(chain.nodes, selected.policies[0])
            : ''),
      },
      { path: 'server.lua', code: selected.serverLua },
    ],
    actions: [
      {
        kind: 'event',
        name,
        args,
        expect: [{ kind: 'client', name: name + ':response', args: [1, expectedReply] }, ...logged],
      },
    ],
  })
  assertRun(server)
  const observations = actionOutput(server, 'server')
  const reply = observations.find((o) => o.kind === 'client' && o.name === name + ':response')?.args[1]
  if (!reply) throw Error('The selected action produced no response.')
  const trace = (result: SimResult, side: 'client' | 'server', want: string[]) => {
    const observed = actionOutput(result, side).filter((o) => o.kind === 'local' && o.name.startsWith(prefix))
    if (
      observed.length !== want.length ||
      observed.some((o, i) => o.name !== prefix + want[i] || o.args[0] !== want[i])
    )
      throw Error(
        'The ' +
          side +
          ' reached unexpected steps. Expected ' +
          (want.join(' → ') || 'none') +
          '. Observed ' +
          (observed.map((o) => o.args[0]).join(' → ') || 'none') +
          '.'
      )
    return observed.map((o) => String(o.args[0]))
  }
  const seen = trace(server, 'server', [...expected])
  const actions = chain.nodes.filter((n) => n.category === 'action')
  if (actions.length || failed) {
    const result = await run(resource, {
      side: 'client',
      scripts: client,
      actions: [
        {
          kind: 'event',
          name: name + ':response',
          args: [reply],
          expect: logged,
        },
      ],
    })
    assertRun(result)
    trace(
      result,
      'client',
      actions.flatMap((n) => {
        if (failed || !expected.has(n.id)) return []
        const parent = nodes.find((a) => a.id === edges.find((e) => e.to === n.id)?.from)
        return Array<string>(parent?.kind === 'repeat_action' ? Number(parent.config.count) : 1).fill(n.id)
      })
    )
  }
  const effects = trialEffects(
    chain.nodes.filter((n) => expected.has(n.id)),
    observations
  )
  return { seen, failed, rows, effects }
}
