import type { AgentToolTrace } from '@/composables/useBackend'
import type { Observation } from '@/core/studio/simulation'

const outputLabel: Record<string, string> = {
  client: 'Sent to client',
  server: 'Sent to server',
  call: 'Called',
  reply: 'Menu reply',
  print: 'Printed',
  state: 'State',
  money: 'Money',
  inventory: 'Inventory',
  event: 'Local event',
  local: 'Local event',
}

function format(items: unknown[]) {
  return items.map((value) => JSON.stringify(value)).join(', ')
}

function outputLine(row: Observation) {
  const values = format(row.args)
  return [outputLabel[row.kind] ?? row.kind, row.name, values].filter(Boolean).join(' · ')
}

export function actionObservations(traces: AgentToolTrace[], revision?: string) {
  return traces.flatMap((trace) => {
    if (trace.tool !== 'check_action') return []
    const sample = trace.observation
    const executed = Boolean(trace.ok && sample?.executed && sample.loaded?.length && !sample.error)
    const stale = Boolean(sample && (!revision || sample.source !== revision))
    const id = sample?.revision.slice(0, 8)
    const scope = sample
      ? [stale ? 'Earlier revision' : '', sample.staged ? 'Proposal' : 'Source', id, sample.side]
          .filter(Boolean)
          .join(' · ')
      : ''
    const action = [sample?.kind, sample?.name].filter(Boolean).join(' ') || 'Action'
    const args = sample?.inputs
    const request = args ? action + '(' + format(args) + ')' : action + ' · inputs unavailable'
    const lines = sample?.observations?.map(outputLine) ?? []
    if (sample?.omitted)
      lines.push(String(sample.omitted) + ' more outputs omitted. Run the action in F5 for the full result.')
    const error = sample?.error || (!trace.ok ? trace.summary : '')
    return [
      {
        scope,
        request,
        executed,
        stale,
        lines,
        message: error
          ? error.split('\n')[0]
          : !executed
            ? 'No completed run recorded'
            : !lines.length
              ? 'No output recorded'
              : '',
      },
    ]
  })
}
