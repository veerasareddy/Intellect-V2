import type { PositionRow } from '@/data/positions'
import { formatMoney } from '@/shared/money'
/** The one currency every position is quoted in, or null when there are none or they differ. */
export function commonCurrency(rows: readonly PositionRow[]): string | null {
  const set = new Set(rows.map((r) => r.currency))
  return set.size === 1 ? ([...set][0] ?? null) : null
}
/** A total over the rows. Positions in different currencies are never added into one figure. */
export function totalText(amount: number, rows: readonly PositionRow[], options: { sign?: boolean; whole?: boolean } = {}): string {
  if (rows.length === 0) return '—'
  const currency = commonCurrency(rows)
  return currency === null ? 'mixed currencies' : formatMoney(amount, currency, options)
}
/** A per-contract price: two decimals, or four when the cents are not exact (an average cost can be 2.2667). */
export function priceText(value: number, currency: string): string {
  const exact = Math.abs(value * 100 - Math.round(value * 100)) < 1e-6
  return formatMoney(value, currency, exact ? {} : { decimals: 4 })
}
