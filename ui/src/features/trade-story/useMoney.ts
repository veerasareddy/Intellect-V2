import { currencyOf, useInstruments } from '@/data/instruments'
import { formatMoney } from '@/shared/money'
export type MoneyFormat = (amount: number | null | undefined, symbols: string | readonly string[], options?: { sign?: boolean }) => string
/**
 * Formats an amount in the currency of the instrument(s) it belongs to. An unknown amount is "—".
 * A total over instruments quoted in different currencies is never added up and shown as one
 * figure: it reads "mixed currencies". Until the registry loads the figure is shown without a symbol.
 */
export function useMoney(): MoneyFormat {
  const { instruments } = useInstruments()
  return (amount, symbols, options) => {
    if (amount == null) return '—'
    const list = typeof symbols === 'string' ? [symbols] : symbols
    const currencies = new Set(list.map((s) => currencyOf(instruments, s)))
    if (currencies.size > 1) return 'mixed currencies'
    return formatMoney(amount, [...currencies][0] ?? null, options)
  }
}
