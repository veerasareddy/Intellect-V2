// The actionable statistics of 28-product-and-pages §5, as pure functions over closed single-leg trades.
// Inputs are FINAL and REVISED receipts (the latest revision) in a chosen range and book. A win is net above zero,
// a trade at exactly zero is flat. Money stays in integer micro-units until the last step, so a sum never drifts.
const MICRO = 1_000_000
export interface Closed {
  readonly tradeId: string
  readonly strategy: string
  readonly direction: 'CALL' | 'PUT'
  readonly instrument: string
  readonly venue: string
  readonly exitReason: string
  /** Net P&L in micro-units of the trade's currency. */
  readonly net: number
  readonly returnPct: number
  readonly enteredAt: number
  readonly closedAt: number
  readonly holdS: number
  readonly vix: number | null
  /** Entry fill minus entry limit, in ticks; negative is a better price than the limit. Null when the limit is unknown. */
  readonly slippageTicks: number | null
  /** Milliseconds from the first fill to the first protective order acknowledged by the venue; null when none was placed. */
  readonly protectMs: number | null
  /** The IANA zone of the instrument's market, and the half-hour of the entry in it, e.g. "09:30". A clock time means nothing without its zone. */
  readonly zone: string
  readonly bucket: string
}
const dollars = (micro: number): number => micro / MICRO
const sum = (xs: readonly number[]): number => xs.reduce((s, x) => s + x, 0)
const share = (part: number, whole: number): number | null => (whole === 0 ? null : (part / whole) * 100)
const mean = (xs: readonly number[]): number | null => (xs.length === 0 ? null : dollars(Math.round(sum(xs) / xs.length)))
const byClose = (rows: readonly Closed[]): Closed[] => [...rows].sort((a, b) => a.closedAt - b.closedAt)

/** The longest run of consecutive trades for which `hit` holds, in close order. */
function longestRun(rows: readonly Closed[], hit: (r: Closed) => boolean): number {
  let best = 0, run = 0
  for (const r of byClose(rows)) { run = hit(r) ? run + 1 : 0; best = Math.max(best, run) }
  return best
}
/** Cumulative net after each close, oldest first, starting from nothing. */
export function equityCurve(rows: readonly Closed[]): { ts: number; value: number }[] {
  let total = 0
  return byClose(rows).map((r) => { total += r.net; return { ts: r.closedAt, value: dollars(total) } })
}
/** The deepest fall from a running peak of cumulative net, and how far the curve now sits below its peak. */
export function drawdown(rows: readonly Closed[]): { max: number; fromPeak: number } {
  let total = 0, peak = 0, max = 0
  for (const r of byClose(rows)) { total += r.net; peak = Math.max(peak, total); max = Math.max(max, peak - total) }
  return { max: dollars(max), fromPeak: dollars(peak - total) }
}
export function summarize(rows: readonly Closed[]) {
  const nets = rows.map((r) => r.net)
  const wins = nets.filter((n) => n > 0), losses = nets.filter((n) => n < 0)
  const avgWin = mean(wins), avgLoss = mean(losses)
  const dd = drawdown(rows)
  return {
    trades: rows.length, wins: wins.length, losses: losses.length, flat: rows.length - wins.length - losses.length,
    win_rate: share(wins.length, rows.length), profit_factor: losses.length > 0 ? sum(wins) / -sum(losses) : null,
    net: dollars(sum(nets)), avg_win: avgWin, avg_loss: avgLoss, expectancy: mean(nets),
    best: nets.length ? dollars(Math.max(...nets)) : null, worst: nets.length ? dollars(Math.min(...nets)) : null,
    avg_hold_s: rows.length ? Math.round(sum(rows.map((r) => r.holdS)) / rows.length) : null,
    max_win_streak: longestRun(rows, (r) => r.net > 0), max_loss_streak: longestRun(rows, (r) => r.net < 0),
    max_drawdown: dd.max, from_peak: dd.fromPeak,
    risk_reward: avgWin !== null && avgLoss !== null && avgLoss !== 0 ? avgWin / -avgLoss : null,
  }
}
/** One row per strategy: the trade count, win rate, averages, expectancy and the expectancy of its last 20 trades. */
export function byStrategy(rows: readonly Closed[]) {
  const names = [...new Set(rows.map((r) => r.strategy))]
  return names.map((strategy) => {
    const mine = rows.filter((r) => r.strategy === strategy)
    const s = summarize(mine)
    const last20 = byClose(mine).slice(-20)
    return { strategy, trades: s.trades, win_rate: s.win_rate, avg_win: s.avg_win, avg_loss: s.avg_loss, expectancy: s.expectancy, last20_expectancy: mean(last20.map((r) => r.net)), profit_factor: s.profit_factor, net: s.net }
  }).sort((a, b) => b.net - a.net)
}
/** Count, share and average net for each value of `key`: the exit mix, the result mix or the direction mix. */
export function mixBy(rows: readonly Closed[], key: (r: Closed) => string) {
  const names = [...new Set(rows.map(key))]
  return names.map((name) => {
    const mine = rows.filter((r) => key(r) === name)
    return { name, count: mine.length, share: share(mine.length, rows.length) ?? 0, avg_net: mean(mine.map((r) => r.net)) }
  }).sort((a, b) => b.count - a.count || a.name.localeCompare(b.name))
}
/** Win rate and expectancy of a group of trades. */
const quality = (mine: readonly Closed[]) => ({ trades: mine.length, win_rate: share(mine.filter((r) => r.net > 0).length, mine.length), expectancy: mean(mine.map((r) => r.net)) })
/** Win rate and expectancy per half-hour of entry, in time order, one table for each market zone: 09:30 in one zone is not 09:30 in another. */
export function byEntryWindow(rows: readonly Closed[]) {
  return [...new Set(rows.map((r) => r.zone))].sort().map((zone) => {
    const here = rows.filter((r) => r.zone === zone)
    return { zone, rows: [...new Set(here.map((r) => r.bucket))].sort().map((bucket) => ({ bucket, ...quality(here.filter((r) => r.bucket === bucket)) })) }
  })
}
const VIX_BUCKETS: readonly { name: string; holds: (v: number) => boolean }[] = [
  { name: 'Below 15', holds: (v) => v < 15 }, { name: '15 to 20', holds: (v) => v >= 15 && v < 20 },
  { name: '20 to 25', holds: (v) => v >= 20 && v < 25 }, { name: '25 and above', holds: (v) => v >= 25 },
]
/** Win rate and expectancy per VIX level at entry. A trade with no VIX reading is counted apart, never put in a bucket. */
export function byVix(rows: readonly Closed[]) {
  const known = rows.filter((r) => r.vix !== null)
  return {
    buckets: VIX_BUCKETS.map((b) => ({ bucket: b.name, ...quality(known.filter((r) => r.vix !== null && b.holds(r.vix))) })),
    without_reading: rows.length - known.length,
  }
}
/** The value at percentile `p` (0 to 100) by nearest rank, or null with nothing to rank. */
export function percentile(values: readonly number[], p: number): number | null {
  if (values.length === 0) return null
  const sorted = [...values].sort((a, b) => a - b)
  return sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1))] ?? null
}
/** Average entry slippage per broker, and how quickly protection was acknowledged after the first fill. */
export function execution(rows: readonly Closed[]) {
  const brokers = [...new Set(rows.map((r) => r.venue))].map((venue) => {
    const known = rows.filter((r) => r.venue === venue && r.slippageTicks !== null).map((r) => r.slippageTicks ?? 0)
    return { venue, trades: rows.filter((r) => r.venue === venue).length, measured: known.length, avg_slippage_ticks: known.length ? sum(known) / known.length : null }
  })
  const protect = rows.flatMap((r) => (r.protectMs === null ? [] : [r.protectMs]))
  return { brokers, protection: { measured: protect.length, p50_ms: percentile(protect, 50), p99_ms: percentile(protect, 99) } }
}
/** The suppressed decisions grouped by reason code, each with its share of all suppressed. */
export function blocked(codes: readonly string[]) {
  const names = [...new Set(codes)]
  return { total: codes.length, reasons: names.map((code) => ({ reason_code: code, count: codes.filter((c) => c === code).length, share: share(codes.filter((c) => c === code).length, codes.length) ?? 0 })).sort((a, b) => b.count - a.count || a.reason_code.localeCompare(b.reason_code)) }
}
