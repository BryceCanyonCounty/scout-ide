import { describe, expect, it } from 'vitest'
import { loadOrder, resourcePlan, simulatePlan, describeRun } from './simulation'
import type { SimResult } from '@/composables/useBackend'

const manifest = `fx_version 'cerulean'
game 'rdr3'
-- client_script "unused.lua"
shared_scripts {'@oxmysql/lib/MySQL.lua','shared.lua'}
client_scripts {'client/*.lua', 'extra.lua'}
server_script('server.lua')
shared_script "after.lua"`
const files = [
  'fxmanifest.lua',
  'unused.lua',
  'shared.lua',
  'client/two.lua',
  'client/one.lua',
  'server.lua',
  'extra.lua',
  'after.lua',
]
const resource = { name: 'morning', path: 'C:\\local\\morning' }
const entries = files.map((p) => ({ path: resource.path + '\\' + p.replaceAll('/', '\\') }))
const read = async (path: string) => (path.endsWith('fxmanifest.lua') ? manifest : 'print(1)')
describe('resource simulation', () => {
  it('includes shared scripts on each side in declaration order without reading dependencies', () => {
    const { order, warnings } = loadOrder(manifest, files)
    expect(order.client).toEqual(['shared.lua', 'client/one.lua', 'client/two.lua', 'extra.lua', 'after.lua'])
    expect(order.server).toEqual(['shared.lua', 'server.lua', 'after.lua'])
    expect(warnings).toHaveLength(1)
    expect(warnings[0]).toContain('oxmysql')
  })
  it('rejects traversal and reports dynamic patterns, empty matches, duplicates and non-Lua', () => {
    const result = loadOrder(
      "client_scripts {'../s.lua','none*.lua','**/*.lua','shared.lua', variable, 'hud.js'}",
      [...files, 'hud.js']
    )
    expect(result.order.client).toContain('client/one.lua')
    expect(result.warnings).toHaveLength(5)
  })
  it('uses the current buffer on both sides and a new revision for every change', async () => {
    const file = { path: entries[2].path, content: 'Shop={tea=12}', savedContent: '' }
    const plan = await resourcePlan(resource, entries, [file], read)
    expect(plan.dirty).toEqual(['shared.lua'])
    expect(plan.scripts.client[0].code).toBe(file.content)
    expect(plan.scripts.server[0].code).toBe(file.content)
    expect((await resourcePlan(resource, entries, [], read)).revision).not.toBe(plan.revision)
  })
  it('keeps both failed and successful side evidence, with the missing simulator capability named', async () => {
    const plan = await resourcePlan(resource, entries, [], read)
    const result = await simulatePlan(
      plan,
      async (_, task) =>
        ({
          logs: [],
          events: [],
          sql_queries: [],
          natives: [],
          timeline: [],
          resmon: { advice: [] },
          evidence: { side: task.side, loaded: ['shared.lua'], checks: [], observations: [] },
          ok: task.side === 'server',
          error: "attempt to call a nil value (global 'UiPromptFake')",
        }) as unknown as SimResult
    )
    expect(result.ok).toBe(false)
    expect(result.scope?.sides).toHaveLength(2)
    expect(describeRun(result)).toContain('UiPromptFake is unavailable')
    expect(describeRun(result)).toContain('server loaded shared.lua')
  })
})
