import { formatMoney } from '@/shared/money'
/** A total over positions that may be in different currencies: shown in the currency when they all share one, and as a dash when they do not. */
export function totalText(amount: number, currencies: readonly string[], options: { sign?: boolean } = {}): string {
  const unique = [...new Set(currencies)]
  if (unique.length === 0) return formatMoney(0, null, options).replace(/0\.00$/, '0.00')
  const only = unique[0]
  return unique.length === 1 && only ? formatMoney(amount, only, options) : '—'
}
