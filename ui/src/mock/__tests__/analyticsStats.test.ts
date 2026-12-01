import { describe, expect, it } from 'vitest'
import { blocked, byEntryWindow, byStrategy, byVix, drawdown, equityCurve, execution, mixBy, percentile, summarize, type Closed } from '../analyticsStats'
const M = 1_000_000
let n = 0
const trade = (over: Partial<Closed> & { net: number }): Closed => ({
  tradeId: `S${String(++n)}`, strategy: 'a', direction: 'CALL', instrument: 'SPX', venue: 'IBKR', exitReason: 'TARGET', returnPct: 0, enteredAt: n * 1000, closedAt: n * 1000 + 500, holdS: 60,
  vix: 14, slippageTicks: null, protectMs: null, zone: 'America/New_York', bucket: '09:30', ...over, net: over.net * M,
})
describe('summarize', () => {
  it('counts wins above zero, losses below zero, and a trade at exactly zero as flat', () => {
    const s = summarize([trade({ net: 100 }), trade({ net: -40 }), trade({ net: 0 })])
    expect([s.trades, s.wins, s.losses, s.flat]).toEqual([3, 1, 1, 1])
    expect(s.win_rate).toBeCloseTo(33.33, 1)
    expect(s.net).toBe(60)
    expect(s.expectancy).toBe(20)
  })
  it('works out profit factor, averages and risk to reward, and has no profit factor without a loss', () => {
    const s = summarize([trade({ net: 300 }), trade({ net: 100 }), trade({ net: -50 })])
    expect(s.profit_factor).toBe(8)
    expect(s.avg_win).toBe(200)
    expect(s.avg_loss).toBe(-50)
    expect(s.risk_reward).toBe(4)
    expect(summarize([trade({ net: 5 })]).profit_factor).toBeNull()
  })
  it('says nothing, not zero, when there are no trades', () => {
    const s = summarize([])
    expect(s.trades).toBe(0)
    for (const v of [s.win_rate, s.profit_factor, s.avg_win, s.avg_loss, s.expectancy, s.best, s.worst, s.avg_hold_s, s.risk_reward]) expect(v).toBeNull()
  })
  it('finds the longest win and loss streaks in close order, not list order', () => {
    const rows = [trade({ net: 1, closedAt: 5 }), trade({ net: 1, closedAt: 1 }), trade({ net: -1, closedAt: 3 }), trade({ net: 1, closedAt: 2 }), trade({ net: -1, closedAt: 4 })]
    const s = summarize(rows)
    expect(s.max_win_streak).toBe(2)
    expect(s.max_loss_streak).toBe(2)
  })
  it('sums money exactly: ten trades of 0.10 make exactly 1.00', () => {
    expect(summarize(Array.from({ length: 10 }, () => trade({ net: 0.1 }))).net).toBe(1)
  })
})
describe('equity and drawdown', () => {
  const rows = [trade({ net: 100, closedAt: 1 }), trade({ net: -30, closedAt: 2 }), trade({ net: -50, closedAt: 3 }), trade({ net: 10, closedAt: 4 })]
  it('builds the cumulative net from nothing in close order', () => {
    expect(equityCurve(rows).map((p) => p.value)).toEqual([100, 70, 20, 30])
  })
  it('measures the deepest fall from a peak and the distance now below the peak', () => {
    expect(drawdown(rows)).toEqual({ max: 80, fromPeak: 70 })
    expect(drawdown([trade({ net: 5 })])).toEqual({ max: 0, fromPeak: 0 })
  })
})
describe('groupings', () => {
  it('lists strategies by net, with the expectancy of the last 20 trades', () => {
    const rows = [...Array.from({ length: 25 }, (_, i) => trade({ strategy: 'x', net: i < 5 ? -100 : 10, closedAt: i })), trade({ strategy: 'y', net: 500 })]
    const [first, second] = byStrategy(rows)
    expect(first?.strategy).toBe('y')
    expect(second?.strategy).toBe('x')
    expect(second?.trades).toBe(25)
    expect(second?.last20_expectancy).toBe(10)
    expect(second?.expectancy).toBe(-12)
  })
  it('mixes by a key with counts, shares that add to 100 and the average net of each', () => {
    const mix = mixBy([trade({ net: 10, exitReason: 'TARGET' }), trade({ net: 30, exitReason: 'TARGET' }), trade({ net: -20, exitReason: 'RAPID_HARD_STOP' })], (r) => r.exitReason)
    expect(mix.map((m) => [m.name, m.count, m.avg_net])).toEqual([['TARGET', 2, 20], ['RAPID_HARD_STOP', 1, -20]])
    expect(mix.reduce((s, m) => s + m.share, 0)).toBeCloseTo(100, 6)
  })
  it('groups by entry half-hour in time order, with win rate and expectancy, one table per market zone', () => {
    const w = byEntryWindow([trade({ net: 10, bucket: '10:00' }), trade({ net: -10, bucket: '09:30' }), trade({ net: 30, bucket: '10:00' }), trade({ net: 5, bucket: '10:00', zone: 'Europe/London' })])
    expect(w.map((z) => z.zone)).toEqual(['America/New_York', 'Europe/London'])
    expect(w[0]?.rows.map((x) => x.bucket)).toEqual(['09:30', '10:00'])
    expect(w[0]?.rows[1]).toMatchObject({ trades: 2, win_rate: 100, expectancy: 20 })
    expect(w[1]?.rows).toHaveLength(1)
  })
  it('puts VIX at exactly 15, 20 and 25 in the upper bucket and counts a missing reading apart', () => {
    const v = byVix([trade({ net: 1, vix: 14.99 }), trade({ net: 1, vix: 15 }), trade({ net: 1, vix: 20 }), trade({ net: 1, vix: 25 }), trade({ net: 1, vix: null })])
    expect(v.buckets.map((b) => b.trades)).toEqual([1, 1, 1, 1])
    expect(v.without_reading).toBe(1)
  })
})
describe('execution and blocked signals', () => {
  it('ranks percentiles by nearest rank', () => {
    expect(percentile([], 50)).toBeNull()
    expect(percentile([10, 20, 30, 40], 50)).toBe(20)
    expect(percentile([10, 20, 30, 40], 99)).toBe(40)
    expect(percentile([7], 1)).toBe(7)
  })
  it('averages slippage only over trades where it was measured, per broker', () => {
    const e = execution([trade({ net: 1, slippageTicks: -2 }), trade({ net: 1, slippageTicks: 0 }), trade({ net: 1, slippageTicks: null }), trade({ net: 1, venue: 'TT' })])
    expect(e.brokers.find((b) => b.venue === 'IBKR')).toMatchObject({ trades: 3, measured: 2, avg_slippage_ticks: -1 })
    expect(e.brokers.find((b) => b.venue === 'TT')?.avg_slippage_ticks).toBeNull()
  })
  it('reports protection timing only from trades that placed protection', () => {
    expect(execution([trade({ net: 1 })]).protection).toEqual({ measured: 0, p50_ms: null, p99_ms: null })
    expect(execution([trade({ net: 1, protectMs: 5 }), trade({ net: 1, protectMs: 15 })]).protection).toMatchObject({ measured: 2, p50_ms: 5, p99_ms: 15 })
  })
  it('counts suppressed decisions per reason code with their share', () => {
    const b = blocked(['A', 'B', 'A', 'A'])
    expect(b.total).toBe(4)
    expect(b.reasons[0]).toEqual({ reason_code: 'A', count: 3, share: 75 })
    expect(blocked([])).toEqual({ total: 0, reasons: [] })
  })
})
