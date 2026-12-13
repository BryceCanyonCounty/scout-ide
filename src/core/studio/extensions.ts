import { computed, shallowRef } from 'vue'
import type { CaseId } from './interaction'
import type { Installed } from '@/core/workspace/plugins'

type Choice = { id: string; label: string }
export interface StudioAdditions {
  api: 1
  adapters: (Choice & { contract: 1; resource: string })[]
  fields: (Choice & {
    field: 'role' | 'model' | 'ingredient' | 'item'
    choices: { label: string; value: string }[]
  })[]
  actions: (Choice & { event: string })[]
  cases: (Choice & { tests: CaseId[] })[]
}
const enabled = shallowRef<Installed[]>([])
export function updateExtensions(plugins: Installed[]) {
  enabled.value = plugins.filter(
    (p) => p.enabled && p.manifest.studio?.api === 1 && p.manifest.permissions.includes('studio.extend')
  )
}
function list<K extends 'adapters' | 'actions' | 'fields' | 'cases'>(kind: K) {
  type Entry = StudioAdditions[K][number]
  return computed(() =>
    enabled.value.flatMap(({ manifest: m, fingerprint }) => {
      const rows: Entry[] = m.studio?.[kind] ?? []
      return rows.map((r) => ({ ...r, owner: m.name, ref: m.id + '/' + r.id + '@' + fingerprint }))
    })
  )
}
export const studioAdapters = list('adapters')
export const studioActions = list('actions')
export const studioFields = list('fields')
export const studioSuites = list('cases')
export function describeStudio(s?: StudioAdditions) {
  if (!s) return []
  return [
    ...s.adapters.map(
      (a) => 'Player accounts · ' + a.label + ' requires ' + a.resource + ' running on the server'
    ),
    ...s.fields.map((f) => 'Field choices · ' + f.label + ' (' + f.choices.length + ')'),
    ...s.actions.map((a) => 'Logic · ' + a.label + ' sends ' + a.event),
    ...s.cases.map((c) => 'Play tests · ' + c.label + ' (' + c.tests.length + ')'),
  ]
}
