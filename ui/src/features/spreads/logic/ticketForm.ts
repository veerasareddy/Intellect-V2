// The spread ticket form: what the owner chose, which choices a structure uses, and the request it turns into (REQ-UI-028).
// The legs, prices, quantity and risk are worked out by the engine; the form only says what was asked for.
import type { SpreadRequest, SpreadSetup, SpreadStructure } from '@/data/spreads'
export type SizeMode = 'AUTO' | 'AMOUNT' | 'MAN'
export interface TicketForm {
  readonly symbol: string
  readonly venue: string
  readonly structure: SpreadStructure
  readonly right: 'C' | 'P'
  readonly delta: number
  readonly width: number
  /** How many strikes the short strikes are moved away from the money after the delta chose them (negative: closer). */
  readonly shift: number
  readonly priceMode: 'NATURAL' | 'MID' | 'CUSTOM'
  readonly customNet: string
  readonly sizeMode: SizeMode
  /** The number of spreads, typed, when the size mode is MAN. */
  readonly qty: string
  /** The dollars the owner is willing to lose, typed, when the size mode is AMOUNT. */
  readonly amount: string
  readonly plan: string
}
export const DELTA_PRESETS: readonly number[] = [0.1, 0.15, 0.2, 0.3, 0.4]
export const MAX_SHIFT = 5
/** Which choices each structure takes: a straddle has none, a strangle only a delta, a condor a delta and a width, a vertical also a side. */
export const USES: Readonly<Record<SpreadStructure, { readonly right: boolean; readonly delta: boolean; readonly width: boolean }>> = {
  CREDIT_SPREAD: { right: true, delta: true, width: true },
  DEBIT_SPREAD: { right: true, delta: true, width: true },
  IRON_CONDOR: { right: false, delta: true, width: true },
  STRADDLE: { right: false, delta: false, width: false },
  STRANGLE: { right: false, delta: true, width: false },
}
const PRICE = /^\d+(\.\d{1,6})?$/
const AMOUNT = /^\d+(\.\d{1,2})?$/
export const enabledStructures = (setup: SpreadSetup): SpreadStructure[] => setup.structures.filter((s) => s.enabled).map((s) => s.key)
export const widthsFor = (setup: SpreadSetup, symbol: string): readonly number[] => setup.instruments.find((i) => i.symbol === symbol)?.width_presets ?? []
/** The nearest preset to a wanted value, so a default of 5 still lands on a preset the instrument offers. */
export function nearest(presets: readonly number[], wanted: number): number {
  return presets.reduce((best, p) => (Math.abs(p - wanted) < Math.abs(best - wanted) ? p : best), presets[0] ?? wanted)
}
const focusedSymbol = (setup: SpreadSetup): string => (setup.instruments.some((i) => i.symbol === setup.defaults.symbol) ? setup.defaults.symbol : (setup.instruments[0]?.symbol ?? ''))
const firstLinked = (setup: SpreadSetup): string => setup.venues.find((v) => v.linked)?.id ?? setup.venues[0]?.id ?? ''
const activePlan = (setup: SpreadSetup): string => setup.wealth_plans.find((p) => p.active)?.plan ?? setup.wealth_plans[0]?.plan ?? ''
/** The form a fresh ticket opens with: the focused instrument, the first linked broker, the first enabled structure, the configured defaults, and the owner's own amount. */
export function initialForm(setup: SpreadSetup): TicketForm {
  const symbol = focusedSymbol(setup)
  return {
    symbol, venue: firstLinked(setup), structure: enabledStructures(setup)[0] ?? 'CREDIT_SPREAD', right: 'P', delta: nearest(DELTA_PRESETS, setup.defaults.delta), width: nearest(widthsFor(setup, symbol), setup.defaults.width),
    shift: 0, priceMode: setup.defaults.price_mode, customNet: '', sizeMode: 'AMOUNT', qty: '1', amount: String(setup.sizing.default_amount), plan: activePlan(setup),
  }
}
/** A form with a new instrument keeps its width on a preset that instrument offers. */
export const withSymbol = (form: TicketForm, setup: SpreadSetup, symbol: string): TicketForm => ({ ...form, symbol, shift: 0, width: nearest(widthsFor(setup, symbol), form.width) })
/** Why the size is not usable yet, in words, or null: a typed amount that is not money, or a typed quantity that is not a whole number. */
export function sizeProblem(f: TicketForm): string | null {
  if (f.sizeMode === 'AMOUNT') return AMOUNT.test(f.amount) && Number(f.amount) > 0 ? null : 'Type the most you are willing to lose, for example 500.'
  if (f.sizeMode === 'MAN') { const n = Number(f.qty); return Number.isInteger(n) && n >= 1 ? null : 'Type a whole number of spreads, 1 or more.' }
  return null
}
/** What to ask the engine, or null while the form is not complete: a custom price, an amount or a quantity that is not yet a number. */
export function toRequest(f: TicketForm): SpreadRequest | null {
  if (f.symbol === '' || f.venue === '' || f.plan === '' || sizeProblem(f) !== null) return null
  if (f.priceMode === 'CUSTOM' && !PRICE.test(f.customNet)) return null
  return {
    symbol: f.symbol, venue: f.venue, structure: f.structure, right: f.right, delta: f.delta, width: f.width, shift: f.shift, price_mode: f.priceMode, ...(f.priceMode === 'CUSTOM' ? { custom_net: f.customNet } : {}),
    qty_mode: f.sizeMode, qty: f.sizeMode === 'MAN' ? Number(f.qty) : 0, amount: f.sizeMode === 'AMOUNT' ? Number(f.amount) : 0, wealth_plan: f.plan,
  }
}
export const sameRequest = (a: SpreadRequest, b: SpreadRequest): boolean => JSON.stringify(a) === JSON.stringify(b)
