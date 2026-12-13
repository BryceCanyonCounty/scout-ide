import { shallowRef } from 'vue'
import type { HmrLogLine } from '@/composables/useBackend'

export type ActivityTrace = {
  seq: number
  at: number
  time: string
  resource: string
  revision: string
  requestId: string
  side: string
  stage: string
  code: string
}
export type Mark = { x: number; y: number; z: number; heading: number; time: string }
export const activityTrace = shallowRef<ActivityTrace[]>([])
export const replaySelection = shallowRef<{ resource: string; requestId: string } | null>(null)
export function replayRows(resource: string) {
  const rows = activityTrace.value.filter((r) => r.resource === resource)
  const selection = replaySelection.value
  const id = selection?.resource === resource ? selection.requestId : rows.at(-1)?.requestId
  return rows.filter((r) => r.requestId === id).sort((a, b) => a.at - b.at || a.seq - b.seq)
}
export function clearReplays(resource: string) {
  if (replaySelection.value?.resource === resource) replaySelection.value = null
  activityTrace.value = activityTrace.value.filter((r) => r.resource !== resource)
}
export const latestMark = shallowRef<Mark | null>(null)
const token = (v: unknown) => typeof v === 'string' && /^[\w.-]{1,80}$/.test(v)
export function decodeLine(line: HmrLogLine): ActivityTrace | Mark | null {
  if (
    !['server', 'client'].includes(line.source) ||
    line.message.length > 600 ||
    !line.message.startsWith('scout-')
  )
    return null
  try {
    const time = line.timestamp
    const { message } = line
    if (message.startsWith('scout-mark:') && line.source === 'client') {
      const { x, y, z, heading } = JSON.parse(message.slice(11))
      if ([x, y, z, heading].every((n) => Number.isFinite(n) && Math.abs(n) < 50000))
        return { x, y, z, heading, time }
    }
    if (message.startsWith('scout-activity:')) {
      const { at, resource, revision, requestId, stage, code } = JSON.parse(message.slice(15))
      if (Number.isFinite(at) && [resource, revision, requestId, stage, code].every(token)) {
        return { seq: line.seq ?? 0, at, time, resource, revision, requestId, stage, code, side: line.source }
      }
    }
  } catch {
    /* Drop incomplete messages. */
  }
  return null
}
let seq = 0
let workspace: string | undefined
export function clearTraces() {
  replaySelection.value = null
  latestMark.value = null
  activityTrace.value = []
}
export function recordTraces(logs: HmrLogLine[], root: string) {
  if (workspace !== root) {
    if (workspace !== undefined) seq = Math.max(seq, ...logs.map((l) => l.seq ?? 0))
    clearTraces()
    workspace = root
  }
  const batch = []
  for (const line of logs) {
    if ((line.seq ?? 0) <= seq) continue
    seq = line.seq!
    const row = decodeLine(line)
    if (row && 'requestId' in row) batch.push(row)
    else if (row) latestMark.value = row
  }
  if (batch.length) activityTrace.value = [...activityTrace.value, ...batch].slice(-1000)
}
export const failedStages: Record<string, string> = {
  low: 'The player had too little money. Check the displayed price and selected account.',
  full: 'The player could not carry this item. No charge was made.',
  sold: 'No stock remains for this product.',
  closed: 'The request arrived outside the configured UTC hours.',
  role: 'The selected character has a different job.',
  session: 'The server could not find this character. Check that character selection has finished.',
  materials: 'Check the ingredient name and how many the player has.',
  distance: 'The server saw the player outside the interaction radius. Check the ground height and position.',
  recovery: 'The order needs review. Compare the wallet, inventory and journal before any retry.',
  pending: 'The payment is recorded locally. The final database write is waiting to retry.',
  storage: 'The database did not accept the order. Verify the driver and schema before retrying.',
  refunded: 'The item was rejected and the payment was returned.',
  timeout: 'The client has no answer yet. Check for a server response under this request ID.',
  invalid: 'The server does not recognize this product. Compare the running and saved revisions.',
  unknown: 'The account change could not be confirmed. Inspect the journal before continuing.',
}
export function traceAdvice(rows: ActivityTrace[]) {
  const synchronized = rows.reduce(
    (last, row, i) => (row.stage === 'receipt' && row.code === 'synchronized' ? i : last),
    -1
  )
  const answered = rows.reduce(
    (last, row, i) => (row.stage === 'reply' && row.code !== 'timeout' && row.code !== 'busy' ? i : last),
    -1
  )
  const fail = rows.find((row, i) => {
    if ((row.code === 'pending' && i < synchronized) || (row.code === 'timeout' && i < answered)) return false
    // A product identifier or unconfirmed player observation is not a server diagnosis.
    return !!failedStages[row.code] && (row.side === 'server' || row.stage === 'reply')
  })
  if (fail)
    return fail.side === 'server' || fail.code === 'timeout'
      ? failedStages[fail.code]
      : 'The client reported “' + fail.code + '”. Confirm the result in the server journal.'
  if (!rows.length) return 'Run a player action with live debugging enabled to see it here.'
  if (rows.some((r) => r.stage === 'answer'))
    return 'The client selected a dialogue answer. This action does not use the server.'
  if (rows.some((r) => r.stage === 'notice'))
    return 'The client sent the welcome message to the interface. Confirm it appeared in game.'
  if (rows.some((r) => r.stage === 'quote' || r.stage === 'checkout'))
    return 'This checkout uses Feather Shops. Check its order record to confirm payment.'
  if (!rows.some((r) => r.side === 'server'))
    return 'Only the client reported this action. Check the server listener and resource name.'
  if (!rows.some((r) => r.stage === 'reply'))
    return 'A player reply has not been observed. Check the result handler and connection.'
  return 'The client received an answer. Inspect the recorded stages below.'
}
