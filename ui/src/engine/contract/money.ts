// Fixed-point money (REQ-A-016, ADR-0003).
// Px and Money are integer micro-dollars (1e-6). The UI only converts to floating point for
// display widths and charts, never for arithmetic that is shown as money.

export type Px = number // integer micro-dollars
export type Money = number // integer micro-dollars
export type Qty = number // integer contracts, signed

export const MICRO = 1_000_000

const DECIMAL = /^-?\d+(\.\d{1,6})?$/

function assertSafe(n: number, what: string): number {
  if (!Number.isSafeInteger(n)) throw new RangeError(`${what} out of safe integer range: ${n}`)
  return n
}

/** Parse a decimal string ("4.25", "-1240", "0.000001") into micro-dollars. */
export function parsePx(s: string): Px {
  const t = s.trim()
  if (!DECIMAL.test(t)) throw new TypeError(`not a decimal string: "${s}"`)
  const neg = t.startsWith('-')
  const [whole = '0', frac = ''] = (neg ? t.slice(1) : t).split('.')
  const micro = Number(whole) * MICRO + Number(frac.padEnd(6, '0'))
  return assertSafe(neg ? -micro : micro, 'price')
}

/** Format micro-dollars as a decimal string with `dp` decimals (default 2). */
export function fmtPx(px: Px, dp = 2): string {
  assertSafe(px, 'price')
  const neg = px < 0
  const abs = Math.abs(px)
  const scale = 10 ** (6 - dp)
  const rounded = Math.round(abs / scale) // display rounding only
  const whole = Math.floor(rounded / 10 ** dp)
  const frac = rounded % 10 ** dp
  const s = dp === 0 ? `${whole}` : `${whole}.${String(frac).padStart(dp, '0')}`
  return neg && rounded !== 0 ? `-${s}` : s
}

/** ISO 4217 code. */
export type CurrencyCode = string

/** A money amount on the wire: a decimal string together with its currency (05 §2). */
export interface MoneyAmount {
  amount: string
  currency: CurrencyCode
}

const SYMBOL: Record<string, string> = { USD: '$', EUR: '€', GBP: '£', INR: '₹', JPY: '¥' }
const MINOR_UNITS: Record<string, number> = { JPY: 0 }

/** Decimal places a currency is quoted in. */
export const minorUnits = (currency: CurrencyCode): number => MINOR_UNITS[currency] ?? 2

/**
 * Format money with thousands separators in its own currency: 9035000000, "USD" → "$9,035.00".
 * A currency without a well-known symbol is shown by its ISO code, so a figure is never mistaken for dollars.
 */
export function fmtMoney(m: Money, currency: CurrencyCode, opts: { sign?: boolean; dp?: number } = {}): string {
  const s = fmtPx(m, opts.dp ?? minorUnits(currency))
  const neg = s.startsWith('-')
  const [w = '0', f] = (neg ? s.slice(1) : s).split('.')
  const grouped = w.replace(/\B(?=(\d{3})+(?!\d))/g, ',')
  const body = f !== undefined ? `${grouped}.${f}` : grouped
  const mark = SYMBOL[currency] ?? `${currency} `
  if (neg) return `-${mark}${body}`
  return `${opts.sign && m > 0 ? '+' : ''}${mark}${body}`
}

/** price (micro) × integer factor → micro. Exact for integer factors. */
export function mul(px: Px, factor: number): Money {
  if (!Number.isInteger(factor)) throw new TypeError('mul factor must be an integer')
  return assertSafe(px * factor, 'money')
}

/** Apply a percentage (as a fraction, e.g. 0.03) to a price, rounding to the micro. */
export function pctOf(px: Px, pct: number): Px {
  return Math.round(px * pct)
}

/** Edge conversion from a display number (e.g. a simulated mark). */
export function toPx(n: number): Px {
  return Math.round(n * MICRO)
}

export function pxToNumber(px: Px): number {
  return px / MICRO
}
