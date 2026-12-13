import {
  activityInput,
  activeProduct,
  assembledFiles,
  assembleStudioActivity,
} from '@/composables/useResourceProject'
import { compileInteraction } from '@/core/studio/compiler'
import { playActivity } from '@/core/studio/activityTests'
import { availableTests, subjectFor } from '@/core/studio/play'
import { resolveInteraction, type InteractionInput, type CaseId } from '@/core/studio/interaction'
import { followAnchor } from '@/core/studio/places'
import { revision } from '@/core/studio/literals'
import type { Effect } from '@/core/studio/purchaseReport'
import type { Run } from './quote'

export type Trial = {
  id: CaseId
  title: string
  summary: string
  effects?: Effect[]
  passed: boolean
  checks: number
}
export type ActivityProof = {
  name: string
  resource: string
  source: string
  candidate: string
  passed: boolean
  trials: Trial[]
}
export const activityRevision = () => revision(JSON.stringify(assembledFiles.value))

export function relocate(input: InteractionInput, coords: { x: number; y: number; z: number }) {
  const location = resolveInteraction(input).location
  if (!location || location.source) throw new Error('Choose a Studio location first.')
  const offset = { x: coords.x - location.x, y: coords.y - location.y, z: coords.z - location.z }
  Object.assign(location, coords)
  // This preview is a plain clone. The actual design has a watcher for these links.
  followAnchor(input.points, location.id, offset)
}

/** Compile and run a detached proposal using the same assembly and callback path as Play tests. */
export function previewActivity(
  change: (input: InteractionInput) => void,
  productId = activeProduct.value?.id
) {
  const current = activityInput.value
  if (!current) throw new Error('Open the activity in Studio first.')
  const input: InteractionInput = JSON.parse(JSON.stringify(current))
  const source = activityRevision()
  change(input)
  const product = subjectFor(
    input,
    input.design.products.find((p) => p.id === productId)
  )
  if (!product) throw new Error('Choose a product in the current activity first.')
  const files = assembleStudioActivity(input)
  const proposed = JSON.stringify(files)
  const candidate = revision(proposed)
  const available = availableTests(input, product)
  const selected =
    input.design.recipe === 'shop' && input.framework !== 'feather'
      ? available.filter(
          ([id]) => ['low', 'exact', 'above', 'sold'].includes(id) && (id !== 'sold' || product.stock === 0)
        )
      : available.slice(0, 3)
  const snapshot = { ...compileInteraction(input), ...files }
  return {
    matches: () => JSON.stringify(assembledFiles.value) === proposed,
    async check(run: Run): Promise<ActivityProof> {
      if (files.errors.length)
        throw new Error('Fix these settings before testing the change. ' + files.errors.join(' '))
      if (!selected.length)
        throw new Error('There is no matching activity check. Try the situation in Play tests.')
      const trials: Trial[] = []
      for (const [id, title] of selected) {
        const report = await playActivity(input, product, id, run, snapshot)
        trials.push({
          id,
          title,
          passed: report.passed,
          summary: report.summary,
          effects: report.effects,
          checks: report.result.evidence?.checks.length ?? 0,
        })
      }
      return {
        name: product.label,
        resource: input.resource,
        source,
        candidate,
        trials,
        passed: trials.every((t) => t.passed && t.checks > 0),
      }
    },
  }
}
