import type { TradeRow } from '@/data/trades'
/** Option return on premium, in percent. Unknown when either price is missing or the entry is not positive. */
export function returnPct(trade: TradeRow): number | null {
  const { entry_price: entry, exit_price: exit } = trade
  if (entry == null || exit == null || entry <= 0 || trade.is_terminal === false) return null
  return ((exit - entry) / entry) * 100
}
export const formatPercent = (value: number | null, sign = true): string =>
  value === null ? '—' : `${sign && value > 0 ? '+' : ''}${value.toFixed(1)}%`
