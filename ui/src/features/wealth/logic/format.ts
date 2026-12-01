import { formatMoney } from '@/shared/money'
/** A figure in its own currency; a missing one is "—", never zero. */
export const money = (amount: number | null, currency: string, options: { sign?: boolean; whole?: boolean } = {}): string => (amount === null ? '—' : formatMoney(amount, currency, options))
/** Plan figures run to six digits: whole dollars keep the table readable. */
export const whole = (amount: number, currency: string): string => formatMoney(amount, currency, { whole: true })
export const percent = (value: number, digits = 0): string => `${value.toFixed(digits)}%`
const GRADE_TONE: Readonly<Record<string, 'good' | 'warn' | 'bad' | 'muted'>> = { S: 'good', A: 'good', B: 'warn', C: 'warn', D: 'bad', F: 'bad' }
export const gradeTone = (letter: string): 'good' | 'warn' | 'bad' | 'muted' => GRADE_TONE[letter] ?? 'muted'
const KIND_TEXT: Readonly<Record<string, string>> = {
  OPENING_BALANCE: 'Opening balance', TRADE_PNL: 'Trade P&L', WITHDRAWAL: 'Withdrawal', MANUAL_ADJUST: 'Manual adjustment', REPAIR: 'Repair', RESET: 'Reset', PLAN_FLOOR_CREDIT: 'Sizing credit',
}
export const kindText = (kind: string): string => KIND_TEXT[kind] ?? kind
const DEVIATION_TEXT: Readonly<Record<string, string>> = {
  QTY_ROUNDED: 'Quantity rounded', CAP_APPLIED: 'Cap applied', PARTIAL_FILL: 'Partial fill', RAIL_REFUSED: 'Refused by a risk rail', ENTRY_MISSED: 'Entry missed',
}
export const deviationText = (kind: string): string => DEVIATION_TEXT[kind] ?? kind
export const JOURNEY_TEXT: Readonly<Record<string, string>> = { COMPLETE: 'Complete', RECONCILING: 'Reconciling', FLOOR_ENGAGED: 'Floor engaged' }
