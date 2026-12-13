import { computed, ref, shallowRef, watch } from 'vue'
import { backend, friendlyError, type Diagnostic, type SimResult, type ResourceInfo } from './useBackend'
import {
  projectIndex,
  evidenceParts,
  safeContext,
  inScope,
  versionIn,
  type EditorBuffer,
  type ProjectIndex,
} from '@/core/agent/project'
import { revision } from '@/core/studio/literals'
import { keyOf } from '@/core/editor/documents'

export interface AgentTarget {
  resource?: ResourceInfo | null
  resources?: ResourceInfo[]
  buffers?: EditorBuffer[]
  run?: SimResult | null
  live?: string
  visual?: string
  disk?: number
  visible?: boolean
  local: boolean
  contextKey: string
  activeDiagnostics?: Diagnostic[]
}

export function useAgentProject(target: () => AgentTarget) {
  const project = shallowRef<ProjectIndex | null>(null)
  const loading = ref(false)
  const warning = ref('')
  const omitted = ref<string[]>([])
  const cloudApproved = ref(false)
  const includeFile = ref(true)
  const dirty = computed(
    () =>
      target().buffers?.filter(
        (b) => b.content !== b.savedContent && target().resource && inScope(b.path, target().resource!.path)
      ) ?? []
  )
  const signature = computed(() => [
    target().resource?.path,
    target().disk,
    ...dirty.value.flatMap((b) => [b.path, b.content]),
  ])
  let generation = 0
  async function load() {
    const { resource, buffers = [], resources = [] } = target()
    if (!resource) return null
    const files = await backend.listWorkspaceFiles(resource.path, 20000)
    if (files.length >= 20000)
      throw new Error('This index reached 20,000 files. Narrow the script before checking actions.')
    const versions: Record<string, string> = {}
    for (const dep of resource.dependencies.slice(0, 16)) {
      const item = resources.find((r) => r.name === dep)
      if (item)
        versions[dep] = await backend
          .readFile(item.path + '/fxmanifest.lua')
          .then(versionIn)
          .catch(() => 'version unknown')
    }
    return projectIndex(resource, files, buffers, backend.readFile, versions)
  }
  watch(
    () => target().contextKey,
    () => {
      omitted.value = []
      includeFile.value = true
      cloudApproved.value = false
    },
    { flush: 'sync' }
  )
  watch(
    [signature, () => target().visible],
    (_, prev, onCleanup) => {
      const ticket = ++generation
      if (!prev || prev[0] !== signature.value) project.value = null
      warning.value = ''
      loading.value = false
      if (!target().visible || !target().resource) return
      loading.value = true
      const id = setTimeout(async () => {
        try {
          const result = await load()
          if (ticket === generation) project.value = result
        } catch (e) {
          if (ticket === generation) warning.value = friendlyError(e)
        } finally {
          if (ticket === generation) loading.value = false
        }
      }, 220)
      onCleanup(() => clearTimeout(id))
    },
    { immediate: true }
  )
  const parts = computed(() => {
    const { run, live, visual, activeDiagnostics } = target()
    const items = evidenceParts(project.value, run, activeDiagnostics, live)
    if (visual)
      items.unshift({ key: 'selection', kind: 'map', label: 'Studio selection', content: safeContext(visual) })
    const plan = project.value?.plan
    if (plan?.dirty.length)
      items.push({
        key: 'unsaved',
        kind: 'diagnostics',
        label: 'Unsaved changes',
        content: plan.dirty.map((path) => path + ' · modified in the editor').join('\n'),
      })
    return items
  })
  const enabled = computed(() => target().local || cloudApproved.value)
  const sentParts = computed(() =>
    enabled.value ? parts.value.filter((p) => !omitted.value.includes(p.key)) : []
  )
  function loadPlan() {
    const data = project.value
    if (!data || !sentParts.value.some((p) => p.key === 'manifest')) return
    // File paths are relative to the scoped root. The native file tools validate every read again.
    const buffers: Record<string, string> = {}
    const allowDraft = sentParts.value.some((p) => p.key === 'unsaved')
    if (data.plan.dirty.length && !allowDraft) return
    for (const file of data.plan.dirty) {
      const tab = dirty.value.find((f) => keyOf(f.path) === keyOf(data.plan.resource.path + '/' + file))
      if (!tab || tab.content.length > 200000) return
      buffers[file] = tab.content
    }
    const versions: Record<string, string> = Object.fromEntries(
      [...data.files].map(([k, v]) => [k, revision(v)])
    )
    versions[data.plan.manifest.path] = revision(data.plan.manifest.code)
    return {
      versions,
      client: data.plan.scripts.client.map((s) => s.path),
      server: data.plan.scripts.server.map((s) => s.path),
      revision: data.plan.revision,
      buffers,
      manifest: data.plan.manifest.path,
    }
  }
  return {
    project,
    loading,
    warning,
    parts,
    sentParts,
    omitted,
    includeFile,
    cloudApproved,
    enabled,
    load,
    loadPlan,
  }
}
