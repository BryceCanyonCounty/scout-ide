import { backend, type FileEdit } from '@/composables/useBackend'
import { keyOf } from '@/core/editor/documents'
import { resourcePlan, simulatePlan, type TestAction } from '@/core/studio/simulation'
import type { ProjectIndex } from './project'
import { inScope } from './project'

export interface ReviewResult {
  label: string
  passed: boolean
  detail: string
  stillCurrent?: () => Promise<boolean>
}

type Checker = Pick<typeof backend, 'listWorkspaceFiles' | 'readFile' | 'simulateResource'>

// Re-read the manifest with the selected hunks overlaid. Work in memory until a
// separate, explicitly approved commit verifies the source again on disk.
export async function recheckAction(
  index: ProjectIndex,
  test: TestAction,
  edits: FileEdit[],
  api: Checker = backend
): Promise<ReviewResult> {
  const resource = index.plan.resource
  const label = test.title || test.side + ' ' + test.step.kind + ' ' + test.step.name
  if (edits.some((e) => !inScope(e.path, resource.path)))
    throw Error('The proposed files belong to a different resource.')
  if (!test.step.expect.length) throw Error('The last action has no expected result.')
  const patch = new Map(edits.map((e) => [keyOf(e.path), e]))
  const original = [...index.plan.scripts.client, ...index.plan.scripts.server, index.plan.manifest]
  const content = new Map(original.map((s) => [keyOf(resource.path + '/' + s.path), s.code]))
  for (const edit of edits) {
    const key = keyOf(edit.path)
    if (content.has(key) && content.get(key) !== edit.expected)
      throw Error('The selection is based on different source text. Repeat the review.')
    content.set(key, edit.content)
  }
  // A manifest change can bring a previously unrelated source file into the
  // load order. Verify those bytes again just before applying the proposal.
  async function prepare() {
    const files = await api.listWorkspaceFiles(resource.path, 20000)
    if (files.length >= 20000) throw Error('The file list was incomplete. Check a smaller resource.')
    const paths = new Set(files.map((f) => keyOf(f.path)))
    const additions = edits.filter((e) => e.expected == null && !paths.has(keyOf(e.path)))
    return resourcePlan(
      resource,
      [...files, ...additions],
      [],
      async (path) => content.get(keyOf(path)) ?? (await api.readFile(path))
    )
  }
  const plan = await prepare()
  const stillCurrent = async () => {
    const current = await prepare()
    return (
      current.manifest.code === plan.manifest.code &&
      JSON.stringify(current.scripts) === JSON.stringify(plan.scripts) &&
      JSON.stringify(current.warnings) === JSON.stringify(plan.warnings)
    )
  }
  const included = plan.scripts[test.side].map((s) => s.path)
  const touched = included.filter((p) => patch.has(keyOf(resource.path + '/' + p)))
  const result = await simulatePlan(plan, api.simulateResource, test)
  const checks = result.scope?.sides.flatMap((s) => s.checks) || []
  const conclusions = checks.map((c) => 'Expected ' + c.expected + ' · ' + c.observed)
  if (!checks.length || (result.error && checks.every((c) => c.passed)))
    conclusions.push(result.error || 'No matching action results.')
  const detail = [
    'Proposed revision ' + plan.revision + ' · ' + test.side + ' · ' + included.join(' → '),
    touched.length
      ? 'Edited scripts on this side · ' + touched.join(', ')
      : 'No edited Lua file loaded on this side.',
    ...conclusions,
    ...plan.warnings,
    'Local simulation only. Other handlers and gameplay remain unchecked.',
  ].join('\n')
  return {
    label,
    stillCurrent,
    passed: result.ok && checks.length === test.step.expect.length && checks.every((c) => c.passed),
    detail,
  }
}
