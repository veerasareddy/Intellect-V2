import { describe, expect, it } from 'vitest'
import type { Preflight } from '@/data/manual'
import { targetShown } from './targetShown'
import { initialTicket, ticketReducer } from './ticket'
const resolved: Preflight['resolved'] = { qty: 10, price: '2.10', cost: '2100.00', one_contract: '210.00', left_over: null, capped: false, target_px: '3.20', target_gain: '1100.00', max_loss: '2100.00' }
const base = initialTicket({ delta: 0.3, capital: 5000, target_pct: 25, quick_mode: false })
describe('targetShown', () => {
  it('shows what was typed in the percent box, and what the engine worked out in the dollars box', () => {
    expect(targetShown(base, resolved)).toEqual({ pct: '25', usd: '1100.00' })
  })
  it('shows what was typed in the dollars box, and the percent the engine worked out in the other', () => {
    const t = ticketReducer(base, { kind: 'targetUsd', text: '1100' })
    expect(targetShown(t, resolved)).toEqual({ pct: '52.4', usd: '1100' })
  })
  it('shows only what was typed while there is no answer yet', () => {
    expect(targetShown(base, null)).toEqual({ pct: '25', usd: '' })
    expect(targetShown(ticketReducer(base, { kind: 'targetUsd', text: '50' }), null)).toEqual({ pct: '25', usd: '50' })
  })
})
