import type { Portfolio } from '@/data/portfolio'
type Stats = Portfolio['stats']
/** Wins over losses. No trades is unknown; wins with no losses has no ratio to give, which is infinity. */
export function profitFactorText(s: Stats): string {
  if (s.trades === 0) return '—'
  if (s.profit_factor !== null) return s.profit_factor.toFixed(2)
  return s.wins > 0 ? '∞' : '—'
}
export const winRateText = (s: Stats): string => (s.win_rate === null ? '—' : `${s.win_rate.toFixed(1)}%`)
/** Widths of the win, flat and loss bar segments in percent; they add up to 100, or are all zero with no trades. */
export function barShares(s: Stats): { win: number; flat: number; loss: number } {
  if (s.trades === 0) return { win: 0, flat: 0, loss: 0 }
  const win = (s.wins / s.trades) * 100
  const loss = (s.losses / s.trades) * 100
  return { win, flat: 100 - win - loss, loss }
}
