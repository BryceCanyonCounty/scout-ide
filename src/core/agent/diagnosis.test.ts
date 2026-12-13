import { describe, expect, it } from 'vitest'
import { diagnoseRun, inquiry } from './diagnosis'
import { projectIndex } from './project'
import type { SimResult } from '@/composables/useBackend'
import { revision } from '@/core/studio/literals'
import type { RunScope } from '@/core/studio/simulation'

const root = 'C:/River/sunrise'
const resource = { name: 'sunrise', path: root, dependencies: [] }
const scripts: Record<string, string> = {
  'fxmanifest.lua': "shared_script 'special.lua'\nclient_script 'ui.lua'\nserver_script 'pay.lua'",
  'special.lua': 'Settings={ cash=25 }',
  'ui.lua': 'print(Settings.cash)',
  'pay.lua': "print('server')",
}
function load() {
  return projectIndex(
    resource,
    Object.keys(scripts).map((s) => ({ path: root + '/' + s })),
    [],
    async (p) => scripts[p.slice(root.length + 1)]
  )
}
function result(changes: Partial<RunScope> = {}) {
  return {
    ok: false,
    error: "ui.lua:1: attempt to index a nil value (global 'Settings')",
    scope: {
      mode: 'file',
      resource: 'ui.lua',
      root: root + '/ui.lua',
      revision: revision(scripts['ui.lua']),
      order: { client: [], server: [] },
      dirty: [],
      sides: [],
      warnings: [],
      ...changes,
    },
  } as SimResult
}

describe('F5 diagnosis', () => {
  it('does not assume a missing shared setting when a single file ran', async () => {
    const f = diagnoseRun(await load(), result())
    expect(f.answer).toContain('special.lua which defines Settings')
    expect(f.answer).toContain('Whole resource')
    expect(f.facts.join(' ')).toContain('special.lua → ui.lua')
    expect(f.links.map((l) => l.path)).toContain('special.lua')
  })
  it('separates missing, sample and stale runs and a different resource', async () => {
    const index = await load()
    for (const run of [undefined, result({ root: root + '-old/ui.lua' })])
      expect(diagnoseRun(index, run).answer).toContain('first error?')
    expect(diagnoseRun(index, result({ mode: 'sample' })).answer).toContain('example')
    expect(diagnoseRun(index, result({ revision: 'old' })).answer).toContain('changed')
  })
  it('uses observed loads for whole resources', async () => {
    const index = await load()
    const run = result({
      mode: 'resource',
      root,
      revision: index.plan.revision,
      sides: [{ side: 'client', loaded: ['special.lua'], checks: [], observations: [] }],
    })
    const f = diagnoseRun(index, run)
    expect(f.answer).toContain('special.lua was loaded')
    expect(f.facts).toContain('Loaded · client · special.lua')
  })
  it('routes ambiguous errors to an evidence request and preserves editing intents', () => {
    for (const text of ['it went red', 'F5 went red', 'Explain the first failure and what I should try next.'])
      expect(inquiry(text)).toBe('run')
    expect(inquiry('What does this resource do?')).toBe('behavior')
    expect(inquiry('Change the reward amount.')).toBeUndefined()
  })
})
