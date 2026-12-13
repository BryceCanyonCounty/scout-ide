import { describe, expect, it } from 'vitest'
import type { AgentToolTrace } from '@/composables/useBackend'
import { actionObservations } from './observations'

const action: AgentToolTrace = {
  tool: 'check_action',
  args: '{"name":"milk:quote","args":"[7',
  summary: 'Checked $8',
  ok: true,
  observation: {
    kind: 'event',
    side: 'server',
    name: 'milk:quote',
    executed: true,
    loaded: ['shared.lua', 'orders.lua'],
    inputs: [7],
    source: 'v1',
    staged: true,
    revision: 'c897342a137a',
    observations: [{ kind: 'client', name: 'milk:price', args: [1, false, 8] }],
  },
}
describe('recorded action evidence', () => {
  it('renders only the input and output of an actual completed action', () => {
    const rows = actionObservations([action, { ...action, tool: 'read_file' }], 'v1')
    expect(rows).toHaveLength(1)
    expect(rows[0]).toMatchObject({
      scope: 'Proposal · c897342a · server',
      request: 'event milk:quote(7)',
      lines: ['Sent to client · milk:price · 1, false, 8'],
      executed: true,
      stale: false,
    })
    expect(actionObservations([action], 'v2')[0].scope).toContain('Earlier revision')
    expect(actionObservations([action])[0].stale).toBe(true)
  })

  it('handles missing, failed and empty results without inventing observations', () => {
    const [missing, failed, empty] = actionObservations([
      { ...action, observation: undefined },
      {
        ...action,
        ok: false,
        observation: {
          ...action.observation!,
          loaded: null,
          observations: null,
          error: 'missing event\nstack trace',
        },
      },
      { ...action, observation: { ...action.observation!, observations: [], inputs: [] } },
    ])
    expect(missing).toMatchObject({ executed: false, message: 'No completed run recorded' })
    expect(failed).toMatchObject({ executed: false, message: 'missing event' })
    expect(empty).toMatchObject({ request: 'event milk:quote()', message: 'No output recorded' })
  })
})
