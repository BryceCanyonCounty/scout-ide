import type { ActivityTrace } from '@/core/studio/liveTrace'
import { traceAdvice } from '@/core/studio/liveTrace'
import { activityNarrative, activityPath, stageResults } from '@/core/studio/activityPath'
import {
  cases,
  resolveInteraction,
  type CaseId,
  type InteractionInput,
  type Product,
} from '@/core/studio/interaction'
import type { PlayResult } from '@/core/studio/play'

export type ActivityExplanation = {
  scope: string
  answer: string
  facts: string[]
  next: string
  revision: string
}
export function activityQuestion(text: string) {
  const q = text.trim()
  if (/^explain the selected live replay\b/i.test(q)) return 'live'
  if (
    /^(?:explain the selected play test\b|(?:why did(?:n['’]?t)?|why was|what happened (?:in|during)) (?:this|that|the|my) (?:play test|purchase|checkout|order|test|sale)\b)/i.test(
      q
    )
  )
    return 'play'
  if (
    /^(?:explain this (?:overview|map|logic|database|interface|prompts|assets) selection\b|(?:explain|describe) (?:my|the|this) (?:shop|activity|menu|selection)[.!?]?$)/i.test(
      q
    )
  )
    return 'selection'
}

const nextCheck: Partial<Record<CaseId, string>> = {
  full: 'Try Exact cash with space in the bag. Compare the wallet and item count.',
  low: 'Try Exact cash. The same price should be accepted when the wallet has enough money.',
  sold: 'Check the stock limit in Products. Test again on a copy with stock available.',
  exact: 'Try Too little cash and Full bag. Neither should change the wallet.',
  receipt: 'Retry the receipt on a private test server and confirm one charge and one item.',
  recovery: 'Compare the original order, wallet and bag before resolving the pending payment.',
  queue: 'Check the saved order ID after restart and make sure the receipt appears only once.',
  role: 'Check the allowed job, then try again with a matching character.',
  closed: 'Review the UTC opening hours and compare an order during an open hour.',
  far: 'Check the location height and radius in Map & Zones. Verify the ground height in game.',
}

export function explainActivity(
  kind: NonNullable<ReturnType<typeof activityQuestion>>,
  input: InteractionInput,
  product: Product | undefined,
  revision: string,
  report: PlayResult | undefined,
  rows: ActivityTrace[],
  problems: string[]
): ActivityExplanation {
  const { design: d, framework, resource } = input
  const { location, destination, prompt } = resolveInteraction(input)
  const facts: string[] = []
  const answer = (scope: string, answer: string, next: string) => ({ scope, answer, next, facts, revision })
  if (kind === 'live') {
    const id = rows.at(-1)?.requestId
    const replay = rows.filter((row) => row.resource === resource && row.requestId === id)
    if (!replay.length)
      return answer(
        'Live replay',
        'There is no matching action to explain.',
        'Choose a player action from Live action replay.'
      )
    if (replay.some((row) => row.revision !== revision))
      return answer(
        'Earlier live replay',
        'This request includes a different version of the activity.',
        'Save and reload the intended version on a test server, then record the action again.'
      )
    facts.push(
      'Request ' + id,
      ...replay.slice(-20).map((row) => [row.time, row.side, row.stage, row.code].join(' · '))
    )
    return answer(
      'Live replay',
      traceAdvice(replay),
      'Verify the actual player result separately. A trace alone cannot confirm the final account balance.'
    )
  }
  if (kind === 'play') {
    if (!report || report.product !== product?.id || report.revision !== revision)
      return answer(
        'Play tests',
        'I have no current test for this selection.',
        'Choose a situation and press Run test, then ask again.'
      )
    const title = cases.find(([id]) => id === report.id)?.[1]
    const observed = stageResults(report, resource, revision)
    const failed = report.result.evidence?.checks.find((check) => !check.passed)
    for (const effect of report.effects ?? []) facts.push(effect.label + ' · ' + effect.value)
    if (failed) facts.push('Expected ' + failed.expected, 'Observed ' + failed.observed)
    for (const [stage, codes] of observed) facts.push(stage + ' · ' + codes.join(', '))
    const status = report.passed
      ? 'The simulation matched the selected situation.'
      : 'The simulation missed an expected result.'
    const next = report.passed
      ? (nextCheck[report.id] ?? 'Try another situation and check the same action in a private session.')
      : 'Expand Observed checks and start with the first failed assertion.'
    return answer(
      'Simulation · ' + title + ' · ' + product?.label,
      report.summary + ' ' + status,
      next + ' Live gameplay is untested.'
    )
  }
  if (location) facts.push(`${location.label} · ${location.x}, ${location.y}, ${location.z}`)
  if (prompt)
    facts.push(
      [
        prompt.mode === 'hold'
          ? 'Hold ' + prompt.keyHint + ' for ' + prompt.holdMs + ' ms'
          : 'Tap ' + prompt.keyHint,
        prompt.label,
      ].join(' · ')
    )
  const path = activityPath(d, framework, product)
  if (!['zone', 'delivery'].includes(d.recipe)) facts.push('Menu event · ' + d.callback)
  facts.push(...path.steps.map((row) => row.side + ' · ' + row.label))
  const check =
    problems[0] ||
    (report?.revision === revision && report.product === product?.id
      ? 'Open Play tests to check the recorded results. Test privately before sharing.'
      : 'Choose a situation under Play tests to see the actual simulated response.')
  return answer('Design · ' + resource, activityNarrative(d, framework, product, destination?.label), check)
}
