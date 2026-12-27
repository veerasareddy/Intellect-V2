// How one value of the engine is written, by the name it has: a price with its currency, a time of day
// with its zone, a span in units a person reads, yes or no. Writing only; nothing is worked out.
import type { Amount } from '@/contract/types'
import { dateWritten, percentWritten, written } from '@/shared/decimal'
import { etClock } from '@/shared/etTime'
import { formatMoney, minorUnits } from '@/shared/money'
import { formatDelta } from './delta'
import { accountWords, spoken, venueName } from './names'
import { amountText } from './tradeWords'

/** Names whose value is a price of an option. */
const PRICES = new Set(['price', 'limit', 'entry_limit', 'entry_limit_distance', 'asked', 'nbbo_middle', 'px', 'limit_px', 'target_px', 'avg_cost', 'judged_at'])
const SHARES = new Set(['risk_fraction'])
/** Money that a setting writes without its currency. */
const MONEY_TEXTS = new Set(['loss_per_unit', 'risk_capital'])

/** An instant the engine gives in nanoseconds since 1970: no other value of a gate is that large. */
const INSTANT = 1e17

/** The words the engine writes where a price would stand: a market order has no price. */
const PRICE_WORDS: Readonly<Record<string, string>> = { MKT: 'Market' }

/** The number of a price, or null where the engine wrote a word or nothing. Every price is read here, so none becomes NaN. */
export const priceNumber = (text: string | null): number | null => (text === null || !/^-?\d+(\.\d+)?$/.test(text) ? null : Number(text))

/** How many decimals the engine's text has that say something: none of them is rounded away. */
const decimals = (text: string, least: number): number => Math.max(least, (text.split('.')[1] ?? '').replace(/0+$/, '').length)

/** "$4.70", "$5.875", "Market"; bare while no currency is known, never dollars by default. */
export const priceText = (text: string | null, currency: string | null): string => {
  if (text === null) return '—'
  const value = priceNumber(text)
  if (value === null) return PRICE_WORDS[text] ?? spoken(text)
  return currency === null ? written(text, decimals(text, 2)) : formatMoney(value, currency, { decimals: decimals(text, minorUnits(currency)) })
}

const span = (ms: number): string => formatDelta(ms).replace(/^\+/, '')

/** A span by the unit its name ends with; null for a name without one. */
function duration(name: string, value: number): string | null {
  if (name.endsWith('_ms')) return span(value)
  if (name.endsWith('_s')) return span(value * 1000)
  return name.endsWith('_min') || name.endsWith('_minutes') ? `${String(value)} min` : null
}

/** The time one stage took, in microseconds below a millisecond. */
export const took = (us: number): string => (us < 1000 ? `${written(String(us), 0)} µs` : span(us / 1000))

const zoned =(text: string): string => text.replace(/(\d\d:\d\d)-(\d\d:\d\d)( America\/New_York)?/g, '$1–$2 ET')

const kept = (value: string): string => value
/** Names whose text is written in its own way. */
const WRITTEN: Readonly<Record<string, (value: string) => string>> = {
  account: accountWords, venue: venueName, provider: kept, position: kept, note: kept, plan: kept, wealth_plan: kept,
  window: zoned, windows: zoned, trade_windows: zoned, time_zone: (value) => (value === 'America/New_York' ? 'New York (ET)' : value),
}

function textValue(name: string, value: string, currency: string | null): string {
  if (PRICES.has(name) || MONEY_TEXTS.has(name)) return priceText(value, currency)
  if (SHARES.has(name) || name.endsWith('_pct')) return percentWritten(value)
  const own = WRITTEN[name]
  if (own !== undefined) return own(value)
  if (/^20\d{6}$/.test(value)) return dateWritten(value)
  return spoken(value)
}

const isAmount = (value: object): value is Amount =>
  'amount' in value && typeof value.amount === 'string' && 'currency' in value && typeof value.currency === 'string'

/** The currency of the first amount among these, or null: a price is then shown bare. */
export function currencyIn(values: readonly unknown[]): string | null {
  for (const value of values) {
    if (typeof value === 'object' && value !== null && isAmount(value)) return value.currency
  }
  return null
}

export function namedValue(name: string, value: unknown, currency: string | null): string {
  if (value === null || value === undefined) return '—'
  if (typeof value === 'string') return textValue(name, value, currency)
  if (typeof value === 'number') return value > INSTANT ? etClock(new Date(value / 1e6).toISOString()) : (duration(name, value) ?? String(value))
  if (typeof value === 'boolean') return value ? 'yes' : 'no'
  if (Array.isArray(value)) return value.map((one) => namedValue(name, one, currency)).join(', ') || '—'
  return isAmount(value) ? amountText(value, false) : JSON.stringify(value)
}
