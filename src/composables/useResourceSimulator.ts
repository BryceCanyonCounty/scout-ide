import { ref, watch, type Ref } from 'vue'
import { backend, friendlyError, isTauriRuntime, type ResourceInfo, type SimResult } from './useBackend'
import {
  describeRun,
  resourcePlan,
  runHeadline,
  simulatePlan,
  type PriorRun,
  type Registration,
  type TestAction,
} from '@/core/studio/simulation'
import { registrations } from '@/core/studio/casebook'
import { scrubExample } from '@/core/agent/trainingExample'
import { revision } from '@/core/studio/literals'

type Tab = { kind: string; path: string; name: string; content: string; savedContent: string }

export function useResourceSimulator(options: {
  tabs: Ref<Tab[]>
  active: () => Tab | null
  resource: () => ResourceInfo | null
  selection: () => string
  show: () => void
  toast: (message: string) => void
  ask: (question: string) => void
}) {
  const simResult = ref<SimResult | null>(null)
  const simulating = ref(false)
  const simMode = ref<'resource' | 'file' | 'selection'>('resource')
  let generation = 0
  let scopeRoot = ''
  // Keep short, redacted summaries in this window only. Never feed an older
  // script's messages to the active chat when the user changes files.
  const history = new Map<string, PriorRun[]>()
  let available: { root: string; revision: string; actions: Registration[] } | undefined
  function showResult(result: SimResult) {
    const scope = result.scope
    if (scope) {
      if (scope.mode === 'resource' && scope.sides.length) {
        available = { root: scope.root, revision: scope.revision, actions: registrations(scope) }
      }
      scope.registrations =
        available?.root === scope.root && available.revision === scope.revision
          ? available.actions
          : registrations(scope)
      const key = scope.root
      scope.previous = history.get(key) ?? []
      scope.at = Date.now()
      const row: PriorRun = {
        at: scope.at,
        summary: scrubExample(
          [scope.test?.title || scope.action || scope.mode, runHeadline(result)].join(' · ')
        ).slice(0, 200),
        revision: scope.revision,
        detail: scrubExample(
          result.error ||
            scope.sides.flatMap((s) => s.checks.map((c) => c.expected + ' · ' + c.observed)).join(' / ') ||
            scope.warnings[0] ||
            ''
        ).slice(0, 600),
      }
      history.delete(key)
      history.set(key, [row, ...scope.previous].slice(0, 6))
      if (history.size > 24) history.delete(history.keys().next().value!)
    }
    simResult.value = result
  }
  function invalidate(paths: string[]) {
    const root = simResult.value?.scope?.root || scopeRoot
    if (!root) return
    const norm = (s: string) => s.replace(/\\/g, '/').toLowerCase().replace(/\/+$/, '')
    if (!paths.some((p) => norm(p) === norm(root) || norm(p).startsWith(norm(root) + '/'))) return
    generation++
    if (simResult.value?.scope) simResult.value.scope.stale = true
  }
  watch(
    () => options.tabs.value.map((t) => [t.path, t.content] as const),
    (next, prev) => {
      const old = new Map(prev)
      const changed = next.filter(([p, c]) => old.has(p) && old.get(p) !== c).map(([p]) => p)
      const dirty = simResult.value?.scope?.dirty ?? []
      for (const [p] of prev)
        if (!next.some(([path]) => path === p) && dirty.some((d) => p.replace(/\\/g, '/').endsWith(d)))
          changed.push(p)
      invalidate(changed)
    },
    { flush: 'sync' }
  )

  function askAboutRun(repair = false) {
    if (!simResult.value) return
    const root = simResult.value.scope?.root
    if (!root || (root !== options.resource()?.path && root !== options.active()?.path)) {
      return options.toast('Reopen the script that produced this result before asking Scout.')
    }
    if (repair) return options.ask('Fix the failed menu event check.')
    options.ask(
      `Explain the first failure and what I should try next. Preserve existing files. Use this simulator evidence:\n${scrubExample(describeRun(simResult.value))}`
    )
  }
  async function runSimulator(action?: TestAction) {
    if (simulating.value) return
    const tab = options.active()
    if (!tab || tab.kind !== 'code' || !tab.path.toLowerCase().endsWith('.lua'))
      return options.toast('Open a Lua file to run its resource.')
    const resource = options.resource()
    const mode = action ? 'resource' : simMode.value
    const selected = mode === 'selection' ? options.selection() : ''
    if (mode === 'selection' && !selected.trim())
      return options.toast('Select Lua code first or choose Whole resource.')
    if (action && (!resource || resource.path !== simResult.value?.scope?.root))
      return options.toast('Reopen the resource that registered this action.')
    const id = ++generation
    scopeRoot = mode === 'resource' && resource ? resource.path : tab.path
    simulating.value = true
    simResult.value = null
    options.show()
    try {
      let result: SimResult
      if (mode === 'resource' && resource && isTauriRuntime()) {
        const files = await backend.listWorkspaceFiles(resource.path, 20000)
        if (files.length >= 20000)
          throw new Error(
            'The resource index reached 20,000 files. Choose a smaller resource or test a single file.'
          )
        const plan = await resourcePlan(
          resource,
          files,
          options.tabs.value.filter((t) => t.kind === 'code'),
          backend.readFile
        )
        result = await simulatePlan(plan, backend.simulateResource, action)
      } else {
        const code = selected || tab.content
        result = await backend.simulateLua(tab.path, code)
        result.scope = {
          mode: isTauriRuntime() ? (selected ? 'selection' : 'file') : 'sample',
          root: tab.path,
          resource: tab.name,
          revision: revision(code),
          order: { client: [], server: [] },
          dirty: tab.content === tab.savedContent ? [] : [tab.name],
          sides: [],
          warnings: [
            isTauriRuntime()
              ? 'Only this code ran. Shared files and dependencies were skipped.'
              : 'Browser example only. Run the desktop simulator to execute Lua.',
          ],
        }
      }
      if (result.scope) result.scope.stale = id !== generation
      showResult(result)
    } catch (err) {
      const msg = friendlyError(err)
      options.toast(`Simulation did not run. ${msg}`)
      showResult({
        ok: false,
        error: msg,
        duration_ms: 0,
        logs: [],
        events: [],
        natives: [],
        sql_queries: [],
        timeline: [],
        resmon: {
          estimated_ms: 0,
          rating: 'unknown',
          thread_count: 0,
          wait_zero_ticks: 0,
          min_wait_ms: 0,
          avg_wait_ms: 0,
          native_calls: 0,
          event_calls: 0,
          sql_calls: 0,
          advice: [],
        },
        scope: {
          root: scopeRoot,
          resource: resource?.name ?? tab.name,
          mode,
          revision: 'not loaded',
          order: { client: [], server: [] },
          sides: [],
          dirty: [],
          warnings: ['No execution result.'],
        },
      })
    } finally {
      simulating.value = false
    }
  }
  return { simMode, simulating, simResult, runSimulator, askAboutRun, invalidate }
}
