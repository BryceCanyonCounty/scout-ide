import { describe, it, expect, vi } from 'vitest'
import type { SimResult, FileEdit } from '@/composables/useBackend'
import { actionOutput, type TestAction, type Scenario } from '@/core/studio/simulation'
import { projectIndex } from './project'
import { recheckAction } from './recheck'

const root = 'C:/dev/west'
const resource = { name: 'west', path: root, dependencies: [] }
const test: TestAction = {
  title: 'Buy one loaf',
  side: 'client',
  step: {
    kind: 'nui',
    name: 'buy',
    args: [{ item: 'bread' }],
    expect: [{ kind: 'server', name: 'west:buy', args: ['bread'] }],
  },
}
const manifest = "client_script 'button.lua'"
const file = (name: string, content: string, expected: string | null = null): FileEdit => ({
  path: root + '/' + name,
  expected,
  content,
})

async function setup() {
  const files: Record<string, string> = {
    'fxmanifest.lua': manifest,
    'button.lua': "print('original')",
    'unused.lua': 'Bread=4',
  }
  const listWorkspaceFiles = async () =>
    Object.keys(files).map((name) => ({ name, path: root + '/' + name, rel_path: name, context: 'client' }))
  const readFile = async (path: string) => files[path.slice(root.length + 1)]
  const simulateResource = vi.fn(
    async (_name: string, task: Scenario) =>
      ({
        ok: true,
        duration_ms: 1,
        logs: [],
        events: [],
        natives: [],
        timeline: [],
        sql_queries: [],
        resmon: {},
        evidence: {
          side: task.side,
          loaded: task.scripts.map((s) => s.path),
          action_start: 1,
          observations: [],
          checks: [{ passed: true, action: 'nui buy', expected: 'server west:buy', observed: 'bread' }],
        },
      }) as unknown as SimResult
  )
  const index = await projectIndex(resource, await listWorkspaceFiles(), [], readFile)
  return { index, files, api: { listWorkspaceFiles, readFile, simulateResource } }
}

describe('review the exact proposed resource', () => {
  it('uses the staged load order, including a new file, then detects a concurrent dependency change', async () => {
    const { index, files, api } = await setup()
    const edits = [
      file('fxmanifest.lua', "client_scripts { 'unused.lua', 'fields.lua', 'button.lua' }", manifest),
      file('fields.lua', 'Shop={price=Bread}'),
      file('button.lua', 'print(Shop.price)', files['button.lua']),
    ]
    const result = await recheckAction(index, test, edits, api)
    expect(result.passed).toBe(true)
    expect(api.simulateResource.mock.calls[0]).toEqual([
      'west',
      {
        side: 'client',
        actions: [test.step],
        scripts: [
          { path: 'unused.lua', code: 'Bread=4' },
          { path: 'fields.lua', code: 'Shop={price=Bread}' },
          { path: 'button.lua', code: 'print(Shop.price)' },
        ],
      },
    ])
    expect(files['fxmanifest.lua']).toBe(manifest)
    expect(await result.stillCurrent?.()).toBe(true)
    files['unused.lua'] = 'Bread=9'
    expect(await result.stillCurrent?.()).toBe(false)
  })
  it('rejects a different script, stale hunk or empty expectation before simulating', async () => {
    const { index, api } = await setup()
    const outside = { path: root + '-copy/extra.lua', content: '', expected: null }
    await expect(recheckAction(index, test, [outside], api)).rejects.toThrow('different resource')
    await expect(recheckAction(index, test, [file('button.lua', 'return', 'old')], api)).rejects.toThrow(
      'different source'
    )
    await expect(
      recheckAction(index, { ...test, step: { ...test.step, expect: [] } }, [], api)
    ).rejects.toThrow('no expected result')
    expect(api.simulateResource).not.toHaveBeenCalled()
  })
  it('never credits startup output, missing dispatch records or a different runtime side', () => {
    const reply = { kind: 'client', name: 'west:reply', args: [1, true, 5] }
    const evidence = { side: 'server' as const, checks: [], loaded: ['server.lua'], observations: [reply] }
    expect(actionOutput({ evidence }, 'server')).toEqual([])
    expect(actionOutput({ evidence: { ...evidence, action_start: 1 } }, 'server')).toEqual([])
    expect(actionOutput({ evidence: { ...evidence, action_start: 0 } }, 'client')).toEqual([])
    expect(actionOutput({ evidence: { ...evidence, action_start: 0 } }, 'server')).toEqual([reply])
  })
})
