import { it, expect } from 'vitest'
import { activityQuestion, explainActivity } from './explainActivity'
import { createRecipe, type InteractionInput } from '@/core/studio/interaction'
import type { ActivityTrace } from '@/core/studio/liveTrace'
import type { PlayResult } from '@/core/studio/play'
import type { SimResult } from '@/composables/useBackend'

const { design, prompt, points } = createRecipe('shop')
const input: InteractionInput = {
  design,
  resource: 'bakery',
  framework: 'standalone',
  driver: 'oxmysql',
  points,
  prompts: [prompt],
}
const bread = design.products[0]
const test: PlayResult = {
  id: 'full',
  product: bread.id,
  revision: 'v2',
  passed: true,
  result: {} as SimResult,
  summary: 'No space in the bag.',
  effects: [{ label: 'Wallet', value: '$5 → $5' }],
}
const row: ActivityTrace = {
  seq: 1,
  at: 1,
  time: '12:00',
  resource: 'bakery',
  requestId: 'order-1',
  revision: 'v2',
  side: 'server',
  stage: 'response',
  code: 'low',
}

it('resolves the local controls and leaves unrelated questions for the model', () => {
  expect(
    activityQuestion('Explain this overview selection, its connections and what still needs testing.')
  ).toBe('selection')
  expect(activityQuestion('Explain the selected play test and what to try next.')).toBe('play')
  expect(activityQuestion('Explain the selected live replay and the first failed step.')).toBe('live')
  expect(activityQuestion('Why is my framework not detected?')).toBeUndefined()
  const answer = explainActivity('selection', input, bread, 'v2', undefined, [], [])
  expect(answer.answer).toContain('take $5')
  expect(answer.facts.join(' ')).toContain('Hold G')
  expect(answer.next).toContain('Play tests')
})
it('does not turn a previous test or a different product into an explanation', () => {
  const matching = explainActivity('play', input, bread, 'v2', test, [], [])
  expect(matching.facts).toContain('Wallet · $5 → $5')
  expect(matching.next).toContain('space in the bag')
  for (const r of [
    { ...test, revision: 'v1' },
    { ...test, product: 'other' },
  ]) {
    const reply = explainActivity('play', input, bread, 'v2', r, [], [])
    expect(reply.facts).toHaveLength(0)
    expect(reply.answer).toContain('no current test')
  }
})
it('isolates the request and resource before diagnosing a server event', () => {
  const other = { ...row, code: 'closed' }
  const replay = explainActivity(
    'live',
    input,
    bread,
    'v2',
    test,
    [{ ...other, resource: 'hotel' }, { ...other, requestId: 'order-0' }, row],
    []
  )
  expect(replay.answer).toContain('too little money')
  expect(replay.facts.join(' ')).not.toContain('closed')
  const mixed = explainActivity('live', input, bread, 'v2', test, [row, { ...row, revision: 'v1' }], [])
  expect(mixed.scope).toBe('Earlier live replay')
  expect(mixed.facts).toHaveLength(0)
})
