import type { PromptItem } from '@/composables/useResourceProject'
import type { MapFeature } from '@/components/map/mapStudioModel'
import { isMenu, type Interaction } from './interaction'
import { promptConflicts, type ControlOptions } from './controls'

export type PromptAction = NonNullable<PromptItem['action']>
export const promptEvent = (p: PromptItem, resource: string) =>
  p.event?.trim() || resource + (p.action === 'job' ? ':startDelivery' : ':prompt:' + p.id)

/** Named job events in older projects remain developer-owned. */
export const followsActivity = (p: PromptItem, d?: Interaction | null) =>
  !!d &&
  (p.id === d.promptId ||
    (p.action === 'menu' && isMenu(d.recipe)) ||
    (p.action === 'job' && !p.event?.trim() && d.recipe === 'delivery'))

export function connectPrompt(p: PromptItem, action: PromptAction, d?: Interaction | null) {
  p.action = action
  if (action === 'job') delete p.event
  if (d && followsActivity(p, d)) p.locationId = d.locationId
}

export function isPrompt(value: unknown): value is PromptItem {
  if (!value || typeof value !== 'object') return false
  const p = value as PromptItem
  return (
    !!p.id &&
    [p.id, p.label, p.keyHint, p.controlName, p.controlHash].every((v) => typeof v === 'string') &&
    (p.mode === 'hold' || p.mode === 'tap') &&
    Number.isFinite(p.holdMs) &&
    (p.action === undefined || ['event', 'job', 'menu', 'display'].includes(p.action)) &&
    (p.event === undefined || typeof p.event === 'string') &&
    (p.locationId === undefined || typeof p.locationId === 'string')
  )
}

export function promptErrors(
  prompts: PromptItem[],
  points: MapFeature[],
  d: Interaction | null | undefined,
  hasMenu: boolean,
  style: string,
  controls?:ControlOptions
) {
  const errors = promptConflicts(prompts, points, d,controls)
  const ids = new Set<string>()
  for (const p of prompts) {
    if (ids.has(p.id)) errors.push('Two prompts share an ID. Replace the duplicate before saving.')
    ids.add(p.id)
    if (!p.label.trim()) errors.push('Give every prompt a name players can read.')
    if (p.id === d?.promptId) continue
    if (!/^0x[\da-f]{1,8}$/i.test(p.controlHash) || Number(p.controlHash) === 0)
      errors.push('Choose a valid input for ' + p.label + '.')
    if (p.action === 'menu' && (!hasMenu || (d && !isMenu(d.recipe))))
      errors.push('Create or enable a menu for ' + p.label + '.')
    if (p.action === 'job' && !p.event?.trim() && d?.recipe !== 'delivery')
      errors.push('Choose a delivery job for ' + p.label + ' or select Custom event to call your own job.')
    if (
      p.action !== 'menu' &&
      p.action !== 'display' &&
      p.event?.trim() &&
      !/^[\w:.-]{1,96}$/.test(p.event.trim())
    )
      errors.push(
        'Use letters, numbers, dots, dashes, underscores or a colon in the event for ' + p.label + '.'
      )
    if (followsActivity(p, d) && p.locationId !== d?.locationId)
      errors.push('Link ' + p.label + ' to the same place as ' + d?.title + '.')
    if (p.locationId && !points.some((f) => f.kind === 'blip' && f.id === p.locationId))
      errors.push('Reconnect the location for ' + p.label + '.')
    if (
      style !== 'kibook' &&
      p.mode === 'hold' &&
      !(Number.isInteger(p.holdMs) && p.holdMs >= 100 && p.holdMs <= 30000)
    )
      errors.push('Set the hold time for ' + p.label + ' between 100 and 30,000 ms.')
  }
  return errors
}
