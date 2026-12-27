// The Spreads page's account figures (28 §5, D-38): the booked-P&L curve, the twelve headline statistics, how results split by direction and width, the date range, and the
// run of recent wins and losses. Computed only from spread receipts that are final and not dry-run (REQ-SPR-011). Stand-in for the Rust projector.
export interface Booked {
  readonly net: number
  readonly held_s: number
  readonly closed_at: string
  readonly direction: 'BULLISH' | 'BEARISH' | 'NEUTRAL'
  readonly width: number
}
export interface RangeQuery { readonly range: string | null; readonly from: string | null; readonly to: string | null }
const sum = (xs: readonly number[]): number => xs.reduce((a, b) => a + b, 0)
const mean = (xs: readonly number[]): number | null => (xs.length === 0 ? null : sum(xs) / xs.length)
/** A closed spread's day, and the day `n` days before today, both in the spread's own market zone (never the browser's). */
export interface Days<T> { readonly of: (row: T) => string; readonly ago: (row: T, n: number) => string }
/** True when the closing day falls in the range the owner asked for: today, the last 7 or 30 days counting today, a day range, or everything. */
export function inRange<T>(row: T, q: RangeQuery, d: Days<T>): boolean {
  const day = d.of(row)
  switch (q.range) {
    case 'today': return day === d.ago(row, 0)
    case '7d': return day >= d.ago(row, 6)
    case '30d': return day >= d.ago(row, 29)
    case 'custom': return (q.from === null || day >= q.from) && (q.to === null || day <= q.to)
    default: return true
  }
}
/** Cumulative booked result after each close, oldest first. */
export const curveOf = (rows: readonly Booked[]): { at: string; total: number }[] => {
  let total = 0
  return [...rows].sort((a, b) => Date.parse(a.closed_at) - Date.parse(b.closed_at)).map((r) => { total += r.net; return { at: r.closed_at, total } })
}
/** The deepest fall from a peak of the curve, as a negative amount (0 when it never fell). The peak starts at zero, the day before the first close. */
export function maxDrawdown(curve: readonly { total: number }[]): number {
  let peak = 0, worst = 0
  for (const p of curve) { peak = Math.max(peak, p.total); worst = Math.min(worst, p.total - peak) }
  return worst
}
/** The run the latest closes are in: how many wins or losses in a row, ending now. */
export function currentStreak(oldestFirst: readonly Booked[]): { kind: 'WIN' | 'LOSS'; length: number } | null {
  const last = oldestFirst[oldestFirst.length - 1]
  if (last === undefined) return null
  const kind = last.net > 0 ? 'WIN' : 'LOSS'
  let length = 0
  for (const r of [...oldestFirst].reverse()) { if (r.net > 0 !== (kind === 'WIN')) break; length++ }
  return { kind, length }
}
const byTime = (rows: readonly Booked[]): Booked[] => [...rows].sort((a, b) => Date.parse(a.closed_at) - Date.parse(b.closed_at))
function grid(rows: readonly Booked[]) {
  const wins = rows.filter((r) => r.net > 0).map((r) => r.net), losses = rows.filter((r) => r.net <= 0).map((r) => r.net)
  const lossTotal = Math.abs(sum(losses)), nets = rows.map((r) => r.net), ordered = byTime(rows)
  return {
    trades: rows.length, net: sum(nets), win_rate: rows.length === 0 ? null : (wins.length / rows.length) * 100, profit_factor: lossTotal === 0 ? null : sum(wins) / lossTotal,
    expectancy: mean(nets), avg_win: mean(wins), avg_loss: mean(losses), best: rows.length === 0 ? null : Math.max(...nets), worst: rows.length === 0 ? null : Math.min(...nets),
    max_drawdown: maxDrawdown(curveOf(rows)), avg_hold_s: mean(rows.map((r) => r.held_s)), streak: currentStreak(ordered),
  }
}
function split<K extends string | number>(rows: readonly Booked[], key: (r: Booked) => K) {
  return [...new Set(rows.map(key))].sort((a, b) => (typeof a === 'number' && typeof b === 'number' ? a - b : String(a).localeCompare(String(b)))).map((k) => {
    const mine = rows.filter((r) => key(r) === k)
    return { key: k, trades: mine.length, win_rate: (mine.filter((r) => r.net > 0).length / mine.length) * 100, net: sum(mine.map((r) => r.net)) }
  })
}
/** Everything the Account panel shows for the rows in the range. */
export function accountWire(rows: readonly Booked[]) {
  return {
    curve: curveOf(rows), grid: grid(rows),
    by_direction: split(rows, (r) => r.direction).map(({ key, ...rest }) => ({ direction: key, ...rest })),
    by_width: split(rows, (r) => r.width).map(({ key, ...rest }) => ({ width: key, ...rest })),
  }
}
/** The last twenty results and the win rate over them, for the strip in the headline band. It ignores the date range: it is the book's recent form. */
export function streakWire(all: readonly Booked[]) {
  const recent = byTime(all).slice(-20)
  return { recent: recent.map((r) => (r.net > 0 ? 'WIN' as const : 'LOSS' as const)), win_rate: recent.length === 0 ? null : (recent.filter((r) => r.net > 0).length / recent.length) * 100, current: currentStreak(byTime(all)) }
}
interface OpenRow { readonly book: string; readonly pnl: number; readonly max_loss: number }
interface ClosedRow { readonly book: string; readonly receipt_status: string; readonly net: number }
/** Whether a closed spread stands in a figure: no dry run, and a receipt that is final (D-38). */
export const counts = (h: Omit<ClosedRow, 'net'>): boolean => h.book !== 'DRY' && h.receipt_status !== 'PROVISIONAL'
/** The headline figures of today, from what counts. A dry run is listed and stands in none of them. */
export function todayWire(open: readonly OpenRow[], closedToday: readonly ClosedRow[]) {
  const held = open.filter((o) => o.book !== 'DRY'), closed = closedToday.filter(counts)
  const unrealized = held.reduce((a, o) => a + o.pnl, 0), realized = closed.reduce((a, h) => a + h.net, 0)
  return { unrealized, at_risk: held.reduce((a, o) => a + o.max_loss, 0), closed_today: closed.length, closed_today_pnl: realized, total_today: unrealized + realized }
}
