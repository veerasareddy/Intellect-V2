import type { DonutTone } from '@/shared/Donut'
import { formatMoney } from '@/shared/money'
/** Fewer trades than this make a rate noisy; the page marks it rather than hiding it. */
const THIN = 5
export const isThin = (trades: number): boolean => trades < THIN
/** A figure in its own currency; a missing one is "—", never zero. */
export const money = (amount: number | null, currency: string, options: { sign?: boolean; whole?: boolean } = {}): string => (amount === null ? '—' : formatMoney(amount, currency, options))
export const percent = (value: number | null, digits = 1): string => (value === null ? '—' : `${value.toFixed(digits)}%`)
/** Profit factor is wins over losses. With no losing trade it has no value, and the page says why. */
export const profitFactor = (value: number | null, trades: number): string => (value !== null ? value.toFixed(2) : trades > 0 ? 'no losses' : '—')
export const ratio = (value: number | null): string => (value === null ? '—' : value.toFixed(2))
export function milliseconds(ms: number | null): string {
  if (ms === null) return '—'
  return ms < 1000 ? `${String(Math.round(ms))} ms` : `${(ms / 1000).toFixed(1)} s`
}
/** Entry slippage in ticks: fill minus limit, so a minus sign is a better price than the limit asked for. */
export const ticks = (value: number | null): string => (value === null ? '—' : `${value > 0 ? '+' : ''}${value.toFixed(2)} ticks`)
const EXIT_TONES: readonly (readonly [RegExp, DonutTone])[] = [[/^TARGET$/, 'good'], [/STOP/, 'bad'], [/KILL/, 'bad'], [/LOCK/, 'cyan'], [/TIME|MAX_HOLD|EOD|END_OF_DAY/, 'purple'], [/DRY_RUN/, 'muted']]
/** The colour of an exit reason's slice: targets green, stops red, the rest by kind. */
export const exitTone = (reason: string): DonutTone => EXIT_TONES.find(([re]) => re.test(reason))?.[1] ?? 'gold'
export const resultTone = (name: string): DonutTone => (name === 'Wins' ? 'good' : name === 'Losses' ? 'bad' : 'muted')
export const directionTone = (name: string): DonutTone => (name === 'CALL' ? 'good' : 'bad')
