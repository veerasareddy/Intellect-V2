// Session statistics for the Story tab. A win is a profit, a loss is a loss, and a trade that
// closed at exactly zero is "flat": it is counted, but never as a win (V1 counted it as one, which
// made a day of flat trades look like a perfect record).
import type { TradeRow } from '@/data/trades'
import { groupOf } from './stages'
export interface Tally { readonly trades: number; readonly wins: number; readonly losses: number; readonly flat: number; readonly pnl: number }
export interface Stats {
  readonly today: Tally
  readonly week: Tally
  readonly all: Tally
  /** Share of completed trades that were wins, 0 to 100; null when nothing has completed. */
  readonly winRate: number | null
  readonly avgPnl: number | null
  readonly best: number | null
  readonly worst: number | null
  /** Positive = consecutive wins, negative = consecutive losses, 0 = the latest trade was flat or none. */
  readonly streak: number
  /** Cumulative P&L after each completed trade, oldest first. */
  readonly equity: readonly number[]
}
const pnlOf = (trade: TradeRow): number | null => trade.realized_pnl ?? null
const EMPTY: Tally = { trades: 0, wins: 0, losses: 0, flat: 0, pnl: 0 }
export function tally(trades: readonly TradeRow[]): Tally {
  return trades.reduce<Tally>((t, trade) => {
    const pnl = pnlOf(trade)
    if (pnl === null) return t
    return {
      trades: t.trades + 1, wins: t.wins + (pnl > 0 ? 1 : 0), losses: t.losses + (pnl < 0 ? 1 : 0),
      flat: t.flat + (pnl === 0 ? 1 : 0), pnl: t.pnl + pnl,
    }
  }, EMPTY)
}
const byClose = (a: TradeRow, b: TradeRow): number => (a.updated_at ?? a.created_at).localeCompare(b.updated_at ?? b.created_at)
const completedTrades = (trades: readonly TradeRow[]): TradeRow[] =>
  trades.filter((t) => groupOf(t) === 'completed' && pnlOf(t) !== null).sort(byClose)
function streakOf(ordered: readonly TradeRow[]): number {
  let streak = 0
  for (const trade of [...ordered].reverse()) {
    const pnl = pnlOf(trade) ?? 0
    const sign = Math.sign(pnl)
    if (sign === 0 || (streak !== 0 && Math.sign(streak) !== sign)) break
    streak += sign
  }
  return streak
}
/** `today` and `weekStart` are New York session dates (YYYY-MM-DD); the week includes `weekStart`. */
export function computeStats(trades: readonly TradeRow[], today: string, weekStart: string): Stats {
  const done = completedTrades(trades)
  const all = tally(done)
  const pnls = done.map((t) => pnlOf(t) ?? 0)
  let running = 0
  return {
    today: tally(done.filter((t) => t.session_date === today)),
    week: tally(done.filter((t) => t.session_date >= weekStart)),
    all,
    winRate: all.trades ? (all.wins / all.trades) * 100 : null,
    avgPnl: all.trades ? all.pnl / all.trades : null,
    best: pnls.length ? Math.max(...pnls) : null,
    worst: pnls.length ? Math.min(...pnls) : null,
    streak: streakOf(done),
    equity: pnls.map((p) => (running += p)),
  }
}
