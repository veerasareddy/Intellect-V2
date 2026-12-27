import { describe, expect, it } from 'vitest'
import { accountWire, curveOf, currentStreak, inRange, maxDrawdown, streakWire, todayWire, type Booked, type Days } from '../spreadAccount'
const row = (net: number, day: number, over: Partial<Booked> = {}): Booked => ({ net, held_s: 600, closed_at: `2026-03-${String(day).padStart(2, '0')}T15:00:00Z`, direction: 'BULLISH', width: 5, ...over })
describe('the spreads account figures (28 §5, D-38)', () => {
  it('draws the curve oldest first, as a running total, whatever order the rows come in', () => {
    const curve = curveOf([row(-20, 3), row(50, 1), row(-10, 2)])
    expect(curve.map((p) => p.total)).toEqual([50, 40, 20])
  })
  it('measures the deepest fall from a peak, with the peak starting at zero', () => {
    expect(maxDrawdown([{ total: 50 }, { total: 20 }, { total: 80 }, { total: 30 }])).toBe(-50)
    expect(maxDrawdown([{ total: -30 }, { total: -10 }])).toBe(-30)
    expect(maxDrawdown([{ total: 5 }, { total: 9 }])).toBe(0)
    expect(maxDrawdown([])).toBe(0)
  })
  it('counts the run the latest closes are in, and gives nothing when nothing has closed', () => {
    expect(currentStreak([row(10, 1), row(-5, 2), row(-6, 3), row(-1, 4)])).toEqual({ kind: 'LOSS', length: 3 })
    expect(currentStreak([row(-5, 1), row(4, 2)])).toEqual({ kind: 'WIN', length: 1 })
    expect(currentStreak([])).toBeNull()
  })
  it('works out the twelve figures from the rows', () => {
    const g = accountWire([row(100, 1), row(-40, 2), row(60, 3), row(-20, 4)]).grid
    expect(g).toMatchObject({ trades: 4, net: 100, win_rate: 50, best: 100, worst: -40, avg_win: 80, avg_loss: -30, expectancy: 25, max_drawdown: -40, avg_hold_s: 600 })
    expect(g.profit_factor).toBeCloseTo(160 / 60)
    expect(g.streak).toEqual({ kind: 'LOSS', length: 1 })
  })
  it('gives no profit factor when nothing lost, and empty figures when nothing closed', () => {
    expect(accountWire([row(10, 1), row(20, 2)]).grid.profit_factor).toBeNull()
    const none = accountWire([]).grid
    expect(none).toMatchObject({ trades: 0, net: 0, win_rate: null, best: null, worst: null, expectancy: null, avg_hold_s: null, streak: null })
  })
  it('splits the result by direction and by width, each with its own win rate', () => {
    const a = accountWire([row(10, 1, { direction: 'BEARISH', width: 10 }), row(-5, 2, { direction: 'BEARISH', width: 10 }), row(30, 3)])
    expect(a.by_direction).toEqual([{ direction: 'BEARISH', trades: 2, win_rate: 50, net: 5 }, { direction: 'BULLISH', trades: 1, win_rate: 100, net: 30 }])
    expect(a.by_width.map((w) => w.width)).toEqual([5, 10])
  })
  it('shows the last twenty results, ignoring older ones, with the win rate over them', () => {
    const rows = Array.from({ length: 25 }, (_, i) => row(i < 5 ? -1 : i % 2 === 0 ? 3 : -3, i + 1))
    const s = streakWire(rows)
    expect(s.recent).toHaveLength(20)
    expect(s.recent[0]).toBe(rows[5]?.net === undefined || rows[5].net > 0 ? 'WIN' : 'LOSS')
    expect(s.win_rate).toBe((s.recent.filter((r) => r === 'WIN').length / 20) * 100)
    expect(streakWire([])).toEqual({ recent: [], win_rate: null, current: null })
  })
})
describe('the date range', () => {
  const today = '2026-03-10'
  const shift = (day: string, n: number): string => new Date(Date.parse(`${day}T00:00:00Z`) - n * 86_400_000).toISOString().slice(0, 10)
  const days: Days<string> = { of: (d) => d, ago: (_d, n) => shift(today, n) }
  const q = (range: string | null, from: string | null = null, to: string | null = null) => ({ range, from, to })
  it('keeps today only, the last seven days counting today, and the last thirty', () => {
    expect(inRange(today, q('today'), days)).toBe(true)
    expect(inRange('2026-03-09', q('today'), days)).toBe(false)
    expect(inRange('2026-03-04', q('7d'), days)).toBe(true)
    expect(inRange('2026-03-03', q('7d'), days)).toBe(false)
    expect(inRange('2026-02-09', q('30d'), days)).toBe(true)
    expect(inRange('2026-02-08', q('30d'), days)).toBe(false)
  })
  it('keeps a day range with either end open, and everything otherwise', () => {
    expect(inRange('2026-03-05', q('custom', '2026-03-05', '2026-03-06'), days)).toBe(true)
    expect(inRange('2026-03-07', q('custom', '2026-03-05', '2026-03-06'), days)).toBe(false)
    expect(inRange('2026-01-01', q('custom', null, '2026-03-06'), days)).toBe(true)
    expect(inRange('2030-01-01', q('custom', '2026-03-05', null), days)).toBe(true)
    expect(inRange('2026-01-01', q('all'), days)).toBe(true)
    expect(inRange('2026-01-01', q(null), days)).toBe(true)
  })
})
describe('the figures of today (D-38)', () => {
  it('leaves out a dry run and a receipt that is not final', () => {
    const open = [{ book: 'PAPER', pnl: 30, max_loss: 400 }, { book: 'DRY', pnl: 1000, max_loss: 9000 }]
    const closed = [{ book: 'PAPER', receipt_status: 'FINAL', net: 50 }, { book: 'DRY', receipt_status: 'FINAL', net: 700 }, { book: 'PAPER', receipt_status: 'PROVISIONAL', net: 80 }]
    expect(todayWire(open, closed)).toEqual({ unrealized: 30, at_risk: 400, closed_today: 1, closed_today_pnl: 50, total_today: 80 })
  })
})
