import { beforeEach, it, expect } from 'vitest'
import { visualOperation } from './visual'
import { readPriceChange, quoteIntent } from './quote'
import { compiledActivity, interaction, startActivity } from '@/composables/useResourceProject'
import { createPlacement } from '@/core/studio/places'
import { mapFeatures } from '@/components/map/mapStudioModel'

beforeEach(() => startActivity('river-bakery', 'shop', 'standalone'))
it('previews a linked change, checks the active revision and undoes the same operation', () => {
  const before = compiledActivity.value!.revision
  const proposal = visualOperation('Change the price of Lantern Oil from $8 to $9.')
  expect(proposal?.description).toContain('catalog')
  expect(compiledActivity.value!.revision).toBe(before)
  const undo = proposal!.apply()
  expect(interaction.value!.products.map((p) => p.price)).toEqual([5, 2, 9])
  expect(compiledActivity.value!.revision).not.toBe(before)
  expect(() => proposal!.apply()).toThrow('design changed')
  undo()
  expect(compiledActivity.value!.revision).toBe(before)
})
it('leaves later manual edits alone after a move', () => {
  const move = visualOperation('Move the counter to -220.4, 340.5, 66')!
  const revert = move.apply()
  expect(mapFeatures.value.find((p) => p.id === interaction.value!.locationId)).toMatchObject({
    x: -220.4,
    y: 340.5,
    z: 66,
  })
  interaction.value!.products[0].price = 7
  expect(revert).toThrow('draft changed')
})
it('compiles a detached move including the shopkeeper and returns them both on undo', () => {
  const point = mapFeatures.value.find((p) => p.kind === 'blip' && p.id === interaction.value!.locationId)!
  if (point.kind !== 'blip') throw Error('Test requires a point')
  mapFeatures.value.push(createPlacement(point, 'ped', 'market_helper', 90))
  const previous = JSON.parse(JSON.stringify(mapFeatures.value))
  const request = visualOperation('Place the prompt at 120, 220, 63')!
  expect(mapFeatures.value).toEqual(previous)
  expect(request.preview!.matches()).toBe(false)
  const undo = request.apply()
  expect(mapFeatures.value.at(-1)).toMatchObject({ x: 120, y: 220, z: 63 })
  expect(request.preview!.matches()).toBe(true)
  undo()
  expect(mapFeatures.value).toEqual(previous)
})

it('refuses to apply to another project, a stale amount or a hypothetical change', () => {
  const change = visualOperation('Set bread to $3')!
  startActivity('sunrise', 'shop', 'standalone')
  expect(() => change.apply()).toThrow('design changed')
  expect(() => visualOperation('Change bread from $6 to $3')).toThrow('now costs')
  expect(readPriceChange('Do not change bread to $3')).toBeUndefined()
  expect(readPriceChange('How can I change bread to $3?')).toBeUndefined()
  expect(quoteIntent('Exactly $5 is rejected. Make the smallest fix and check $4, $5 and $6.')).toEqual({
    kind: 'boundary',
  })
  expect(readPriceChange('Set the counter to 23, 56, 78')).toBeUndefined()
  expect(readPriceChange('Set bread to $3.50')).toBeUndefined()
})
