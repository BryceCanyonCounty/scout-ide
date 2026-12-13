import type { SimResult } from '@/composables/useBackend'
import { outputs } from '@/core/studio/casebook'
import { applyLiterals, revision } from '@/core/studio/literals'
import type { Script, RunScope, Side } from '@/core/studio/simulation'
import { absolute, statements, safeContext, type ProjectIndex } from './project'
import type { Run, Proof } from './quote'

export function eventRepairIntent(text: string) {
  return /^(?:please\s+)?(?:fix|repair|correct|review|propose a fix for)\s+(?:the\s+)?(?:(?:last|failing|failed|mismatched|menu|nui|f5|server)\s+){1,5}event(?:\s+(?:name|mismatch|check|test))?[.!\s]*$/i.test(
    text
  )
}

export function mismatchedEvent(scope?: RunScope) {
  if (!scope?.test || scope.stale || scope.test.side !== 'client') return
  const { step } = scope.test
  const check = step.expect[0]
  if (
    step.expect.length !== 1 ||
    !['command', 'nui'].includes(step.kind) ||
    check?.kind !== 'server' ||
    (check.count ?? 1) !== 1 ||
    !check.name ||
    !scope.sides.some((side) => side.checks.some((c) => !c.passed))
  )
    return
  const sent = outputs(scope).filter((o) => o.kind === 'server')
  if (
    sent.length !== 1 ||
    sent[0].name === check.name ||
    ![sent[0].name, check.name].every((name) => /^[a-zA-Z0-9_.:-]{1,150}$/.test(name))
  )
    return
  return { sent: sent[0].name, target: check.name, step }
}

function inCallback(script: Script, kind: string, action: string, event: string) {
  const nodes = statements(script)
  const call = kind === 'nui' ? 'RegisterNUICallback' : 'RegisterCommand'
  const matches = []
  for (const node of nodes) {
    if (node.type !== 'CallExpression' || node.base.type !== 'Identifier' || node.base.name !== call) continue
    const [id, fn] = node.arguments
    if (
      id?.type !== 'StringLiteral' ||
      id.raw.slice(1, -1) !== action ||
      fn?.type !== 'FunctionDeclaration' ||
      !fn.range
    )
      continue
    for (const expr of nodes) {
      if (
        expr.type !== 'CallExpression' ||
        expr.base.type !== 'Identifier' ||
        expr.base.name !== 'TriggerServerEvent' ||
        !expr.range ||
        expr.range[0] < fn.range[0] ||
        expr.range[1] > fn.range[1]
      )
        continue
      const literal = expr.arguments[0]
      if (
        literal?.type !== 'StringLiteral' ||
        !literal.range ||
        !/^['"]/.test(literal.raw) ||
        literal.raw.slice(1, -1) !== event
      )
        continue
      matches.push({
        script,
        field: { offset: literal.range[0], raw: literal.raw, value: event },
        line: expr.loc?.start.line || 1,
      })
    }
  }
  return matches
}

export async function proveEventRepair(
  project: ProjectIndex,
  last: SimResult | null | undefined,
  run: Run
): Promise<Proof> {
  const plan = project.plan
  const mismatch = mismatchedEvent(last?.scope)
  if (!mismatch || last?.scope?.revision !== plan.revision || last.scope.root !== plan.resource.path) {
    throw Error(
      'Run the failing menu or command check in this script first. Set Expected result to Send to server and enter the event name.'
    )
  }
  const { step, sent, target } = mismatch
  const incoming = project.routes.filter(
    (r) => !r.dynamic && r.side === 'server' && ['RegisterNetEvent', 'RegisterServerEvent'].includes(r.call)
  )
  const receivers = incoming.filter((r) => r.name === target)
  const senders = plan.scripts.client.flatMap((script) => inCallback(script, step.kind, step.name, sent))
  if (
    receivers.length !== 1 ||
    senders.length !== 1 ||
    incoming.some((r) => r.name === sent) ||
    plan.scripts.server.some((s) => s.path === senders[0].script.path)
  ) {
    throw Error(
      'I need one literal send in the client callback and one matching registered server event. Check computed names, shared code or multiple handlers before editing.'
    )
  }
  const { script, field, line } = senders[0]
  const quote = field.raw[0]
  const content = applyLiterals(script.code, [{ field, next: quote + target + quote }])
  const staged = plan.scripts.client.map((s) => (s.path === script.path ? { ...s, code: content } : s))
  const client = await run(plan.resource.name, { side: 'client', scripts: staged, actions: [step] })
  const observed = (result: SimResult, kind: string) => {
    const e = result.evidence
    return e?.action_start == null ? [] : e.observations.slice(e.action_start).filter((o) => o.kind === kind)
  }
  const loaded = (result: SimResult, side: Side) =>
    result.ok &&
    result.evidence?.side === side &&
    JSON.stringify(result.evidence.loaded) === JSON.stringify(plan.scripts[side].map((s) => s.path))
  const sends = observed(client, 'server')
  const clientOk =
    loaded(client, 'client') &&
    client.evidence?.checks.length === 1 &&
    client.evidence.checks[0].passed &&
    sends.length === 1 &&
    sends[0].name === target &&
    (step.kind !== 'nui' || observed(client, 'reply').filter((o) => o.name === step.name).length === 1)
  const results: Proof['results'] = [
    {
      label: 'Client · ' + step.name,
      observed: safeContext(client.error || client.evidence?.checks[0]?.observed || 'No result'),
      passed: clientOk,
    },
  ]
  if (clientOk) {
    const server = await run(plan.resource.name, {
      side: 'server',
      scripts: plan.scripts.server,
      actions: [{ kind: 'event', name: target, args: sends[0].args, expect: [] }],
    })
    const replies = observed(server, 'client')
    results.push({
      label: 'Server · ' + target,
      passed: loaded(server, 'server') && server.evidence?.action_start != null,
      observed: safeContext(
        server.error ||
          (replies.length
            ? replies
                .map((r) => r.name + ' ' + JSON.stringify(r.args))
                .join(' · ')
                .slice(0, 500)
            : 'Handler returned without sending a player message.')
      ),
    })
  }
  const receiver = receivers[0]
  const verified = results.length === 2 && results.every((r) => r.passed)
  return {
    source: plan.revision,
    revision: revision(JSON.stringify([staged, plan.scripts.server])),
    title: sent + ' → ' + target,
    detail:
      script.path +
      ':' +
      line +
      ' → ' +
      receiver.path +
      ':' +
      receiver.line +
      '. The simulation checks the exact client expectation and calls the server handler separately. Payment and gameplay are unverified.',
    results,
    verified,
    appliedTo: [script.path],
    edits: verified
      ? [{ path: absolute(plan.resource.path, script.path), expected: script.code, content }]
      : [],
  }
}
