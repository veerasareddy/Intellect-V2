import { describe, expect, it } from 'vitest'
import type { TradeRow } from '@/data/trades'
import { formatPercent, returnPct } from './format'
const row = (over: Partial<TradeRow>): TradeRow => ({
  trade_id: 'x', direction: 'bullish', underlying_symbol: 'SPX', session_date: 'd', current_stage: 'closed', created_at: '', ...over,
})
describe('trade formatting', () => {
  it('computes the return on premium and says unknown when it cannot', () => {
    expect(returnPct(row({ entry_price: 4, exit_price: 5 }))).toBeCloseTo(25, 5)
    expect(returnPct(row({ entry_price: 4, exit_price: null }))).toBeNull()
    expect(returnPct(row({ entry_price: 0, exit_price: 1 }))).toBeNull()
    expect(returnPct(row({ entry_price: 4, exit_price: 0, is_terminal: false }))).toBeNull()
  })
  it('formats a percentage with a sign, or a dash', () => {
    expect([formatPercent(8.94), formatPercent(-3), formatPercent(null), formatPercent(5, false)]).toEqual(['+8.9%', '-3.0%', '—', '5.0%'])
  })
})
