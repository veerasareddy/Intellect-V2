import { describe, expect, it } from 'vitest'
import type { TradeRow } from '@/data/trades'
import { computeStats, tally } from './stats'
const row = (id: string, pnl: number | null, over: Partial<TradeRow> = {}): TradeRow => ({
  trade_id: id, direction: 'bullish', underlying_symbol: 'SPX', session_date: '2026-11-29', current_stage: 'closed',
  created_at: `2026-11-29T15:0${id}:00Z`, updated_at: `2026-11-29T15:0${id}:30Z`, realized_pnl: pnl, ...over,
})
describe('session statistics', () => {
  it('does not count a trade that closed at zero as a win', () => {
    const t = tally([row('1', 100), row('2', 0), row('3', -50)])
    expect(t).toEqual({ trades: 3, wins: 1, losses: 1, flat: 1, pnl: 50 })
  })
  it('computes win rate, average, best and worst over completed trades only', () => {
    const s = computeStats([row('1', 100), row('2', -40), row('3', 60), row('4', null, { current_stage: 'buy_filled' })], '2026-11-29', '2026-11-23')
    expect(s.winRate).toBeCloseTo(66.67, 1)
    expect(s.avgPnl).toBeCloseTo(40, 5)
    expect([s.best, s.worst]).toEqual([100, -40])
    expect(s.equity).toEqual([100, 60, 120])
  })
  it('says unknown when nothing has completed', () => {
    const s = computeStats([], '2026-11-29', '2026-11-23')
    expect([s.winRate, s.avgPnl, s.best, s.worst, s.streak]).toEqual([null, null, null, null, 0])
  })
  it('counts the streak from the latest trade and stops at a different result or a flat one', () => {
    expect(computeStats([row('1', -5), row('2', 10), row('3', 20)], 'x', 'x').streak).toBe(2)
    expect(computeStats([row('1', 10), row('2', -5), row('3', -7)], 'x', 'x').streak).toBe(-2)
    expect(computeStats([row('1', 10), row('2', 0)], 'x', 'x').streak).toBe(0)
  })
  it('splits today from the week by session date', () => {
    const s = computeStats([row('1', 10, { session_date: '2026-11-20' }), row('2', 5), row('3', 7, { session_date: '2026-11-25' })], '2026-11-29', '2026-11-23')
    expect([s.today.pnl, s.week.pnl, s.all.pnl]).toEqual([5, 12, 22])
  })
})
