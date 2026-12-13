import { afterEach, describe, it, expect } from 'vitest'
import { activityPath, stageResults, stageSource } from './activityPath'
import {
  activityTrace,
  clearReplays,
  clearTraces,
  latestMark,
  recordTraces,
  replayRows,
  replaySelection,
  traceAdvice,
} from './liveTrace'
import { compileInteraction } from './compiler'
import { createRecipe, recipes } from './interaction'
import type { PlayResult } from './play'

describe('Logic steps', () => {
  for (const recipe of recipes)
    it(recipe.label + ' links each step to its own generated runtime', () => {
      const { design, points, prompt } = createRecipe(recipe.id)
      const compiled = compileInteraction({
        resource: 'test',
        framework: 'standalone',
        driver: 'oxmysql',
        design,
        points,
        prompts: [prompt],
      })
      const path = activityPath(design, 'standalone', design.products[0])
      expect(path.steps.length).toBeGreaterThan(1)
      for (const { stage } of path.steps) expect(stageSource(stage, compiled)?.line, stage).toBeGreaterThan(0)
      const includes = (name: string) => path.steps.some((s) => s.stage === name)
      expect(includes('grant')).toBe(recipe.id === 'shop' || recipe.id === 'craft')
      expect(includes('charge')).toBe(['shop', 'rental', 'craft'].includes(recipe.id))
    })
  it('keeps quote, purchase and response separate for delegated orders', () => {
    const { design, points, prompt } = createRecipe()
    const compiled = compileInteraction({
      resource: 'test',
      framework: 'feather',
      driver: 'oxmysql',
      design,
      points,
      prompts: [prompt],
    })
    const path = activityPath(design, 'feather')
    expect(path.steps.map((s) => s.stage)).toEqual(['menu', 'submit', 'quote', 'match', 'checkout', 'reply'])
    for (const s of path.steps) expect(stageSource(s.stage, compiled)?.side).toBe('client')
  })
  it('does not highlight a different script, a registration or a stale observation', () => {
    const trace = (name: string, stage: string, revision = 'current', kind = 'local') => ({
      kind,
      name: name + ':scout:trace',
      args: [{ stage, revision, resource: name, code: 'seen' }],
    })
    const observations = [
      trace('test', 'validate'),
      trace('other', 'grant'),
      trace('test', 'charge', 'old'),
      trace('test', 'refund', 'current', 'register'),
    ]
    const result = { result: { evidence: { observations } } } as PlayResult
    expect([...stageResults(result, 'test', 'current')]).toEqual([['validate', ['seen']]])
  })
})
describe('Replays', () => {
  afterEach(clearTraces)
  it('keeps the selected action for Scout, separates scripts, and clears only the requested replays', () => {
    const event = (
      seq: number,
      resource: string,
      requestId: string,
      stage: string,
      code: string,
      at = seq
    ) => ({
      timestamp: '10:02',
      source: 'server',
      level: 'info',
      seq,
      message: 'scout-activity:' + JSON.stringify({ resource, requestId, stage, code, at, revision: '1234' }),
    })
    recordTraces([], 'trial')
    recordTraces(
      [
        event(101, 'a', 'first', 'receipt', 'pending', 1),
        event(102, 'a', 'first', 'receipt', 'synchronized', 3),
        event(103, 'b', 'first', 'response', 'full'),
        event(104, 'a', 'first', 'response', 'complete', 2),
        event(105, 'a', 'second', 'response', 'low'),
      ],
      'trial'
    )
    expect(traceAdvice(replayRows('a'))).toContain('little money')
    replaySelection.value = { resource: 'a', requestId: 'first' }
    expect(replayRows('a').map((r) => r.code)).toEqual(['pending', 'complete', 'synchronized'])
    expect(traceAdvice(replayRows('a'))).not.toContain('waiting to retry')
    expect(traceAdvice(replayRows('b'))).toContain('carry')
    latestMark.value = { x: 1, y: 2, z: 3, heading: 4, time: '10:02' }
    clearReplays('a')
    expect(activityTrace.value.map((r) => r.resource)).toEqual(['b'])
    expect(replaySelection.value).toBeNull()
    expect(latestMark.value?.x).toBe(1)
  })
})
