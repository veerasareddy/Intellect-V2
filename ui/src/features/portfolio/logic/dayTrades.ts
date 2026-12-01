interface DayTrades { readonly left: number; readonly limit: number | null }
/** "3 / 3", "∞" when there is no limit, "—" when the broker has not said. */
export function dayTradesText(dayTrades: DayTrades | null): string {
  if (dayTrades === null) return '—'
  return dayTrades.limit === null ? '∞' : `${String(dayTrades.left)} / ${String(dayTrades.limit)}`
}
/** Few left reads as a warning; none left reads as a stop. */
export function dayTradesTone(dayTrades: DayTrades | null): 'good' | 'warn' | 'bad' | 'none' {
  if (dayTrades?.limit == null) return 'none'
  return dayTrades.left <= 0 ? 'bad' : dayTrades.left === 1 ? 'warn' : 'good'
}
