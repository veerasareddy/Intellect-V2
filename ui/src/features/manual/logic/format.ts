import { formatMoney } from '@/shared/money'
export const signedPercent = (pct: number | null): string => (pct === null ? '—' : `${pct > 0 ? '+' : ''}${pct.toFixed(2)}%`)
export const pctTone = (pct: number | null): 'good' | 'bad' | 'flat' => (pct === null || pct === 0 ? 'flat' : pct > 0 ? 'good' : 'bad')
/** A quote's age in words: "live" under a second, then seconds. Null is unknown, never zero. */
export function ageText(ms: number | null): string {
  if (ms === null) return '—'
  return ms < 1000 ? 'live' : `${String(Math.round(ms / 1000))}s old`
}
/** A decimal string from the engine ("2150.00") as a figure in the contract's currency. */
export const dollars = (text: string, currency: string): string => formatMoney(Number(text), currency)
