import type { Lean } from '@/data/intel'
const MICRO = 1_000_000
const MINUS = '\u2212'
const NUMBER = (dp: number): Intl.NumberFormat => new Intl.NumberFormat('en-US', { minimumFractionDigits: dp, maximumFractionDigits: dp })
/** A price or a level from integer micro-dollars, with grouping: 5,971.43. Nothing is "—". */
export const level = (micro: number | null, dp = 2): string => (micro === null ? '—' : NUMBER(dp).format(micro / MICRO))
/** A whole-dollar amount from micro-dollars: $181,550. */
export const dollars = (micro: number | null): string => (micro === null ? '—' : `$${NUMBER(0).format(Math.round(micro / MICRO))}`)
/** A dollar amount with cents, for a quote spread: $0.75. */
export const cents = (micro: number | null): string => (micro === null ? '—' : `$${NUMBER(2).format(micro / MICRO)}`)
/** A fraction as a percentage: 0.269 is 26.9%. */
export const percent = (fraction: number | null, dp = 1): string => (fraction === null ? '—' : `${NUMBER(dp).format(fraction * 100)}%`)
/** A ratio with its multiplication sign: 0.89×. */
export const times = (value: number | null): string => (value === null ? '—' : `${NUMBER(2).format(value)}\u00d7`)
/** A number with a true minus sign, so a negative reads as one at a glance. */
export const signed = (value: number | null, dp: number): string => (value === null ? '—' : `${value < 0 ? MINUS : ''}${NUMBER(dp).format(Math.abs(value))}`)
/** The expected move in dollars with its sign: ±$93.64. */
export const plusMinus = (micro: number): string => `\u00b1$${NUMBER(2).format(micro / MICRO)}`
export type Tone = 'good' | 'bad' | 'muted' | 'warn' | 'cyan'
export interface Chip { readonly text: string; readonly tone: Tone }
const LEAN: Readonly<Record<Lean, Chip>> = { BULL: { text: '\u2197 BULL', tone: 'good' }, BEAR: { text: '\u2198 BEAR', tone: 'bad' }, NEUTRAL: { text: '\u2192 NEUTRAL', tone: 'muted' } }
/** What a card leans, in the words V1 used. */
export const leanChip = (lean: Lean): Chip => LEAN[lean]
/** The price of options is not a direction, so its chip says who it favours. */
export const priceChip = (lean: Lean | null): Chip | null => (lean === null ? null : lean === 'BULL' ? { text: '\u2197 FAVORS BUYERS', tone: 'good' } : lean === 'BEAR' ? { text: '\u2198 FAVORS SELLERS', tone: 'bad' } : { text: '\u2192 FAIR PRICE', tone: 'muted' })
/** Gamma is not a direction either: short gamma trends, long gamma pins. */
export const regimeChip = (regime: 'SHORT' | 'LONG'): Chip => (regime === 'SHORT' ? { text: '\u26a1 TRENDING', tone: 'warn' } : { text: '\u25ce PINNED', tone: 'cyan' })
/** Where the spot is inside the expected range, 0 to 100, for the marker. */
export const along = (position: number): number => Math.round(Math.min(1, Math.max(0, position)) * 1000) / 10
