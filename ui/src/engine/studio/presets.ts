// The starting points for a strategy's two gates (ADR-0022): "Only if" (the market must agree) and "Confirm on the strike's chart" (VOG). A preset is an ordinary
// group of conditions from the catalogue, so choosing one fills the editor and the owner may then change any card. Editing a card makes the gate CUSTOM, and a gate
// that says STANDARD or STRICT while its conditions differ is refused, so the name on screen is always true.
export type GatePreset = 'OFF' | 'STANDARD' | 'STRICT' | 'CUSTOM'
export type Side = 'CALL' | 'PUT'
interface Group { readonly op: 'ALL'; readonly items: readonly Record<string, unknown>[] }
const c = (type: string, on: string, frame: string, params: Record<string, number | string | boolean>): Record<string, unknown> => ({ type, on, frame, params })
const all = (...items: Record<string, unknown>[]): Group => ({ op: 'ALL', items })
const STRIKE = 'STRIKE'
/** What the market must look like for a call or a put to be allowed: the index with the trade, the VIX on the side that fits it. */
const spy = (relation: string): Record<string, unknown> => c('price_vs_ema', 'SPY', '5m', { length: 21, relation })
const vix = (relation: string): Record<string, unknown> => c('price_vs_ema', 'VIX', '5m', { length: 21, relation })
const stack = (relation: string): Record<string, unknown> => c('ema_relation', 'SPY', '10m', { fast: 8, slow: 21, relation })
const strength = c('adx_threshold', 'SPY', '5m', { length: 14, min: 20, di: 'any' })
export const ONLY_IF: Readonly<Record<Side, Readonly<Record<'STANDARD' | 'STRICT', Group>>>> = {
  CALL: { STANDARD: all(spy('above'), vix('below')), STRICT: all(spy('above'), vix('below'), stack('above'), strength) },
  PUT: { STANDARD: all(spy('below'), vix('above')), STRICT: all(spy('below'), vix('above'), stack('below'), strength) },
}
/** VOG, on the strike's own chart: the option is rising, accelerating, in a fan of EMAs and printing green candles. The same for a call and a put, because each looks at its own option. */
const base = (): Record<string, unknown>[] => [
  c('moxy_momentum', STRIKE, '2m', { state: 'bullish' }), c('moxy_accel', STRIKE, '2m', { state: 'up' }),
  c('ema_relation', STRIKE, '2m', { fast: 8, slow: 21, relation: 'above' }), c('ema_relation', STRIKE, '2m', { fast: 21, slow: 50, relation: 'above' }),
]
export const CONFIRM: Readonly<Record<'STANDARD' | 'STRICT', Group>> = {
  STANDARD: all(...base(), c('ha_candles', STRIKE, '2m', { n: 2, m: 2, colour: 'green' })),
  STRICT: all(...base(), c('moxy_zero', STRIKE, '2m', { relation: 'above' }), c('sma_relation', STRIKE, '2m', { length: 18, relation: 'above' }), c('ha_candles', STRIKE, '2m', { n: 3, m: 3, colour: 'green' })),
}
/** A gate as stored: its name and its conditions. */
export interface Gate { readonly preset: GatePreset; readonly root: Group }
export const gateOf = (preset: 'STANDARD' | 'STRICT', root: Group): Gate => ({ preset, root })
export const OFF_GATE: Gate = { preset: 'OFF', root: { op: 'ALL', items: [] } }
