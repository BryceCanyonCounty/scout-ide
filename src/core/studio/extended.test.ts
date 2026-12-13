import { it, expect, describe } from 'vitest'
import { createPlacement, compilePlaces, snap } from './places'
import { activityInput, assembledFiles, startActivity } from '@/composables/useResourceProject'
import { mapFeatures, type BlipItem } from '@/components/map/mapStudioModel'
import { compileSqlSchema, type SqlTableDef } from '@/components/flow/flowModel'
import { schemaProblems, schemaPlan } from './database'
import { activityTrace, recordTraces, latestMark, traceAdvice } from './liveTrace'
import { playActivity } from './activityTests'
import { subjectFor } from './play'
import { createRecipe, isInteraction } from './interaction'
describe('Creator workflows', () => {
  it('checks nested saved activity values before opening a design', () => {
    const { design } = createRecipe('dialogue')
    expect(isInteraction(structuredClone(design))).toBe(true)
    expect(isInteraction({ ...design, appearance: { ...design.appearance, accent: undefined } })).toBe(false)
    expect(isInteraction({ ...design, products: [{ ...design.products[0], answer: {} }] })).toBe(false)
    expect(isInteraction({ ...design, hours: { open: 4 } })).toBe(false)
    expect(isInteraction({ ...design, hours: { open: '', close: 0 } })).toBe(true)
  })
  it('requires the saved state for a reconnect case', async () => {
    for (const recipe of ['rental', 'delivery'] as const) {
      startActivity('journey', recipe)
      const input = activityInput.value!
      const product = input.design.products[0]
      const runner = async () =>
        ({
          ok: true,
          evidence: {
            checks: [{ passed: true }],
            observations: [{ name: 'journey:order', args: [{ productId: product.id, requestId: 'req' }] }],
            loaded: [],
          },
        }) as never
      await expect(
        playActivity(input, product, recipe === 'rental' ? 'lease' : 'reconnect', runner)
      ).rejects.toThrow('no saved progress')
    }
  })
  it('moves related scenery once, exports the right roles and skips unsupported fields', () => {
    startActivity('valley-market', 'shop')
    const origin = mapFeatures.value[0] as BlipItem
    const p = createPlacement(origin, 'prop', 'p_shop_sign01x', 21)
    p.x += 1
    mapFeatures.value.push(p)
    origin.x = 100
    origin.y = 22
    const out = assembledFiles.value
    expect(out.configLua).not.toContain("type = 'blip'")
    expect(out.configLua).toContain("type = 'location'")
    expect(out.clientLua).toContain('p_shop_sign01x')
    expect(out.clientLua).toContain('DeleteEntity')
    expect(mapFeatures.value[1]).toMatchObject({ x: 101, y: 22, heading: 21 })
    expect(snap(12.639, 0.5)).toBe(12.5)
    expect(compilePlaces([origin, { ...p, events: { enter: 'invalid event' } }]).errors).toHaveLength(1)
  })
  it('will not report a zone success if the simulator provides no action evidence', async () => {
    startActivity('entry', 'zone')
    const input = activityInput.value!
    const result = await playActivity(input, subjectFor(input)!, 'enter', async () => ({ ok: true }) as never)
    expect(result.passed).toBe(false)
  })
  it('removes old telemetry on workspace change and rejects incomplete measurements', () => {
    const row = {
      requestId: 'kit',
      at: 2,
      resource: 'shop',
      revision: '123.4',
      stage: 'response',
      code: 'full',
    }
    const logs = [
      {
        seq: 1,
        message: 'scout-activity:' + JSON.stringify(row),
        source: 'server',
        timestamp: '10:01',
        level: 'info',
      },
      {
        seq: 2,
        message: 'scout-mark:{"x":1,"y":2,"z":3,"heading":72}',
        source: 'client',
        timestamp: '10:02',
        level: 'info',
      },
      { seq: 3, message: 'scout-mark:{"x":4}', source: 'client', timestamp: '10:03', level: 'info' },
    ]
    recordTraces(logs, 'a')
    recordTraces(logs, 'a')
    expect(activityTrace.value).toHaveLength(1)
    expect(latestMark.value?.x).toBe(1)
    expect(traceAdvice(activityTrace.value)).toMatch(/carry/)
    recordTraces(logs, 'b')
    expect(activityTrace.value).toHaveLength(0)
    expect(latestMark.value).toBeNull()
  })
})
describe('Schema planning', () => {
  const tables: SqlTableDef[] = [
    {
      id: '2',
      name: 'notes',
      description: 'Notes',
      columns: [
        {
          id: '2',
          name: 'owner',
          type: 'INT',
          index: 'normal',
          references: { table: 'players', column: 'id' },
        },
      ],
    },
    {
      id: '1',
      name: 'players',
      description: 'People',
      columns: [{ id: '1', name: 'id', type: 'INT', primary: true, autoInc: true, notNull: true }],
    },
  ]
  it('sorts FK dependencies, stores indexes, and preserves existing columns and unrelated tables', () => {
    const sql = compileSqlSchema(tables)
    expect(sql.indexOf('`players`')).toBeLessThan(sql.indexOf('`notes`'))
    expect(sql).toContain('FOREIGN KEY (`owner`)')
    expect(sql).toContain('KEY `idx_owner`')
    expect(schemaPlan(tables, sql).changes).toEqual([])
    const plan = schemaPlan(tables, 'CREATE TABLE notes (`legacy` INT);')
    expect(plan.changes.join('\n')).toContain('ADD COLUMN `owner`')
    expect(plan.changes.join('\n')).not.toContain('DROP')
    expect(plan.notes.join(' ')).toContain('legacy')
    expect(plan.rollback.join('\n')).toContain('archive')
  })
  it('rejects mismatched keys and expression defaults', () => {
    const copy = structuredClone(tables)
    copy[0].columns[0].type = 'TEXT'
    copy[0].columns[0].defaultVal = 'default_expression()'
    expect(schemaProblems(copy)).toHaveLength(3)
    expect(compileSqlSchema(copy)).not.toContain('CREATE TABLE')
  })
})
