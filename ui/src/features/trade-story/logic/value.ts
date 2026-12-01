// Typed values from the engine, written out for the screen. The engine says what a number is (money in a
// currency, a percentage, a duration); this is the one place that decides how each is written.
import type { StoryValue } from '@/data/decisions'
import { formatMoney } from '@/shared/money'
import { formatDelta } from './delta'
const grouped = (value: number, digits: number): string => value.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits })
export function formatValue(v: StoryValue): string {
  switch (v.kind) {
    case 'text': return v.text
    case 'money': return formatMoney(v.amount, v.currency, v.sign ? { sign: true } : {})
    case 'number': return grouped(v.value, v.digits)
    case 'percent': return `${v.sign && v.value > 0 ? '+' : ''}${v.value.toFixed(v.digits)}%`
    case 'duration_us': return v.us < 1000 ? `${String(Math.round(v.us))} µs` : formatDelta(v.us / 1000).replace(/^\+/, '')
    case 'duration_ms': return formatDelta(v.ms).replace(/^\+/, '')
  }
}
/** The time between two ISO instants in the same words as a step gap; null when either is missing. */
export function gapBetween(from: string | null, to: string | null): string | null {
  if (from === null || to === null) return null
  const ms = Date.parse(to) - Date.parse(from)
  return Number.isNaN(ms) ? null : formatDelta(Math.max(0, ms))
}
