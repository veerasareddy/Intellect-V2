import { describe, expect, it } from 'vitest'
import type { PortfolioTrade } from '@/data/portfolio'
import { tradesCsv } from './tradeCsv'
const trade: PortfolioTrade = {
  trade_id: 'S1T7MPN', contract: 'SPX 5950C', strategy: '=evil()', direction: 'CALL', qty: 12, entry_price: 3.91, exit_price: 4.9, pnl: 1167.2,
  return_pct: 25.3197, entered_at: '2026-11-29T19:50:00Z', closed_at: '2026-11-29T19:52:05Z', hold_seconds: 125, venue: 'IBKR', exit_reason: 'TARGET',
  receipt_status: 'FINAL', book: 'PAPER', currency: 'USD',
}
describe('tradesCsv', () => {
  it('has a header and one row per trade, with the currency beside the money', () => {
    const lines = tradesCsv([trade]).trim().split('\r\n')
    expect(lines).toHaveLength(2)
    expect(lines[0]?.split(',')).toContain('currency')
    expect(lines[1]).toContain('1167.2,USD,25.32')
  })
  it('keeps a user-named strategy from being read as a formula', () => {
    expect(tradesCsv([trade])).toContain("'=evil()")
  })
})
