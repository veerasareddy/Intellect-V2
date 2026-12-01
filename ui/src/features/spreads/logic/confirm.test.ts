import { describe, expect, it } from 'vitest'
import type { SpreadPreflight } from '@/data/spreads'
import { hasMoved, summaryOf } from './confirm'
const base: SpreadPreflight['resolved'] = {
  credit: true, net: 1.05, natural: 0.95, mid: 1.05, qty: 3, width: 5, max_loss_unit: 395, max_loss: 1185, max_profit: 315, breakevens: [5938.95], take_profit_net: 0.52, stop_loss_net: 2.1, left_over: 12, capped: false, payoff: [],
}
describe('spread confirmation', () => {
  it('sees a net price that moved by more than a tick, a different quantity or a different side, and nothing else', () => {
    expect(hasMoved(base, { ...base }, 0.05)).toBe(false)
    expect(hasMoved(base, { ...base, mid: 1.1, natural: 1 }, 0.05)).toBe(false)
    expect(hasMoved(base, { ...base, net: 1.1, max_loss: 1170 }, 0.05)).toBe(false)
    expect(hasMoved(base, { ...base, net: 1.15 }, 0.05)).toBe(true)
    expect(hasMoved(base, { ...base, qty: 2 }, 0.05)).toBe(true)
    expect(hasMoved(base, { ...base, credit: false }, 0.05)).toBe(true)
  })
  it('says what will be sent, in words', () => {
    expect(summaryOf(base, 'USD')).toEqual({ action: 'Sell 3 spreads', price: 'at $1.05 credit each', risk: 'Most you can lose $1,185.00', profit: 'most you can make $315.00' })
  })
  it('says a debit is bought and that an uncapped profit is not capped', () => {
    const s = summaryOf({ ...base, credit: false, qty: 1, max_profit: null }, 'USD')
    expect(s.action).toBe('Buy 1 spread')
    expect(s.price).toBe('at $1.05 debit each')
    expect(s.profit).toBe('Profit is not capped')
  })
})
