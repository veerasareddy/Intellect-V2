// How spread figures read. The engine works every figure out; these only choose the words.
import { exitView } from '@/shared/exits'
import { formatMoney } from '@/shared/money'
export const money = (n: number | null, currency: string): string => (n === null ? '—' : formatMoney(n, currency))
export const signed = (n: number | null, currency: string): string => (n === null ? '—' : formatMoney(n, currency, { sign: true }))
/** A net price with the side it is on: "$1.05 credit". */
export const netText = (n: number | null, credit: boolean, currency: string): string => (n === null ? '—' : `${formatMoney(n, currency)} ${credit ? 'credit' : 'debit'}`)
export const percent = (n: number | null, options: { sign?: boolean } = {}): string => (n === null ? '—' : `${options.sign && n > 0 ? '+' : ''}${n.toFixed(1)}%`)
const BIAS: Readonly<Record<string, string>> = { BULLISH: 'Bullish', BEARISH: 'Bearish', NEUTRAL: 'Neutral' }
export const biasText = (bias: string): string => BIAS[bias] ?? bias
const REASON: Readonly<Record<string, string>> = { SPREAD_TAKE_PROFIT: 'Take profit', SPREAD_STOP_LOSS: 'Stop loss', OWNER_CLOSE: 'Closed by owner' }
/** The words for why a spread closed. A reason this table does not know falls back to the shared exit wording. */
export const closeReason = (code: string): string => REASON[code] ?? exitView(code).label
/** A quantity with its noun: "1 spread", "3 spreads". */
export const spreadCount = (qty: number): string => `${String(qty)} ${qty === 1 ? 'spread' : 'spreads'}`
/** Where a spread stands between its stop and its target, 0 at the stop and 100 at the target; null when the engine gave no stop. */
export function progress(current: number, target: number, stop: number | null): number | null {
  if (stop === null || stop === target) return null
  const span = target - stop
  return Math.max(0, Math.min(100, ((current - stop) / span) * 100))
}
