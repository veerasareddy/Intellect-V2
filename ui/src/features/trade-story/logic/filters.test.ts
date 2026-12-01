import { describe, expect, it } from 'vitest'
import type { TradeRow } from '@/data/trades'
import { applyFilters, emptyFilters, inView, isFiltered } from './filters'
const t = (id: string, over: Partial<TradeRow>): TradeRow => ({
  trade_id: id, direction: 'bullish', underlying_symbol: 'SPX', session_date: '2026-11-29', current_stage: 'closed', created_at: '', ...over,
})
const trades = [
  t('a', { strategy_name: 'spx_oss_2m', realized_pnl: 10, entry_price: 3 }),
  t('b', { strategy_name: 'manual', direction: 'bearish', realized_pnl: -4, entry_price: 2 }),
  t('c', { current_stage: 'buy_filled', entry_price: 2 }),
  t('d', { current_stage: 'strategy_fail', entry_price: null, session_date: '2026-11-28' }),
]
describe('trade filters', () => {
  const base = emptyFilters('2026-11-29')
  it('filters by date, text, direction and outcome', () => {
    expect(applyFilters(trades, base).map((x) => x.trade_id)).toEqual(['a', 'b', 'c'])
    expect(applyFilters(trades, { ...base, strategy: 'OSS' }).map((x) => x.trade_id)).toEqual(['a'])
    expect(applyFilters(trades, { ...base, direction: 'bearish' }).map((x) => x.trade_id)).toEqual(['b'])
    expect(applyFilters(trades, { ...base, outcome: 'loss' }).map((x) => x.trade_id)).toEqual(['b'])
    expect(applyFilters(trades, { ...base, date: '' }).length).toBe(4)
  })
  it('splits the views', () => {
    expect(inView(trades, 'executed').map((x) => x.trade_id)).toEqual(['a', 'b', 'c'])
    expect(inView(trades, 'active').map((x) => x.trade_id)).toEqual(['c'])
    expect(inView(trades, 'rejected').map((x) => x.trade_id)).toEqual(['d'])
  })
  it('knows when a filter is set', () => {
    expect(isFiltered(base, '2026-11-29')).toBe(false)
    expect(isFiltered({ ...base, scanner: 'x' }, '2026-11-29')).toBe(true)
  })
})
