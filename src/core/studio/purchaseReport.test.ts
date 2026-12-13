import { describe, it, expect } from 'vitest'
import { describePurchase, purchaseEffects } from './purchaseReport'

describe('shop results', () => {
  it('shows recorded changes, including a full bag, without inventing absent evidence', () => {
    const state = (name: string, amount: number) => ({
      kind: 'state',
      name: 'Observed.' + name,
      args: [amount],
    })
    const rows = [
      state('cash', 5),
      state('count', 1000),
      state('cash', 5),
      state('count', 1000),
      state('receipts', 0),
    ]
    expect(purchaseEffects(rows, 'Bread')).toEqual([
      { label: 'Wallet', value: '$5 → $5' },
      { label: 'Bread in bag', value: '1000 → 1000' },
      { label: 'Completed receipts', value: '0' },
    ])
    expect(purchaseEffects([state('cash', 5)], 'Bread')).toEqual([])
    expect(describePurchase({ code: 'full' })).toContain('could not carry')
    expect(describePurchase({ code: 'complete', receiptPending: true })).toContain('waiting')
    expect(describePurchase({ code: 'complete', replay: true })).toContain('No second charge')
  })
})
