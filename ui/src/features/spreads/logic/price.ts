// Typing and stepping a net price. Prices are decimals with at most six places; a step is a whole number of ticks. The engine
// checks the price against the market, the width and the tick grid. This only keeps what the owner types readable.
import { formatMoney } from '@/shared/money'
const SCALE = 1_000_000
const DECIMAL = /^\d+(\.\d{1,6})?$/
/** A price as whole micro-units, or null when it is not a positive decimal. */
export function toMicro(text: string): number | null {
  const t = text.trim()
  return DECIMAL.test(t) && Number(t) > 0 ? Math.round(Number(t) * SCALE) : null
}
const fromMicro = (micro: number): string => (micro / SCALE).toFixed(2)
/** The price `ticks` ticks away (negative for lower), never below one tick. A price that is not a number steps from `fallback`. */
export function stepPrice(text: string, tick: number, ticks: number, fallback: number): string {
  const unit = Math.round(tick * SCALE)
  const base = toMicro(text) ?? Math.round(fallback * SCALE)
  return fromMicro(Math.max(unit, base + ticks * unit))
}
/** How far a price is from the market's middle: "$0.23 below mid". Display only: whether it fills is the broker's call. */
export function awayText(price: number, mid: number, currency: string): string {
  const gap = Math.round((price - mid) * SCALE) / SCALE
  return gap === 0 ? 'At mid' : `${formatMoney(Math.abs(gap), currency)} ${gap > 0 ? 'above' : 'below'} mid`
}
