import { beforeEach, expect, it, vi } from 'vitest'
import {
  createFlowNode,
  flowNodes,
  sqlTables,
  DEFAULT_SQL_TABLES,
  FLOW_TEMPLATES,
} from '@/components/flow/flowModel'
import { buildFlowFromResource } from '@/components/flow/luaFlowImport'
import { createDefaultWidget, nuiDesignWidgets, NUI_TEMPLATES } from '@/components/nui/nuiDesignerModel'
import { parseSpatialFeaturesFromLua, mapFeatures } from '@/components/map/mapStudioModel'
import {
  author,
  bindExistingResource,
  exportStudioDesign,
  importStudioDesign,
  resetStudioParts,
  scanCoverage,
  startActivity,
  studioDraft,
  recoverStudioDraft,
  resourceName,
  markStudioClean,
  addActivity,
  promptItems,
} from '@/composables/useResourceProject'
import { saveDesign } from '@/core/workspace/studioSave'
import { parseStudioDesign } from './design'

beforeEach(() => startActivity('river-bakery', 'shop'))

it('keeps every working ref and source fingerprint when any piece of a saved project is damaged', () => {
  const row = createFlowNode('trigger_command')
  flowNodes.value = [row]
  sqlTables.value = structuredClone(DEFAULT_SQL_TABLES)
  nuiDesignWidgets.value = [createDefaultWidget('button')]
  const raw = exportStudioDesign([{ rel: 'client.lua', content: '-- bakery' }])
  expect(parseStudioDesign(raw)).toBeTruthy()
  const d = JSON.parse(raw)
  const changed = [
    { ...d, map: { features: [{ ...d.map.features[0], x: '-12' }] } },
    { ...d, map: { features: [{ ...d.map.features[0], source: { fields: { x: null } } }] } },
    { ...d, map: { features: [...d.map.features, ...d.map.features] } },
    { ...d, logic: { nodes: [{ ...row, config: { command: 4 } }], edges: [] } },
    { ...d, logic: { nodes: [{ ...row, config: { columns: 8 } }], edges: [] } },
    { ...d, database: { tables: [{ ...d.database.tables[0], columns: [{ id: 'x', name: 3 }] }] } },
    { ...d, identity: { dbDriver: 'unknown' } },
    { ...d, interface: { widgets: [{ ...d.interface.widgets[0], translations: { es: 4 } }] } },
    { ...d, written: { 'client.lua': false } },
  ]
  for (const broken of changed) {
    author.value = 'Working author'
    expect(importStudioDesign(JSON.stringify(broken))).toBe(false)
    expect(author.value).toBe('Working author')
    expect(mapFeatures.value[0].id).toBe(d.map.features[0].id)
    expect(flowNodes.value[0].id).toBe(row.id)
  }
})

it('round-trips all built-in menu and flow templates, including legacy number inputs', () => {
  const base = JSON.parse(exportStudioDesign([]))
  for (const template of NUI_TEMPLATES) {
    expect(
      parseStudioDesign(JSON.stringify({ ...base, interface: { widgets: template.build() } })),
      template.id
    ).toBeTruthy()
  }
  for (const template of FLOW_TEMPLATES) {
    expect(parseStudioDesign(JSON.stringify({ ...base, logic: template.build() })), template.id).toBeTruthy()
  }
  const n = createFlowNode('fw_money')
  expect(
    parseStudioDesign(
      JSON.stringify({ ...base, logic: { nodes: [{ ...n, config: { amount: 5 } }], edges: [] } })
    )?.logic.nodes[0].config.amount
  ).toBe('5')
})

it('accepts source locations and action anchors produced by the importers', () => {
  const file = {
    name: 'client.lua',
    path: 'C:/orchard/client.lua',
    content:
      "local spot=vector3(1,2,3)\nRegisterCommand('test',function() TriggerServerEvent('test:buy') end, false)",
  }
  const features = parseSpatialFeaturesFromLua(file.content, file.path, file.name)
  const logic = buildFlowFromResource([file])
  expect(features.length).toBeGreaterThan(0)
  expect(logic.nodes.length).toBeGreaterThan(0)
  expect(
    importStudioDesign(JSON.stringify({ ...JSON.parse(exportStudioDesign([])), logic, map: { features } }))
  ).toBe(true)
})

it('can recover a draft while numeric inputs are empty', () => {
  const draft = studioDraft()!
  const data = JSON.parse(draft.serialized)
  data.map.features[0].x = ''
  data.prompts.items[0].holdMs = ''
  draft.serialized = JSON.stringify(data)
  resetStudioParts()
  expect(importStudioDesign(draft.serialized)).toBe(false)
  expect(recoverStudioDraft(draft)).toBe(true)
  expect(resourceName.value).toBe('river-bakery')
  expect(promptItems.value[0].holdMs).toBe('')
})

it('never writes generated files over an unreadable design, even with general overwrite consent', async () => {
  resetStudioParts()
  bindExistingResource({ name: 'orchard', path: 'C:/orchard', dependencies: [] })
  markStudioClean()
  addActivity('shop')
  const commit = vi.fn(),
    approve = vi.fn(async () => true)
  const save = () =>
    saveDesign('C:/orchard', '/', { read: async () => null, dirty: () => false, approve, commit })
  scanCoverage.value.active = true
  await expect(save()).rejects.toThrow('finish reading')
  scanCoverage.value.active = false
  scanCoverage.value.designIssue = 'The design is damaged.'
  await expect(save()).rejects.toThrow('damaged')
  expect(commit).not.toHaveBeenCalled()
  expect(approve).not.toHaveBeenCalled()
})
