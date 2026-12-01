// Currency-aware display of money. A figure is always shown in its own currency, never assumed to
// be dollars (05 §2, REQ-GLB-003). Display only: arithmetic stays on integers in the engine.
const SYMBOL: Readonly<Record<string, string>> = { USD: '$', EUR: '€', GBP: '£', INR: '₹', JPY: '¥' }
const MINOR_UNITS: Readonly<Record<string, number>> = { JPY: 0 }

/** Decimal places the currency is quoted in. */
export const minorUnits = (currency: string): number => MINOR_UNITS[currency] ?? 2

/**
 * 1234.5, "USD" → "$1,234.50". An unfamiliar currency is shown by its ISO code, never as dollars.
 * When the currency is not known yet (null) the figure is shown bare: no symbol is better than a wrong one.
 */
export function formatMoney(amount: number, currency: string | null, options: { sign?: boolean; whole?: boolean; decimals?: number } = {}): string {
  const digits = options.whole ? 0 : (options.decimals ?? (currency === null ? 2 : minorUnits(currency)))
  const body = Math.abs(amount).toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits })
  const mark = currency === null ? '' : (SYMBOL[currency] ?? `${currency} `)
  if (amount < 0) return `-${mark}${body}`
  return `${options.sign && amount > 0 ? '+' : ''}${mark}${body}`
}
