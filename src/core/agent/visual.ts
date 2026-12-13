import {
  filesSignature,
  interaction,
  promptItems,
  resourcePath,
  resourceName,
  assembledFiles,
} from '@/composables/useResourceProject'
import { mapFeatures } from '@/components/map/mapStudioModel'
import { flowNodes } from '@/components/flow/flowModel'
import { nuiDesignWidgets } from '@/components/nui/nuiDesignerModel'
import { previewActivity, relocate } from './activityProof'
import { readPriceChange } from './quote'
import { revision } from '@/core/studio/literals'
import { connectPrompt, followsActivity } from '@/core/studio/promptLinks'
import { isMenu } from '@/core/studio/interaction'

export type VisualChange = {
  title: string
  description: string
  apply: () => () => void
  preview?: ReturnType<typeof previewActivity>
  current: () => boolean
}
const identity = () => JSON.stringify([resourcePath.value, resourceName.value, revision(filesSignature.value)])
function proposed(
  title: string,
  description: string,
  change: () => void,
  revert: () => void,
  preview?: VisualChange['preview']
): VisualChange {
  const before = identity()
  const design = interaction.value
  const problems = new Set(assembledFiles.value.errors)
  const current = () => identity() === before && design === interaction.value
  return {
    title,
    description,
    preview,
    current,
    apply() {
      if (!current()) throw new Error('The design changed. Preview the change again.')
      try {
        change()
        const problem = assembledFiles.value.errors.find((msg) => !problems.has(msg))
        if (problem) throw new Error(problem)
        if (preview && !preview.matches())
          throw new Error('The generated files differ from the proposal. Preview it again.')
        if (before === identity()) throw new Error('No draft setting changed. Check the selected item.')
      } catch (error) {
        revert()
        throw error
      }
      const after = identity()
      return () => {
        if (identity() !== after || design !== interaction.value)
          throw new Error('The draft changed. Reopen that setting to avoid undoing a newer edit.')
        revert()
      }
    },
  }
}

/** Explicit requests only. A typed operation uses the identical fields as the editor. */
export function visualOperation(request: string): VisualChange | undefined {
  const text = request.split('My question: ').at(-1)?.trim() ?? ''
  const d = interaction.value
  const price = readPriceChange(text)
  if (d && price) {
    if (d.recipe === 'dialogue' || d.recipe === 'zone')
      throw new Error('This activity does not charge the player.')
    if (price.price > 1000000) throw new Error('Use a whole amount up to $1,000,000.')
    const items = d.products.filter((p) =>
      [p.label, p.item, p.id].some((x) => x.toLowerCase() === price.product)
    )
    if (items.length !== 1) throw new Error('Choose a single product by its item ID.')
    const row = items[0]
    const old = row.price
    if (price.price === old) throw new Error(row.label + ' is already $' + old + '. No change needed.')
    if (price.from !== undefined && old !== price.from)
      throw new Error(row.label + ' now costs $' + old + '. Check the current price first.')
    return proposed(
      'Change ' + row.label + ' from $' + old + ' to $' + price.price + '?',
      d.recipe === 'delivery'
        ? 'This changes the payment for a completed delivery.'
        : 'This updates the catalog and displayed price. Other products keep their prices.',
      () => {
        row.price = price.price
      },
      () => {
        row.price = old
      },
      previewActivity((input) => {
        input.design.products.find((p) => p.id === row.id)!.price = price.price
      }, row.id)
    )
  }
  const coords = text.match(
    /^(?:move|place|set) (?:the )?(?:shop|counter|prompt|location) (?:to|at) (?:vector3\()?\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\)?[.!]?$/i
  )
  if (coords && d) {
    const point = mapFeatures.value.find((p) => p.id === d.locationId)
    if (!point || point.kind !== 'blip' || point.source)
      throw new Error('Choose an editable Studio location or open the linked coordinates on the map.')
    const [x, y, z] = coords.slice(1).map(Number)
    if (![x, y, z].every((n) => Number.isFinite(n) && Math.abs(n) < 100000))
      throw new Error('Enter three valid world coordinates.')
    const previous = { x: point.x, y: point.y, z: point.z }
    return proposed(
      'Move ' + point.label + '?',
      `${point.x}, ${point.y}, ${point.z} → ${x}, ${y}, ${z}. This moves the prompt and its distance check.`,
      () => Object.assign(point, { x, y, z }),
      () => Object.assign(point, previous),
      previewActivity((input) => relocate(input, { x, y, z }))
    )
  }
  const link = text.match(/^connect (?:the )?(button|prompt) ["']?([\w .-]+?)["']? to (?:the )?([\w:. -]+)$/i)
  if (link) {
    const label = link[2].trim().toLowerCase()
    const target = link[3].trim().replace(/\.$/, '')
    if (link[1].toLowerCase() === 'prompt') {
      const action = /^(?:open )?(?:shop )?menu$/i.test(target)
        ? 'menu'
        : /^(?:start )?(?:delivery )?job$/i.test(target)
          ? 'job'
          : undefined
      if (!action) throw new Error('Choose Open menu, Start job or set a custom event in Prompts.')
      const prompts = promptItems.value.filter(
        (p) => p.id.toLowerCase() === label || p.label.toLowerCase() === label
      )
      if (prompts.length !== 1) throw new Error('Specify the exact prompt name or ID.')
      if (action === 'job' && d?.recipe !== 'delivery')
        throw new Error('Choose a delivery job or use Custom event in Prompts.')
      if (action === 'menu' && !(d ? isMenu(d.recipe) : nuiDesignWidgets.value.length))
        throw new Error('Create a menu before connecting this prompt.')
      const p = prompts[0]
      if (p.id === d?.promptId)
        throw new Error('This activity needs its current action. Choose an extra prompt.')
      const before = { ...p }
      const next = { ...p }
      connectPrompt(next, action, d)
      if (next.action === p.action && next.event === p.event && next.locationId === p.locationId)
        throw new Error('That prompt is already connected.')
      const name = action === 'job' ? 'Start job' : 'Open menu'
      const place = followsActivity(next, d) && mapFeatures.value.find((f) => f.id === d?.locationId)
      return proposed(
        name + ' from ' + p.label + '?',
        (p.event || p.action || 'Custom event') +
          ' → ' +
          name +
          (place && place.kind === 'blip' ? ' at ' + place.label : ''),
        () => connectPrompt(p, action, d),
        () => {
          for (const key of ['action', 'event', 'locationId'] as const) if (!(key in before)) delete p[key]
          Object.assign(p, before)
        }
      )
    }
    const widgets = nuiDesignWidgets.value.filter(
      (w) => w.type === 'button' && [w.id, w.name, w.text].some((x) => x?.toLowerCase() === label)
    )
    if (
      widgets.length !== 1 ||
      flowNodes.value.filter((n) => n.kind === 'trigger_nui' && n.config.callbackName === target).length !== 1
    )
      throw new Error('Choose one button and an existing NUI action in Logic.')
    const widget = widgets[0],
      old = widget.callbackName
    return proposed(
      'Connect ' + widget.name + '?',
      (old || 'Unassigned') + ' → ' + target,
      () => {
        widget.callbackName = target
      },
      () => {
        widget.callbackName = old
      }
    )
  }
}
