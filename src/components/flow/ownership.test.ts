import { expect, it } from 'vitest'
import { assembledFiles, startActivity, scoutManifestPatch } from '@/composables/useResourceProject'
import { compileFlowGraph, createFlowNode, flowNodes, flowEdges } from './flowModel'
import { parseFlowFromLua } from './luaFlowImport'

it('keeps approval events local, with a separate network request name', () => {
  const trigger = createFlowNode('trigger_command')
  const grant = createFlowNode('fw_item')
  const edges = [{ id: 'wire', from: trigger.id, to: grant.id }]
  const make = (nodes = [trigger, grant]) => compileFlowGraph(nodes, edges, 'vorp', 'oxmysql', 'bakery')
  const policy = make().policies[0]
  const handlers = (fn: string) =>
    parseFlowFromLua(
      fn + "('" + policy + "',function(src,id,decide) decide(false) end)",
      'server/main.lua',
      'main.lua'
    ).nodes
  expect(make([trigger, grant, ...handlers('AddEventHandler')]).issues).toHaveLength(0)
  const invalid = make([trigger, grant, ...handlers('RegisterNetEvent')])
  expect(invalid.issues[0].message).toContain('local server handler')
  expect(invalid.serverLua).not.toContain('RegisterNetEvent')
  trigger.config.serverEvent = policy
  expect(make().issues[0].message).toContain('approval')
})

it('checks both sides of generated handlers against the connected interaction', () => {
  startActivity('orchard', 'shop', 'standalone')
  const trigger = createFlowNode('trigger_command')
  const action = createFlowNode('act_notify')
  flowNodes.value = [trigger, action]
  flowEdges.value = [{ id: 'link', from: trigger.id, to: action.id }]
  flowNodes.value[0].config.serverEvent = 'orchard:order'
  expect(assembledFiles.value.errors.join(' ')).toContain('orchard:order on the server')
  flowNodes.value[0].config.serverEvent = 'orchard:result'
  expect(assembledFiles.value.errors).toEqual([])
  const local = createFlowNode('trigger_local')
  local.config.localEvent = 'orchard:open'
  flowNodes.value = [local]
  flowEdges.value = []
  expect(assembledFiles.value.errors.join(' ')).toContain('orchard:open on the client')
})
it('never infers a dependency from player-facing text', () => {
  startActivity('orchard', 'shop', 'standalone')
  const trigger = createFlowNode('trigger_command')
  const action = createFlowNode('act_notify')
  action.config.message = 'No exports.badmod here'
  flowNodes.value = [trigger, action]
  flowEdges.value = [{ id: 'link', from: trigger.id, to: action.id }]
  expect(assembledFiles.value.clientLua).toContain('exports.badmod')
  expect(assembledFiles.value.fxmanifest).not.toContain('badmod')
  expect(scoutManifestPatch("game 'rdr3'")).not.toContain('badmod')
})
it('compares imported handlers by target side regardless of import order', () => {
  const { nodes } = parseFlowFromLua(
    "RegisterNetEvent('shop:visit',function() print('visit') end)",
    'server/main.lua',
    'main.lua'
  )
  const trigger = createFlowNode('trigger_command')
  trigger.config.serverEvent = 'shop:visit'
  expect(nodes[0]?.side).toBe('server')
  for (const input of [
    [...nodes, trigger],
    [trigger, ...nodes],
  ]) {
    expect(
      compileFlowGraph(input, [], 'standalone', 'oxmysql', 'shop')
        .issues.map((i) => i.message)
        .join(' ')
    ).toContain('already owns shop:visit')
  }
  nodes[0].side = 'client'
  expect(compileFlowGraph([trigger, ...nodes], [], 'standalone', 'oxmysql', 'shop').issues).toEqual([])
  nodes[0].config.eventName = 'shop:visit:response'
  expect(compileFlowGraph([trigger, ...nodes], [], 'standalone', 'oxmysql', 'shop').issues).toHaveLength(1)
})
