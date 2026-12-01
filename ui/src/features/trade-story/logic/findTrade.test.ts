import { describe, expect, it } from 'vitest'
import type { TradeRow } from '@/data/trades'
import { findTrade } from './findTrade'
const t = (id: string, num?: number): TradeRow => ({ trade_id: id, direction: 'bullish', underlying_symbol: 'SPX', session_date: 'd', current_stage: 'closed', created_at: '', session_trade_num: num ?? null })
describe('finding a trade by what a person types', () => {
  it('finds a trade by id, with or without the #, in any case, or by session number', () => {
    const trades = [t('S1T7MPN', 72), t('S3BC9GR')]
    expect(findTrade(trades, '#s1t7mpn')?.trade_id).toBe('S1T7MPN')
    expect(findTrade(trades, '72')?.trade_id).toBe('S1T7MPN')
    expect(findTrade(trades, 'nope')).toBeNull()
    expect(findTrade(trades, '  ')).toBeNull()
  })
})
