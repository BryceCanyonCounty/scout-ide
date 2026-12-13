import { adapters } from './frameworks'
import type { FlowEdge, FlowNode, RedmFrameworkTarget } from './flowModel'

export interface GraphIssue {
  id: string
  message: string
}
export interface Chain {
  nodes: FlowNode[]
  edges: FlowEdge[]
}
const number = (s: string, max: number) => Number.isFinite(+s) && +s > 0 && +s <= max
const identifier = /^[a-zA-Z_][a-zA-Z_0-9]*$/

/** Registrations that exist at runtime. A client sender doesn't own the
 * server listener unless the same generated chain emits both. */
export function triggerBindings(n: FlowNode) {
  const c = n.config
  const names: { side: 'client' | 'server' | 'command' | 'nui'; name: string }[] = []
  if (n.category !== 'trigger') return names
  const imported = 'source' in n && !!n.source
  if (n.kind === 'trigger_command') names.push({ side: 'command', name: c.command?.toLowerCase() })
  if (n.kind === 'trigger_nui') names.push({ side: 'nui', name: c.callbackName })
  if (n.kind === 'trigger_local') names.push({ side: 'client', name: c.localEvent })
  if (imported) {
    if (n.kind === 'trigger_netevent') names.push({ side: n.side, name: c.eventName })
  } else {
    const event = c.serverEvent || c.eventName
    if (event) names.push({ side: 'server', name: event }, { side: 'client', name: event + ':response' })
  }
  return names.filter((b) => b.name)
}

/** Imported nodes edit real source, and are never generated a second time. */
export function planGraph(input: FlowNode[], edges: FlowEdge[], framework: RedmFrameworkTarget) {
  const nodes = input.filter((n) => !('source' in n && n.source))
  const ids = new Map(nodes.map((n) => [n.id, n]))
  const issues: GraphIssue[] = []
  const warnings: GraphIssue[] = []
  const fault = (n: FlowNode, message: string) => issues.push({ id: n.id, message: n.title + ' — ' + message })
  const inbound = new Map<string, FlowEdge[]>()
  const outgoing = new Map<string, FlowEdge[]>()
  const wires = new Set<string>()
  const edgeIds = new Set<string>()
  for (const e of edges) {
    const from = ids.get(e.from),
      to = ids.get(e.to)
    if (!from || !to) {
      if (from || to) fault((from ?? to)!, 'Connect only generated steps to this flow.')
      else if (!input.some((n) => n.id === e.from) || !input.some((n) => n.id === e.to))
        issues.push({ id: e.id, message: 'Wire references a missing step.' })
      continue
    }
    const pair = e.from + '>' + e.to
    if (wires.has(pair) || edgeIds.has(e.id)) fault(to, 'Duplicate wire or wire ID.')
    wires.add(pair)
    edgeIds.add(e.id)
    if (e.branch && (from.kind !== 'if_rows' || !['rows', 'empty'].includes(e.branch)))
      fault(from, 'Only a database result can choose a rows or empty branch.')
    if (to.category === 'trigger') fault(to, 'A trigger cannot have an input.')
    if (from.category === 'action' && to.side === 'server')
      fault(to, 'Server steps must run before client actions.')
    inbound.set(e.to, [...(inbound.get(e.to) ?? []), e])
    outgoing.set(e.from, [...(outgoing.get(e.from) ?? []), e])
  }
  // Import order must not affect ownership. Keep authored registrations
  // intact and report conflicts against the generated node the user can edit.
  const entryPoints = new Set<string>()
  const generated = new Set(nodes)
  for (const n of [...input.filter((n) => !generated.has(n)), ...nodes]) {
    for (const { side, name } of triggerBindings(n)) {
      const key = side + ':' + name
      if (entryPoints.has(key) && generated.has(n))
        fault(n, 'Another handler already owns ' + name + '. Choose one trigger.')
      entryPoints.add(key)
    }
  }
  for (const n of nodes) {
    const c = n.config
    if (ids.get(n.id) !== n || !/^[\w-]+$/.test(n.id)) fault(n, 'Duplicate or invalid step ID.')
    if (n.category === 'trigger') {
      if (!outgoing.has(n.id)) warnings.push({ id: n.id, message: n.title + ' has no connected outcome.' })
      if (n.kind === 'trigger_local' && !/^[\w:.-]+$/.test(c.localEvent))
        fault(n, 'Choose a local event from the map or prompt.')
      const name = c.serverEvent || c.eventName
      if (/:scout:(?:authorize:|failed$|step:)/.test(name))
        fault(n, 'Choose a different network event. Server approval and trace events are local to Scout.')
      if (!name || !/^[\w:.-]+$/.test(name)) fault(n, 'Choose a valid, unique event name.')
      if (n.kind === 'trigger_command' && !/^\w+$/.test(c.command)) fault(n, 'Enter a valid command.')
      if (n.kind === 'trigger_nui' && !/^[\w:.-]+$/.test(c.callbackName)) fault(n, 'Enter a valid callback.')
    } else if (!inbound.has(n.id)) fault(n, 'Connect this step to a trigger.')
    if (
      n.kind === 'trigger_prompt' &&
      (!number(c.distance, 10000) || !/^0x[\da-f]{1,8}$/i.test(c.controlHash) || !Number(c.controlHash))
    )
      fault(n, 'Use a positive distance and control hash.')
    if (
      n.kind === 'trigger_prompt' &&
      c.holdMs !== undefined &&
      (!Number.isInteger(+c.holdMs) || +c.holdMs < 100 || +c.holdMs > 30000)
    )
      fault(n, 'Choose a hold time from 100 to 30,000 ms.')
    if (n.kind === 'trigger_prompt' || n.kind === 'act_blip') {
      const coords = c.coords?.split(',')
      if (coords?.length !== 3 || coords.some((v) => !v.trim() || !Number.isFinite(+v)))
        fault(n, 'Enter three numeric coordinates.')
    }
    if (n.kind === 'act_event' && !/^[\w-]+:[\w-]+$/.test(c.event))
      fault(n, 'Choose a resource and client event, e.g. market:bell.')
    if (n.kind === 'fw_session' && c.requireJob && !/^[\w-]+$/.test(c.requireJob)) fault(n, 'Enter a job key.')
    if (n.kind === 'fw_item' && !['add', 'remove'].includes(c.mode)) fault(n, 'Choose an inventory operation.')
    if (
      n.kind === 'fw_money' &&
      (!['cash', 'gold'].includes(c.currency) || !/^\d+(?:\.\d{1,2})?$/.test(c.amount))
    )
      fault(n, 'Use cash or gold with at most two decimal places.')
    if (n.kind === 'db_select' && (!number(c.limit, 10000) || !Number.isInteger(+c.limit)))
      fault(n, 'Limit must be between 1 and 10,000.')
    if (
      !adapters[framework]?.character &&
      (['fw_money', 'fw_item'].includes(n.kind) || (n.kind === 'fw_session' && c.requireJob))
    )
      fault(n, 'This framework has no adapter for this operation. Choose Feather, VORP or RSG.')
    if (n.kind === 'fw_money' && (!number(c.amount, 100000000) || !['add', 'remove'].includes(c.mode)))
      fault(n, 'Choose an operation and a positive amount.')
    if (n.kind === 'fw_item' && (!c.item?.trim() || !number(c.count, 100000) || !Number.isInteger(+c.count)))
      fault(n, 'Choose an item and a positive whole count.')
    if (
      n.kind.startsWith('db_') &&
      (!identifier.test(c.table || '') ||
        [c.whereCol, c.setCol, ...(c.columns?.split(',') ?? [])].some(
          (v) => v !== undefined && !identifier.test(v.trim())
        ))
    )
      fault(n, 'Use valid table and column names.')
    if (n.kind === 'if_rows') {
      if (inbound.get(n.id)?.length !== 1 || ids.get(inbound.get(n.id)![0].from)?.kind !== 'db_select')
        fault(n, 'Connect one Load from Database step first.')
      const outputs = outgoing.get(n.id) || []
      if (
        outputs.some((e) => e.branch) &&
        (!outputs.some((e) => e.branch === 'rows') || !outputs.some((e) => e.branch === 'empty'))
      )
        fault(n, 'Choose one result branch and one empty branch.')
      if (outgoing.get(n.id)?.length !== 2)
        fault(n, 'Connect the result step first and the empty result step second.')
    }
    if (n.kind === 'repeat_action') {
      const next = outgoing.get(n.id) ?? []
      if (
        !number(c.count, 20) ||
        !Number.isInteger(+c.count) ||
        next.length !== 1 ||
        ids.get(next[0].to)?.category !== 'action' ||
        inbound.get(next[0].to)?.length !== 1
      )
        fault(n, 'Use a count of 1–20 and connect one client action.')
    }
  }
  // Kahn traversal preserves wire order among siblings. Each event owns its chain.
  const chains: Chain[] = []
  const visited = new Set<string>()
  for (const trigger of nodes.filter((n) => n.category === 'trigger')) {
    const queue = [trigger],
      ordered: FlowNode[] = []
    const incoming = new Map<string, number>()
    while (queue.length) {
      const n = queue.shift()!
      if (visited.has(n.id)) {
        fault(n, 'Each step must belong to one trigger.')
        break
      }
      visited.add(n.id)
      ordered.push(n)
      for (const edge of outgoing.get(n.id) ?? []) {
        const remaining = (incoming.get(edge.to) ?? inbound.get(edge.to)!.length) - 1
        incoming.set(edge.to, remaining)
        if (remaining === 0) queue.push(ids.get(edge.to)!)
      }
    }
    const sessions = ordered.filter((n) => n.kind === 'fw_session')
    if (
      sessions.length > 1 ||
      (sessions[0]?.config.requireJob && (ordered[1] !== sessions[0] || outgoing.get(trigger.id)?.length !== 1))
    ) {
      fault(sessions[0], 'Use one character check directly after the trigger before branching.')
    }
    if (ordered.length > 1 && !ordered.some((n) => n.category === 'action'))
      warnings.push({ id: trigger.id, message: trigger.title + ' has no visible result for the player.' })
    chains.push({ nodes: ordered, edges: ordered.flatMap((n) => outgoing.get(n.id) ?? []) })
  }
  for (const n of nodes)
    if (!visited.has(n.id) && !issues.some((i) => i.id === n.id))
      fault(n, 'Unreachable, cyclic or shared between triggers. Use a bounded Repeat step for loops.')
  return { issues, chains, warnings }
}
