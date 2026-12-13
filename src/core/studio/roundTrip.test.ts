import { describe, it, expect, vi } from 'vitest'
import { saveDesign } from '@/core/workspace/studioSave'
import {
  bindExistingResource,
  resetStudioParts,
  markStudioClean,
  hasUnsavedChanges,
  assembledFiles,
} from '@/composables/useResourceProject'
import { buildFlowFromResource, canEditStep } from '@/components/flow/luaFlowImport'
import { mapFeatures, parseSpatialFeaturesFromLua, canEditMapField } from '@/components/map/mapStudioModel'
import { flowNodes, flowEdges } from '@/components/flow/flowModel'
import type { FileEdit } from '@/composables/useBackend'

const config = `Config = {
  RewardAmount = 25, -- dollars
  Locations = {
    { name = 'Valentine Outpost', -- keep me
      coords = vector3(-365.4, 791.2, 116.1), radius = 2.8 },
    { name = 'Second', coords = vector3(-365.4, 791.2, 116.1) }
  }
}
`
const server = `RegisterNetEvent('bakery:open', function(id)
  Character.addCurrency(0, Config.RewardAmount)
end)`
function setup(original = config, sv = server) {
  bindExistingResource({ name: 'shop', path: '/shop', dependencies: ['vorp_core'] })
  resetStudioParts()
  const files = new Map([
    ['/shop/config.lua', original],
    ['/shop/server.lua', sv],
    ['/shop/fxmanifest.lua', "shared_script 'config.lua'"],
  ])
  const commit = vi.fn(async (edits: FileEdit[]) => {
    for (const e of edits) files.set(e.path, e.content)
  })
  const io = {
    read: async (p: string) => files.get(p) ?? null,
    dirty: () => false,
    commit,
    approve: async () => false,
    verifyWrites: true,
  }
  const reload = () => {
    const text = files.get('/shop/config.lua')!
    mapFeatures.value = parseSpatialFeaturesFromLua(text, '/shop/config.lua', 'config.lua')
    const graph = buildFlowFromResource(
      Array.from(files, ([path, content]) => ({ path, name: path.split('/').at(-1)!, content }))
    )
    flowNodes.value = graph.nodes
    flowEdges.value = graph.edges
    markStudioClean()
  }
  reload()
  return { files, commit, io, reload }
}
describe('Source ownership', () => {
  it('changes only the two settings, preserves comments, reopens and has a no-op second save', async () => {
    const { files, commit, io, reload } = setup()
    expect(await saveDesign('/shop', '/', io)).toEqual([])
    expect(commit).not.toHaveBeenCalled()
    const f = mapFeatures.value[0]
    if (f.kind !== 'blip') throw Error('no location')
    expect(f.radius).toBe(2.8)
    expect(canEditMapField(f, 'label')).toBe(true)
    f.label = "River's Bakery"
    const money = flowNodes.value.find((n) => n.kind === 'fw_money')!
    expect(money.config.amount).toBe('25')
    money.config.amount = '135'
    expect(await saveDesign('/shop', '/', io)).toEqual(['/shop/config.lua'])
    expect(files.get('/shop/config.lua')).toBe(
      config.replace('25,', '135,').replace('Valentine Outpost', "River\\'s Bakery")
    )
    expect(files.size).toBe(3)
    expect(hasUnsavedChanges.value).toBe(false)
    expect(await saveDesign('/shop', '/', io)).toEqual([])
    expect(commit).toHaveBeenCalledTimes(1)
    reload()
    expect(mapFeatures.value[0]).toMatchObject({ label: "River's Bakery" })
    expect(flowNodes.value.find((n) => n.kind === 'fw_money')?.config.amount).toBe('135')
    expect(assembledFiles.value.configLua).not.toMatch(/^Config\s*=/m)
  })
  it('patches the second duplicate vector without changing dialect or precision elsewhere', async () => {
    const { files, io } = setup(config.replaceAll('vector3', 'vec3'))
    const f = mapFeatures.value[1]
    if (f.kind !== 'blip') throw Error()
    f.z = 108.325
    await saveDesign('/shop', '/', io)
    expect(files.get('/shop/config.lua')).toBe(
      config.replaceAll('vector3', 'vec3').replace('116.1) }', '108.325) }')
    )
    const second = mapFeatures.value[1]
    if (second.kind !== 'blip') throw Error()
    second.label = 'Another'
    await saveDesign('/shop', '/', io)
    expect(files.get('/shop/config.lua')).toContain("name = 'Another'")
  })
  it('does not edit a calculated amount or a duplicate definition', async () => {
    for (const txt of [config.replace('25,', '12 + 13,'), config + 'Config.RewardAmount = 25']) {
      const { commit, io } = setup(txt)
      const money = flowNodes.value.find((n) => n.kind === 'fw_money')!
      expect(canEditStep(money, 'amount')).toBe(false)
      money.config.amount = '99'
      await expect(saveDesign('/shop', '/', io)).rejects.toThrow('view only')
      expect(commit).not.toHaveBeenCalled()
    }
  })
  it('does not write through a stale or declined preview', async () => {
    const { files, commit, io } = setup()
    const f = mapFeatures.value[0]
    if (f.kind !== 'blip') throw Error()
    f.label = 'First'
    expect(await saveDesign('/shop', '/', { ...io, preview: async () => false })).toBeNull()
    expect(hasUnsavedChanges.value).toBe(true)
    files.set('/shop/config.lua', config + '-- changed outside Studio')
    await expect(saveDesign('/shop', '/', io)).rejects.toThrow('changed on disk')
    expect(commit).not.toHaveBeenCalled()
  })
})
