import { drivers, featherDbFixture } from './drivers'
import { parse, type Expression } from 'luaparse'
import type { SimResult, ResourceInfo } from '@/composables/useBackend'
import { revision } from './literals'

export type Side = 'client' | 'server'
export type Script = { path: string; code: string }
export type Observation = { kind: string; name: string; args: unknown[] }
export interface Step {
  kind: 'event' | 'nui' | 'command' | 'startup'
  name: string
  args?: unknown[]
  expect: Array<{ kind: string; name?: string; args?: unknown[]; contains?: string; count?: number }>
}
export type TestAction = { side: Side; step: Step; title?: string }
export type Registration = { side: Side; kind: Step['kind']; name: string }
export type PriorRun = {
  at: number
  summary: string
  revision: string
  detail: string
}
export interface Scenario {
  side: Side
  scripts: Script[]
  actions?: Step[]
  player?: number
  coords?: number[]
  completed?: 'hold' | 'tap'
  control?: number
  dispatch_local?: boolean
}
export interface SimEvidence {
  side: Side
  loaded: string[]
  observations: Observation[]
  action_start?: number
  checks: Array<{ action: string; expected: string; observed: string; passed: boolean }>
}
/** An action may only claim effects observed after dispatch, on the intended side. */
export function actionOutput(result: Pick<SimResult, 'evidence'>, side: Side): Observation[] {
  const evidence = result.evidence
  if (
    !evidence ||
    evidence.side !== side ||
    evidence.action_start == null ||
    !Number.isInteger(evidence.action_start) ||
    evidence.action_start < 0
  )
    return []
  return evidence.observations.slice(evidence.action_start)
}
export interface RunScope {
  resource: string
  root: string
  revision: string
  mode: 'resource' | 'file' | 'selection' | 'sample' | 'scenario'
  order: Record<Side, string[]>
  sides: SimEvidence[]
  warnings: string[]
  dirty: string[]
  stale?: boolean
  action?: string
  at?: number
  previous?: PriorRun[]
  test?: TestAction
  registrations?: Registration[]
}
export interface ResourcePlan {
  resource: Pick<ResourceInfo, 'name' | 'path'>
  scripts: Record<Side, Script[]>
  dirty: string[]
  warnings: string[]
  revision: string
  manifest: Script
}

const normal = (s: string) => s.replace(/\\/g, '/').replace(/\/+$/, '')
const key = (s: string) => normal(s).toLowerCase()
const sides: Side[] = ['client', 'server']
const unique = <T>(v: T[]) => Array.from(new Set(v))
export function scriptMatcher(glob: string) {
  const expr = normal(glob)
    .replace(/^\.\//, '')
    .replace(/[.+^$()|[\]{}\\]/g, '\\$&')
    .replace(
      /\*\*\/|\*\*|\*|\?/g,
      (p) =>
        (
          ({
            '**/': '(?:.*/)?',
            '**': '.*',
            '*': '[^/]*',
            '?': '[^/]',
          }) as Record<string, string>
        )[p]
    )
  return new RegExp('^' + expr + '$', 'i')
}

// Evaluate literal directives only. Running arbitrary manifest code here could change a project.
export function loadOrder(manifest: string, files: string[]) {
  const order: Record<Side, string[]> = { client: [], server: [] }
  const warnings: string[] = []
  const names = unique(files.map(normal)).sort((a, b) => a.localeCompare(b, 'en'))
  function add(expr: Expression, side: string) {
    if (expr.type === 'TableConstructorExpression') {
      for (const row of expr.fields) {
        if (row.type === 'TableValue') add(row.value, side)
        else warnings.push('A keyed script table cannot be resolved. Check its load order in game.')
      }
    } else if (expr.type === 'StringLiteral') {
      const pattern = expr.raw.slice(1, -1).replace(/\\\\/g, '/')
      if (pattern===drivers['feather-mysql'].include&&side==='server'){
        warnings.push('Feather MySQL is simulated. No database is connected.')
        order.server.push(pattern)
        return
      }
      if (pattern.startsWith('@')) {
        warnings.push(`${pattern} is external. Scout only simulates supported framework calls.`)
        return
      }
      if (/(?:^|\/)\.\.(?:\/|$)|^[\\/]|:/.test(pattern)) {
        warnings.push(`Skipped script outside this resource · ${pattern}`)
        return
      }
      const paths = names.filter((p) => scriptMatcher(pattern).test(p))
      if (!paths.length) warnings.push(`No file matched ${pattern}.`)
      for (const p of paths) {
        if (!/\.lua$/i.test(p)) {
          warnings.push(`${p} needs the game runtime.`)
          continue
        }
        for (const which of sides) if (side === 'shared' || side === which) order[which].push(p)
      }
    } else warnings.push('A dynamic script path needs the game runtime.')
  }
  const tree = parse(manifest.replace(/^\uFEFF/, ''), { luaVersion: '5.3' })
  for (const statement of tree.body) {
    if (statement.type !== 'CallStatement') {
      if (!['LocalStatement', 'AssignmentStatement'].includes(statement.type))
        warnings.push('Conditional manifest logic was skipped.')
      continue
    }
    const expr = statement.expression
    if (expr.base.type !== 'Identifier') continue
    const match = /^(shared|client|server)_scripts?$/.exec(expr.base.name)
    if (!match) continue
    const args =
      expr.type === 'StringCallExpression'
        ? [expr.argument]
        : expr.type === 'TableCallExpression'
          ? [expr.arguments]
          : expr.arguments
    for (const a of args) add(a, match[1])
  }
  for (const side of sides)
    for (const file of unique(order[side])) {
      if (order[side].filter((p) => p === file).length > 1) warnings.push(`${file} loads twice on the ${side}.`)
    }
  return { order, warnings: unique(warnings) }
}

export async function resourcePlan(
  resource: Pick<ResourceInfo, 'name' | 'path'>,
  files: { path: string }[],
  buffers: { path: string; content: string; savedContent?: string }[],
  read: (path: string) => Promise<string>
): Promise<ResourcePlan> {
  const root = key(resource.path) + '/'
  const paths = new Map<string, string>()
  for (const file of [...files, ...buffers]) {
    if (!key(file.path).startsWith(root)) continue
    const name = normal(file.path).slice(root.length)
    if (!name.split('/').some((p) => p === '.' || p === '..' || p === '')) paths.set(name, file.path)
  }
  const cache = new Map<string, string>()
  const dirty: string[] = []
  let bytes = 0
  async function load(path: string) {
    if (!cache.has(path)) {
      const absolute = paths.get(path)!
      const tab = buffers.find((t) => key(t.path) === key(absolute))
      const modified = tab && tab.content !== tab.savedContent
      const code = modified ? tab.content : await read(absolute)
      if (modified) dirty.push(path)
      bytes += new TextEncoder().encode(code).length
      if (bytes > 4 * 1024 * 1024)
        throw new Error('This script exceeds the 4 MB simulation limit. Test one file instead.')
      cache.set(path, code)
    }
    return { path, code: cache.get(path)! }
  }
  const list = Array.from(paths.keys())
  const main =
    list.find((x) => x.toLowerCase() === 'fxmanifest.lua') ??
    list.find((x) => x.toLowerCase() === '__resource.lua')
  if (!main) throw new Error('No manifest found in this resource. Test one file or open its resource folder.')
  const manifest = await load(main)
  const { order, warnings } = loadOrder(manifest.code, list)
  const scripts: ResourcePlan['scripts'] = { client: [], server: [] }
  for (const side of sides) {
    if (order[side].length > 256) throw new Error('More than 256 scripts. Test one file instead.')
    for (const path of order[side]) scripts[side].push(path===drivers['feather-mysql'].include ?
      {path, code:featherDbFixture}:await load(path))
  }
  if (!scripts.client.length && !scripts.server.length)
    throw new Error(warnings.join(' ') || 'The manifest does not load any Lua scripts.')
  return {
    resource,
    scripts,
    dirty,
    warnings,
    manifest,
    revision: revision(JSON.stringify([resource.path, manifest, scripts])),
  }
}

export async function simulatePlan(
  plan: ResourcePlan,
  run: (name: string, task: Scenario) => Promise<SimResult>,
  action?: TestAction
): Promise<SimResult> {
  const results: SimResult[] = []
  const scope: RunScope = {
    resource: plan.resource.name,
    root: plan.resource.path,
    mode: action ? 'scenario' : 'resource',
    revision: plan.revision,
    sides: [],
    order: { client: [], server: [] },
    warnings: [...plan.warnings],
    dirty: plan.dirty,
    test: action,
    action: action ? `${action.side} ${action.step.kind} ${action.step.name}` : undefined,
  }
  const errors: string[] = []
  for (const side of sides) {
    const scripts = plan.scripts[side]
    if (!scripts.length || (action && action.side !== side)) continue
    scope.order[side] = scripts.map((s) => s.path)
    const result = await run(plan.resource.name, { side, scripts, actions: action ? [action.step] : [] })
    if (!result.evidence)
      throw new Error(result.error || 'No execution evidence was returned. Update the desktop simulator.')
    const evidence = result.evidence
    if (evidence.side !== side)
      throw new Error('Scout returned results for a different side. Rerun this resource.')
    scope.sides.push(evidence)
    if (
      result.ok &&
      (scripts.length !== evidence.loaded.length || scripts.some((s, i) => s.path !== evidence.loaded[i]))
    ) {
      errors.push(side + ' · The simulator did not load every file in manifest order.')
    }
    if (result.ok && action && evidence.checks.length !== action.step.expect.length) {
      errors.push(side + ' · Missing results for one or more expected checks.')
    }
    if (!result.ok) errors.push(`${side} · ${result.error || 'Execution stopped.'}`)
    for (const check of evidence.checks)
      if (!check.passed) errors.push(`${check.action} expected ${check.expected}. Observed ${check.observed}`)
    const unknown = result.error?.match(/attempt to call a nil value \(global '(\w+)'\)/)?.[1]
    if (unknown)
      scope.warnings.push(
        `${unknown} is unavailable here. Verify the dependency or native before changing code.`
      )
    results.push(result)
  }
  if (!results.length) throw new Error('No matching side in the selected resource.')
  const r = results[0]
  const combined: SimResult = {
    ...r,
    scope,
    ok: errors.length === 0,
    error: errors.join('\n') || null,
    duration_ms: results.reduce((n, v) => n + v.duration_ms, 0),
    logs: results.flatMap((v, i) =>
      v.logs.map((l) => ({ ...l, message: `[${scope.sides[i].side}] ${l.message}` }))
    ),
    events: results.flatMap((v) => v.events),
    natives: results.flatMap((v) => v.natives),
    sql_queries: results.flatMap((v) => v.sql_queries),
    timeline: results.flatMap((v, i) =>
      v.timeline.map((t) => ({
        ...t,
        label: scope.sides[i].side + ' · ' + t.label,
        at_us: t.at_us + (i ? r.duration_ms * 1000 : 0),
      }))
    ),
    resmon: { ...r.resmon },
  }
  if (results.length > 1) {
    const other = results[1].resmon
    for (const prop of [
      'estimated_ms',
      'thread_count',
      'wait_zero_ticks',
      'native_calls',
      'event_calls',
      'sql_calls',
    ] as const)
      combined.resmon[prop] += other[prop]
    combined.resmon.min_wait_ms = Math.min(r.resmon.min_wait_ms, other.min_wait_ms)
    combined.resmon.avg_wait_ms = (r.resmon.avg_wait_ms + other.avg_wait_ms) / 2
    combined.resmon.advice = results.flatMap((v, i) =>
      v.resmon.advice.map((t) => scope.sides[i].side + ' · ' + t)
    )
    combined.resmon.rating =
      combined.resmon.estimated_ms <= 0.02
        ? 'excellent'
        : combined.resmon.estimated_ms <= 0.06
          ? 'good'
          : combined.resmon.estimated_ms <= 0.15
            ? 'heavy'
            : 'critical'
  }
  return combined
}

export function runHeadline(result: SimResult) {
  const scope = result.scope
  if (scope?.stale) return 'Changed · rerun'
  if (scope?.mode === 'sample') return 'Sample only'
  const checks = scope?.sides.flatMap((s) => s.checks) || []
  if (checks.some((c) => !c.passed)) return 'Check failed'
  if (!result.ok) return 'Stopped'
  if (scope?.warnings.length) return 'Partial simulation'
  if (checks.length) return 'Checks matched'
  return scope?.action
    ? 'Action ran'
    : scope && ['file', 'selection'].includes(scope.mode)
      ? 'Code ran'
      : 'Startup ran'
}

export function describeRun(result: SimResult) {
  const s = result.scope
  if (!s) return result.error || 'No resource evidence.'
  return [
    `${s.mode} · ${s.resource} · ${s.revision}${s.stale ? ' (changed since run)' : ''}`,
    ...s.sides.map(
      (side) =>
        `${side.side} loaded ${side.loaded.join(' → ') || 'nothing'}. Expected ${s.order[side.side].join(' → ')}.`
    ),
    ...s.warnings,
    s.action,
    ...s.sides.flatMap((side) =>
      side.checks.map((c) => (c.passed ? 'Matched' : 'Failed') + ' · ' + c.expected + ' · ' + c.observed)
    ),
    result.error || 'No execution errors in the selected simulation. Live gameplay untested.',
  ]
    .filter(Boolean)
    .join('\n')
    .slice(0, 4000)
}
