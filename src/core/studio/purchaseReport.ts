import type { Observation } from './simulation'
import { failedStages } from './liveTrace'

export type Effect = { label: string; value: string }

export function describePurchase(reply: { code?: string; receiptPending?: boolean; replay?: boolean }) {
  if (reply.receiptPending) return 'The order completed. The SQL receipt is waiting to be saved.'
  if (reply.code === 'complete')
    return reply.replay
      ? 'The existing order was returned. No second charge or grant.'
      : 'The customer received the purchase.'
  return failedStages[reply.code ?? ''] ?? 'The server declined the order.'
}

// Show only measurements produced by the runner. In a restart test, initial
// and final values come from different VMs using the same saved journal.
export function purchaseEffects(observed: Observation[], label: string, pending?: boolean): Effect[] {
  function values(name: string) {
    return observed
      .filter((o) => o.kind === 'state' && o.name === 'Observed.' + name)
      .map((o) => o.args[0])
      .filter((n): n is number => typeof n === 'number' && Number.isFinite(n))
  }
  const effects: Effect[] = []
  function change(title: string, field: string, unit: string) {
    const rows = values(field)
    if (rows.length < 2) return
    effects.push({ label: title, value: unit + rows[0] + ' → ' + unit + rows.at(-1) })
  }
  change('Wallet', 'cash', '$')
  change(label + ' in bag', 'count', '')
  const receipts = values('receipts').at(-1)
  if (receipts !== undefined) {
    effects.push({ label: 'Completed receipts', value: String(receipts) + (pending ? ' · SQL pending' : '') })
  }
  return effects
}
