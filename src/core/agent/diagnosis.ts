import type { SimResult } from '@/composables/useBackend'
import { inScope, safeContext, statements, absolute, type ProjectIndex } from './project'
import { revision, indexLiterals } from '@/core/studio/literals'
import { actionOutput, type Scenario, type Script } from '@/core/studio/simulation'
import { keyOf } from '@/core/editor/documents'

export type Inquiry = 'run' | 'behavior'
export type Diagnosis = {
  answer: string
  source: string
  scope: string
  links: { path: string; line: number }[]
  facts: string[]
}
type Runner = (name: string, task: Scenario) => Promise<SimResult>

export function inquiry(text: string): Inquiry | undefined {
  const q = text.split('\n')[0].trim()
  if (/^(?:change|fix|add|make|set|write|build|update|implement|create|replace|remove|edit)\b/i.test(q)) return
  if (
    /\b(?:f5|simulation|simulator|went red|explain the first failure)\b/i.test(q) &&
    /\b(?:red|error|fail\w*|why|explain|what|stopped|broken|missing|nil)\b/i.test(q)
  )
    return 'run'
  if (
    /\b(?:explain|walk me through|what|does|why|how)\b/i.test(q) &&
    /\b(?:resource|script|bakery|reward|payout|sell|sells|pay|pays|sale|purchase|give|gives)\b/i.test(q)
  )
    return 'behavior'
}

function start(index: ProjectIndex): Diagnosis {
  return {
    answer: '',
    scope: index.plan.resource.name,
    source: index.plan.revision,
    links: [{ path: index.plan.manifest.path, line: 1 }],
    facts: [],
  }
}
function link(f: Diagnosis, path: string, line = 1) {
  if (!f.links.some((l) => l.path === path && l.line === line)) f.links.push({ path, line })
}
function firstLine(script: Script, name: string) {
  return Math.max(1, script.code.split(/\r?\n/).findIndex((line) => line.includes(name)) + 1)
}

export function diagnoseRun(index: ProjectIndex, result?: SimResult | null): Diagnosis {
  const f = start(index)
  const { plan } = index
  const scope = result?.scope
  const done = (answer: string) => ({ ...f, answer })
  if (!result || !scope || !inScope(scope.root, plan.resource.path)) {
    return done(
      'I don’t have a run for this script. Can you run Whole resource with F5 and share the first error?'
    )
  }
  if (scope.mode === 'sample')
    return done('That is an example in the browser. Use F5 in Scout Desktop to run your own files.')
  const whole = scope.mode === 'resource' || scope.mode === 'scenario'
  const file = Array.from(index.files).find(
    ([path]) => keyOf(absolute(plan.resource.path, path)) === keyOf(scope.root)
  )
  if (
    scope.stale ||
    (scope.revision !== 'not loaded' &&
      ((whole && plan.revision !== scope.revision) ||
        (scope.mode === 'file' && file && revision(file[1]) !== scope.revision)))
  ) {
    return done(
      'The script changed after this run. Run F5 again before using the result to decide what to edit.'
    )
  }
  const error = safeContext(result.error ?? '')
    .split('\n')[0]
    .slice(0, 380)
  if (error) f.facts.push(error)
  const nil = error.match(/(?:global|upvalue|local) ['"]([a-zA-Z_]\w*)['"]/)?.[1]
  const shared = plan.scripts.client.filter((s) => plan.scripts.server.some((t) => t.path === s.path))
  for (const side of ['client', 'server'] as const) {
    const names = plan.scripts[side].map((s) => s.path)
    const actual = scope.sides.find((s) => s.side === side)
    if (names.length) f.facts.push('Manifest · ' + side + ' · ' + names.join(' → '))
    if (actual) f.facts.push('Loaded · ' + side + ' · ' + (actual.loaded.join(' → ') || 'none'))
    if (file && names.includes(file[0])) link(f, file[0])
  }
  const settings = shared.find((s) => {
    if (!nil) return false
    return Array.from(indexLiterals(s.code).fields.keys()).some((k) => k.startsWith(nil + '.'))
  })
  if (settings) link(f, settings.path, firstLine(settings, nil!))
  for (const warning of [...new Set([...plan.warnings, ...scope.warnings])]) f.facts.push(safeContext(warning))
  if (!whole) {
    const part =
      scope.mode === 'selection'
        ? 'Only the selection ran.'
        : 'Only ' + (file?.[0] || 'the open file') + ' ran.'
    f.facts.push(part)
    const missing = shared.filter((s) => s.path !== file?.[0])
    const detail =
      settings && settings.path !== file?.[0]
        ? ' The manifest includes ' + settings.path + ' which defines ' + nil + '. This run skipped it.'
        : missing.length
          ? ' The manifest also lists shared files that were skipped here, including ' + missing[0].path + '.'
          : ''
    return done(part + detail + ' Switch to Whole resource and press F5 before changing the manifest.')
  }
  if (scope.revision === 'not loaded')
    return done(
      'The simulator stopped before loading the script. Check the first message below and the manifest paths.'
    )
  const first = scope.sides.flatMap((s) => s.checks).find((c) => !c.passed)
  if (first)
    return done(
      'The first mismatch was ' +
        safeContext(first.action) +
        '. Expected ' +
        safeContext(first.expected) +
        ' and observed ' +
        safeContext(first.observed) +
        '. Review the handler and its inputs.'
    )
  if (result.ok)
    return done(
      scope.action
        ? 'The last simulation finished without a reported failure. Which player action looks wrong?'
        : 'The files loaded in the simulator. Which player action should we try next?'
    )
  const missed = scope.sides
    .map((s) => ({ side: s.side, next: plan.scripts[s.side][s.loaded.length], loaded: s.loaded }))
    .find((s) => s.next)
  if (missed?.next) {
    const line = Number(error.match(/:(\d+):/)?.[1]) || 1
    link(f, missed.next.path, line)
    if (settings && settings.path !== missed.next.path && !missed.loaded.includes(settings.path)) {
      return done(
        missed.next.path +
          ' stopped before ' +
          settings.path +
          ' loaded. Check the order of the ' +
          missed.side +
          ' scripts and whether an earlier file failed.'
      )
    }
    if (settings && missed.loaded.includes(settings.path))
      return done(
        settings.path +
          ' was loaded. Check where ' +
          nil +
          ' is defined and how ' +
          missed.next.path +
          ' reads it before adding another manifest entry.'
      )
    const unavailable = scope.warnings.find((w) => w.includes('unavailable here'))
    return done(
      missed.next.path +
        ' stopped while loading on the ' +
        missed.side +
        '. ' +
        (unavailable || 'Inspect the first error below. The simulator cannot establish what happened in game.')
    )
  }
  return done(
    'The simulation stopped. Check the first error and the files loaded below before changing anything.'
  )
}

function payouts(scripts: Script[]) {
  return scripts.flatMap((script) => {
    const nodes = statements(script)
    return nodes.flatMap((call) => {
      if (
        call.type !== 'CallExpression' ||
        call.base.type !== 'MemberExpression' ||
        !['addCurrency', 'removeCurrency'].includes(call.base.identifier.name) ||
        !call.range
      )
        return []
      const range = call.range
      const parent = nodes.find(
        (n) =>
          n.type === 'CallExpression' &&
          n.base.type === 'Identifier' &&
          ['RegisterNetEvent', 'AddEventHandler', 'RegisterServerEvent'].includes(n.base.name) &&
          n.range &&
          n.range[0] < range[0] &&
          n.range[1] >= range[1]
      )
      if (!parent || parent.type !== 'CallExpression' || parent.arguments[0]?.type !== 'StringLiteral')
        return []
      const operand = call.arguments[1]?.range
      return [
        {
          path: script.path,
          line: call.loc?.start.line ?? 1,
          method: call.base.identifier.name,
          name: parent.arguments[0].raw.slice(1, -1),
          field: operand ? script.code.slice(...operand) : '',
        },
      ]
    })
  })
}

// This deliberately recognizes one unambiguous event. Never guess the meaning of a
// dynamic handler or a different branch from a function name or the resource title.
export async function explainTransfer(index: ProjectIndex, run: Runner): Promise<Diagnosis | undefined> {
  const candidates = payouts(index.plan.scripts.server)
  if (candidates.length !== 1) return
  const op = candidates[0]
  const senders = index.routes.filter(
    (r) => r.call === 'TriggerServerEvent' && r.name === op.name && r.side === 'client'
  )
  if (!senders.length || !op.name.match(/^[\w.:-]{1,120}$/)) return
  const f = start(index)
  for (const s of senders) link(f, s.path, s.line)
  link(f, op.path, op.line)
  for (const script of index.plan.scripts.server) {
    const field = indexLiterals(script.code).fields.get(op.field)
    if (field && Number.isFinite(Number(field.value))) {
      f.facts.push(op.field + ' = ' + field.value)
      link(f, script.path, script.code.slice(0, field.offset).split('\n').length)
    }
  }
  const result = await run(index.plan.resource.name, {
    side: 'server',
    scripts: index.plan.scripts.server,
    actions: [
      { kind: 'event', name: op.name, args: [1], expect: [{ kind: 'money', name: op.method, count: 1 }] },
    ],
  })
  f.facts.unshift('Server simulation · ' + op.name + '(1) · mock player 1')
  const obs = actionOutput(result, 'server')
  const transfers = obs.filter((o) => o.kind === 'money')
  const inventory = obs.filter((o) => o.kind === 'inventory')
  const [unit, value] = transfers[0]?.args ?? []
  if (
    !result.ok ||
    !result.evidence?.checks[0]?.passed ||
    transfers.length !== 1 ||
    unit !== 0 ||
    typeof value !== 'number' ||
    !Number.isFinite(value) ||
    value < 0
  ) {
    if (result.error) f.facts.push(safeContext(result.error).slice(0, 320))
    f.answer =
      'I found ' +
      op.name +
      ', but a simulated call with argument 1 did not confirm a single cash transfer. What input does the player use?'
    return f
  }
  const action =
    op.method === 'addCurrency' ? 'asked VORP to pay the player' : 'asked VORP to charge the player'
  const inv = inventory.length
    ? inventory.map((i) => safeContext(i.name + ' ' + String(i.args[1]) + ' × ' + String(i.args[2]))).join(', ')
    : 'No VORP inventory change was observed'
  const sql = result.sql_queries?.length
    ? 'Including startup, the simulator logged ' + result.sql_queries.length + ' SQL calls.'
    : result.sql_queries
      ? 'No SQL call was observed.'
      : ''
  f.facts.push(op.method + '(0, ' + value + ')', inv)
  f.answer =
    'With input 1, ' +
    op.name +
    ' ' +
    action +
    ' $' +
    value +
    '. ' +
    inv +
    '. ' +
    sql +
    ' This checks one simulated path. Live funds and storage were untouched.'
  return f
}
