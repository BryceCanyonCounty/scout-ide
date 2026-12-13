import { beforeEach, it, expect } from 'vitest'
import {
  startActivity,
  interaction,
  addPromptRow,
  customPrompts,
  promptItems,
  localPromptEvents,
  assembledFiles,
  exportStudioDesign,
  importStudioDesign,
  promptIssues,
} from '@/composables/useResourceProject'
import { mapFeatures } from '@/components/map/mapStudioModel'
import { visualOperation } from '@/core/agent/visual'
import { connectPrompt } from './promptLinks'
import { promptConflicts } from './interaction'

beforeEach(() => startActivity('letters', 'delivery', 'standalone'))
it('uses stable distinct IDs, round-trips and leaves an existing draft alone on malformed input', () => {
  addPromptRow()
  addPromptRow()
  expect(new Set(promptItems.value.map((p) => p.id)).size).toBe(3)
  const saved = exportStudioDesign([], false)
  const bad = JSON.parse(saved)
  bad.prompts.items[2].action = 'missing'
  expect(importStudioDesign(JSON.stringify(bad))).toBe(false)
  expect(exportStudioDesign([], false)).toEqual(saved)
  expect(importStudioDesign(saved)).toBe(true)
  expect(exportStudioDesign([], false)).toEqual(saved)
})
it('links a prompt to the actual job, moves it with pickup and keeps manual events separate', () => {
  addPromptRow()
  addPromptRow()
  const [one, two] = customPrompts.value
  two.action = 'event'
  two.event = 'letters:check'
  expect(localPromptEvents.value).toEqual(['letters:check'])
  const first = interaction.value!.locationId
  interaction.value!.locationId = 'post-office'
  expect(promptItems.value[0].locationId).toBe('post-office')
  expect(one.locationId).toBe('post-office')
  expect(two.locationId).toBe(first)
})
it('flags the delivery key at both stops and compares hashes numerically', () => {
  addPromptRow()
  const p = customPrompts.value[0]
  p.locationId = interaction.value!.destinationId
  p.controlHash = promptItems.value[0].controlHash.toLowerCase()
  expect(promptConflicts(promptItems.value, mapFeatures.value, interaction.value)[0]).toContain('both use G')
  expect(promptIssues.value.join(' ')).toContain('same place')
})
it('proposes a typed delivery, removes the old event and exactly restores it on undo', () => {
  addPromptRow()
  const p = customPrompts.value[0]
  p.label = 'Collect'
  p.action = 'event'
  p.event = 'letters:later'
  p.locationId = interaction.value!.destinationId
  const before = exportStudioDesign([], false)
  const change = visualOperation('Connect prompt Collect to Start job')!
  expect(exportStudioDesign([], false)).toEqual(before)
  const undo = change.apply()
  expect(assembledFiles.value.clientLua).toContain("'letters:startDelivery'")
  expect(assembledFiles.value.clientLua).not.toContain('letters:later')
  expect(assembledFiles.value.errors).toEqual([])
  expect(p.locationId).toBe(interaction.value!.locationId)
  undo()
  expect(exportStudioDesign([], false)).toEqual(before)
})
it('never silently creates a listener for a missing menu or job', () => {
  addPromptRow()
  const p = customPrompts.value[0]
  connectPrompt(p, 'menu', interaction.value)
  expect(promptIssues.value[0]).toContain('enable a menu')
  startActivity('market', 'shop')
  addPromptRow()
  const custom = customPrompts.value[0]
  custom.action = 'job'
  expect(promptIssues.value[0]).toContain('delivery job')
  expect(() => visualOperation('Connect prompt New Action to start job')).toThrow('delivery job')
  connectPrompt(custom, 'display', interaction.value)
  expect(promptIssues.value).toEqual([])
  expect(assembledFiles.value.clientLua).not.toContain('market:prompt:' + custom.id)
})
