import type { AgentToolTrace } from '@/composables/useBackend'
import type { Proof } from './quote'

export type RunRecord = {
  elapsedMs: number
  firstUsefulMs?: number
  scope: 'all' | 'focused' | 'structured' | 'chat'
  model: string
  revision?: string
  versions: Record<string, string>
}
export type TeachingTurn = {
  mode?: 'plan' | 'build' | 'auto'
  content: string
  metrics?: RunRecord
  proof?: Proof
  wasPlanMode?: boolean
  reviewOutcome?: string
  traces?: AgentToolTrace[]
  checkpoints?: { path: string }[]
}
const privateLine =
  /(?:authorization|cookie|set[-_ ]?token|token\b|bearer|password|passwd|secret|api[-_ ]?key|webhook|licen[sc]e|private key|mysql[_ ]connection|(?:sk|gh[opusr])[-_][\w-]{8,}|AIza[\w-]{12,}|eyJ[\w-]+\.[\w.-]+)/i
// Only a first pass. Text inclusion is explicit and requires local review of the exact example.
export function scrubExample(input: string) {
  return input
    .replace(/\r/g, '')
    .split('\n')
    .map((line) =>
      privateLine.test(line)
        ? '[private line removed]'
        : line
            .replace(/\b[a-z]+:\/\/[^\s)]+/gi, '[link]')
            .replace(/(?:[a-z]:[\\/]|\\\\|\/(?:Users|home|var|mnt|tmp)\/)[^\r\n]*/gi, '[local path]')
            .replace(/\b(?:steam|discord|fivem|xbl|live):\w+/gi, '[player]')
            .replace(/[^\s@]+@[^\s@]+\.[^\s]+/g, '[email]')
            .replace(/\b(?:\d{1,3}\.){3}\d{1,3}(?::\d+)?\b/g, '[address]')
            .replace(/\b[\w-]{34,}\b/g, '[identifier]')
    )
    .join('\n')
    .slice(0, 10000)
}
const METADATA = new Set([
  'read_file',
  'search_workspace',
  'write_file',
  'edit_file',
  'check_action',
  'lint_lua_file',
  'simulate_lua',
  'redlookup_search',
  'discover_tools',
])
const safeId = (id?: string) => (id && /^[\d.]{1,40}$/.test(id) ? id : undefined)
export function trainingExample(
  question: string,
  turn: TeachingTurn,
  includeText: boolean,
  assessment: string,
  correction: string,
  undone = false
) {
  const files = new Map<string, string>()
  const file = (name: string) => {
    const key = name.replace(/\\/g, '/').toLowerCase()
    if (!files.has(key))
      files.set(key, 'file-' + (files.size + 1) + (key.match(/\.(lua|html|sql|css|js|json)$/)?.[0] ?? ''))
    return files.get(key)
  }
  const steps = (turn.traces ?? []).map((t) => {
    const name = METADATA.has(t.tool) ? t.tool : 'other'
    let request: Record<string, unknown> | undefined
    if (name !== 'other') {
      try {
        const args = JSON.parse(t.args)
        request = {}
        if (typeof args.path === 'string') request.file = file(args.path)
        if (includeText) {
          for (const key of ['target', 'replacement', 'kind', 'side', 'name', 'args', 'query']) {
            if (typeof args[key] === 'string') request[key] = scrubExample(args[key])
          }
        }
      } catch {
        request = undefined
      }
    }
    return {
      tool: name,
      ok: t.ok,
      request,
      result: includeText && name !== 'other' ? scrubExample(t.summary) : undefined,
      simulation:
        t.observation && name === 'check_action'
          ? {
              staged: t.observation.staged,
              side: t.observation.side === 'client' ? 'client' : 'server',
              files: t.observation.loaded?.map(file),
              observations: t.observation.observations?.length ?? 0,
              output: includeText
                ? scrubExample(JSON.stringify(t.observation.observations, null, 2))
                : undefined,
            }
          : undefined,
    }
  })
  const m = turn.metrics
  return {
    schema: 'scout-example/1',
    purpose: 'local-review',
    assessment,
    mode: turn.mode ?? (turn.wasPlanMode ? 'plan' : 'build'),
    sourceRevision: safeId(m?.revision),
    scope: m?.scope,
    elapsedMs: m?.elapsedMs,
    firstUsefulMs: m?.firstUsefulMs,
    model: includeText && m ? scrubExample(m.model) : undefined,
    frameworks:
      includeText && m
        ? Object.entries(m.versions).map(([k, v]) => [scrubExample(k), scrubExample(v)])
        : undefined,
    decision: undone
      ? 'undone'
      : turn.checkpoints?.length
        ? 'saved'
        : turn.reviewOutcome
          ? 'discarded'
          : 'no-save-record',
    saved: turn.checkpoints?.map((cp) => file(cp.path)) ?? [],
    steps,
    verification: turn.proof
      ? {
          kind: 'studio-simulation',
          revision: safeId(turn.proof.revision),
          verified: turn.proof.verified,
          checks: turn.proof.results.map((r) => ({
            passed: r.passed,
            case: includeText ? scrubExample(r.label) : undefined,
            observed: includeText ? scrubExample(r.observed) : undefined,
          })),
        }
      : undefined,
    request: includeText ? scrubExample(question) : undefined,
    reply: includeText ? scrubExample(turn.content) : undefined,
    correction: includeText && correction.trim() ? scrubExample(correction.trim()) : undefined,
  }
}
