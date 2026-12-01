// The condition catalogue (ADR-0022, 12 §9.2): every condition a scanner, a strategy gate or VOG may be built from. A condition is
// `[look at] · [time frame] · [indicator and relation]`; this file holds the indicator and relation part, with each setting's type, bounds, default and plain label,
// the sentence it reads as, what it means, which sources it may look at, and how many completed bars it needs. The builder in the UI is generated from this, so it cannot
// offer a value outside a bound or a condition the engine cannot evaluate. A new indicator is a new entry here with its unit and golden test, and nothing else.
export type ParamKind = 'int' | 'number' | 'enum' | 'bool'
export interface Option { readonly value: string; readonly label: string }
export interface Param {
  readonly key: string
  readonly label: string
  readonly kind: ParamKind
  readonly default: number | string | boolean
  readonly min?: number
  readonly max?: number
  readonly unit?: string
  readonly options?: readonly Option[]
}
/** What a condition may look at: an instrument's chart, the VIX, or the option strike's own chart. */
export type SourceKind = 'instrument' | 'vix' | 'strike'
export interface RuleType {
  readonly type: string
  readonly label: string
  readonly category: string
  /** The words the condition reads as after `[look at] · [time frame] ·`; `{key}` is where a setting is typed or chosen. */
  readonly sentence: string
  readonly semantics: string
  readonly params: readonly Param[]
  readonly sources: readonly SourceKind[]
  /** Completed bars needed before it can evaluate: `base` plus the value of each listed setting. Fewer bars give SKIP, never PASS (REQ-STU-004). */
  readonly warmup: { readonly base: number; readonly add: readonly string[] }
}
const int = (key: string, label: string, range: readonly [number, number], def: number, unit?: string): Param => ({ key, label, kind: 'int', min: range[0], max: range[1], default: def, ...(unit === undefined ? {} : { unit }) })
const num = (key: string, label: string, range: readonly [number, number], def: number, unit?: string): Param => ({ key, label, kind: 'number', min: range[0], max: range[1], default: def, ...(unit === undefined ? {} : { unit }) })
const pick = (key: string, label: string, options: readonly (readonly [string, string])[], def: string): Param => ({ key, label, kind: 'enum', default: def, options: options.map(([value, text]) => ({ value, label: text })) })
const ABOVE_BELOW = [['above', 'above'], ['below', 'below']] as const
const CROSS = [['above', 'above'], ['below', 'below']] as const
const ALL: readonly SourceKind[] = ['instrument', 'vix', 'strike']
const PRICED: readonly SourceKind[] = ['instrument', 'strike']
/** `head` is the type, label and category; `text` the sentence and its meaning; `warm` the bars needed: a base, and the settings that add to it. */
const rule = (head: readonly [string, string, string], text: readonly [string, string], params: readonly Param[], sources: readonly SourceKind[] = ALL, warm: readonly [number] | readonly [number, readonly string[]] = [1]): RuleType =>
  ({ type: head[0], label: head[1], category: head[2], sentence: text[0], semantics: text[1], params, sources, warmup: { base: warm[0], add: warm[1] ?? [] } })
const MOXY_BARS = 60
export const RULES: readonly RuleType[] = [
  rule(['ema_cross', 'EMA crosses EMA', 'EMA, SMA, Hull, VWAP'], ['EMA {fast} crosses {direction} EMA {slow}', 'True on the bar where the faster average moves from one side of the slower one to the other, judged on the last two completed bars.'], [int('fast', 'Fast EMA', [2, 100], 8), int('slow', 'Slow EMA', [3, 300], 21), pick('direction', 'Direction', CROSS, 'above')], ALL, [1, ['slow']]),
  rule(['ema_cross_sustained', 'EMA cross that holds', 'EMA, SMA, Hull, VWAP'], ['EMA {fast} has stayed {direction} EMA {slow} for {bars} bars after crossing', 'True when the faster average crossed the slower one and has stayed on the new side for the number of completed bars given.'], [int('fast', 'Fast EMA', [2, 100], 8), int('slow', 'Slow EMA', [3, 300], 21), pick('direction', 'Direction', CROSS, 'above'), int('bars', 'Bars it must hold', [1, 10], 3)], ALL, [1, ['slow', 'bars']]),
  rule(['ema_relation', 'EMA above or below EMA', 'EMA, SMA, Hull, VWAP'], ['EMA {fast} is {relation} EMA {slow}', 'True while the faster average is on the given side of the slower one on the last completed bar.'], [int('fast', 'Fast EMA', [2, 100], 8), int('slow', 'Slow EMA', [3, 300], 21), pick('relation', 'Relation', ABOVE_BELOW, 'above')], ALL, [0, ['slow']]),
  rule(['ema_slope', 'EMA direction', 'EMA, SMA, Hull, VWAP'], ['EMA {length} has been {direction} for {bars} bars', 'True when the average has moved the same way on each of the last completed bars.'], [int('length', 'EMA length', [2, 300], 8), pick('direction', 'Direction', [['rising', 'rising'], ['falling', 'falling']], 'rising'), int('bars', 'Bars', [1, 10], 2)], ALL, [1, ['length', 'bars']]),
  rule(['price_vs_ema', 'Close against EMA', 'EMA, SMA, Hull, VWAP'], ['Close is {relation} EMA {length}', 'True while the last completed close is on the given side of the average.'], [int('length', 'EMA length', [2, 300], 21), pick('relation', 'Relation', ABOVE_BELOW, 'above')], ALL, [0, ['length']]),
  rule(['sma_relation', 'Close against SMA', 'EMA, SMA, Hull, VWAP'], ['Close is {relation} SMA {length}', 'True while the last completed close is on the given side of the simple average.'], [int('length', 'SMA length', [2, 300], 18), pick('relation', 'Relation', ABOVE_BELOW, 'above')], ALL, [0, ['length']]),
  rule(['hull_direction', 'Hull MA direction', 'EMA, SMA, Hull, VWAP'], ['Hull MA {length} is {direction}', 'True while the Hull moving average is moving the given way on the last completed bar (the line is cyan-blue when rising and pink when not, as on the charts).'], [int('length', 'Hull length', [4, 200], 21), pick('direction', 'Direction', [['rising', 'rising'], ['falling', 'falling']], 'rising')], ALL, [2, ['length']]),
  rule(['vwap_relation', 'Close against VWAP', 'EMA, SMA, Hull, VWAP'], ['Close is {relation} VWAP', 'True while the last completed close is on the given side of the session VWAP. It needs volume, so it skips when the feed has none.'], [pick('relation', 'Relation', ABOVE_BELOW, 'above')], PRICED),
  rule(['moxy_momentum', 'Moxy momentum', 'Veera Moxy'], ['Moxy momentum is {state}', 'True while Moxy momentum (MACD 12, 26, 9 over ATR 14) is above its signal line (bullish) or below it (bearish) on the last completed bar.'], [pick('state', 'State', [['bullish', 'bullish'], ['bearish', 'bearish']], 'bullish')], ALL, [MOXY_BARS]),
  rule(['moxy_accel', 'Moxy acceleration', 'Veera Moxy'], ['Moxy acceleration is {state}', 'True while the Moxy histogram is growing (up) or shrinking (down) on the last completed bar.'], [pick('state', 'State', [['up', 'up'], ['down', 'down']], 'up')], ALL, [MOXY_BARS]),
  rule(['moxy_zero', 'Moxy against the zero line', 'Veera Moxy'], ['Moxy is {relation} the zero line', 'True while Moxy momentum is on the given side of zero on the last completed bar.'], [pick('relation', 'Relation', ABOVE_BELOW, 'above')], ALL, [MOXY_BARS]),
  rule(['moxy_cross_zero', 'Moxy crosses the zero line', 'Veera Moxy'], ['Moxy momentum crosses {direction} the zero line within the last {bars} bars', 'True when Moxy momentum moved from one side of zero to the other on one of the last completed bars. One bar means the cross is fresh.'], [pick('direction', 'Direction', CROSS, 'above'), int('bars', 'Within bars', [1, 10], 1)], ALL, [MOXY_BARS, ['bars']]),
  rule(['moxy_cross_signal', 'Moxy crosses its signal', 'Veera Moxy'], ['Moxy momentum crosses {direction} its signal line within the last {bars} bars', 'True when Moxy momentum moved from one side of its signal line to the other on one of the last completed bars.'], [pick('direction', 'Direction', CROSS, 'above'), int('bars', 'Within bars', [1, 10], 1)], ALL, [MOXY_BARS, ['bars']]),
  rule(['macd_cross', 'MACD crosses its signal', 'MACD'], ['MACD ({fast}, {slow}, {signal}) crosses {direction} its signal line', 'True on the bar where MACD moves from one side of its signal line to the other, judged on the last two completed bars.'], [int('fast', 'Fast', [2, 100], 12), int('slow', 'Slow', [3, 300], 26), int('signal', 'Signal', [2, 100], 9), pick('direction', 'Direction', CROSS, 'above')], ALL, [1, ['slow', 'signal']]),
  rule(['macd_relation', 'MACD state', 'MACD'], ['MACD ({fast}, {slow}, {signal}): {relation}', 'True while MACD is in the given state on the last completed bar.'], [int('fast', 'Fast', [2, 100], 12), int('slow', 'Slow', [3, 300], 26), int('signal', 'Signal', [2, 100], 9), pick('relation', 'State', [['above_signal', 'is above its signal'], ['below_signal', 'is below its signal'], ['hist_positive', 'histogram is positive'], ['hist_negative', 'histogram is negative'], ['above_zero', 'is above zero'], ['below_zero', 'is below zero']], 'above_signal')], ALL, [0, ['slow', 'signal']]),
  rule(['rsi_threshold', 'RSI level', 'RSI'], ['RSI {length} is {relation} {level}', 'True while the relative strength index is on the given side of the level on the last completed bar.'], [int('length', 'RSI length', [2, 100], 14), pick('relation', 'Relation', ABOVE_BELOW, 'above'), num('level', 'Level', [0, 100], 50)], ALL, [1, ['length']]),
  rule(['rsi_cross', 'RSI crosses a level', 'RSI'], ['RSI {length} crosses {direction} {level}', 'True on the bar where RSI moves from one side of the level to the other, judged on the last two completed bars.'], [int('length', 'RSI length', [2, 100], 14), pick('direction', 'Direction', CROSS, 'above'), num('level', 'Level', [0, 100], 50)], ALL, [2, ['length']]),
  rule(['stoch_cross', 'Stochastic crosses', 'Stochastic and ADX'], ['Stochastic %K ({k}, {d}) crosses {direction} %D', 'True on the bar where %K moves from one side of %D to the other, judged on the last two completed bars.'], [int('k', '%K length', [2, 100], 14), int('d', '%D length', [1, 50], 3), pick('direction', 'Direction', CROSS, 'above')], PRICED, [1, ['k', 'd']]),
  rule(['stoch_relation', 'Stochastic state', 'Stochastic and ADX'], ['Stochastic ({k}, {d}): {relation}', 'True while the stochastic is in the given state on the last completed bar.'], [int('k', '%K length', [2, 100], 14), int('d', '%D length', [1, 50], 3), pick('relation', 'State', [['k_above_d', '%K is above %D'], ['k_below_d', '%K is below %D'], ['oversold', 'is oversold (below 20)'], ['overbought', 'is overbought (above 80)']], 'k_above_d')], PRICED, [0, ['k', 'd']]),
  rule(['adx_threshold', 'ADX strength', 'Stochastic and ADX'], ['ADX {length} is at least {min}, with {di}', 'True while the trend strength is at least the level and the directional lines lean the given way.'], [int('length', 'ADX length', [2, 100], 14), num('min', 'At least', [5, 60], 20), pick('di', 'Direction', [['any', 'either direction'], ['plus_above', '+DI above −DI'], ['minus_above', '−DI above +DI']], 'any')], PRICED, [1, ['length', 'length']]),
  rule(['ha_candles', 'Heikin-Ashi candles', 'Heikin-Ashi and candles'], ['At least {n} of the last {m} Heikin-Ashi candles are {colour}', 'True when at least n of the last m completed Heikin-Ashi candles closed the given colour (green: close above open).'], [int('n', 'At least', [1, 10], 2), int('m', 'Of the last', [1, 10], 2), pick('colour', 'Colour', [['green', 'green'], ['red', 'red']], 'green')], ALL, [1, ['m']]),
  rule(['consecutive_candles', 'Candles in a row', 'Heikin-Ashi and candles'], ['{count} {colour} candles in a row', 'True when each of the last completed bars closed the same way.'], [int('count', 'Candles', [1, 10], 3), pick('colour', 'Colour', [['green', 'green'], ['red', 'red']], 'green')], ALL, [0, ['count']]),
  rule(['price_level', 'Close against a level', 'Price and range'], ['Close is {relation} {level}', 'True while the last completed close is on the given side of the number.'], [pick('relation', 'Relation', ABOVE_BELOW, 'above'), num('level', 'Level', [0, 100000], 20)], ALL),
  rule(['price_vs_orb', 'Opening range', 'Price and range'], ['Close is {relation} the first {minutes} minutes of the day', 'True when the last completed close is above the high, or below the low, of the opening range of the session.'], [int('minutes', 'Opening range', [5, 60], 15, 'minutes'), pick('relation', 'Relation', [['above_high', 'above the high of'], ['below_low', 'below the low of']], 'above_high')], ['instrument']),
  rule(['atr_expansion', 'Bar size against ATR', 'Price and range'], ['The bar is {relation} {multiple} × ATR {length}', 'True when the last completed bar\'s range is at least (a spike or expansion) or at most (a calm bar, the spike guard) the multiple of the average true range.'], [pick('relation', 'Relation', [['at_least', 'at least'], ['at_most', 'at most']], 'at_least'), int('length', 'ATR length', [2, 100], 14), num('multiple', 'Times the ATR', [0.5, 5], 1.5)], ALL, [1, ['length']]),
  rule(['price_move', 'Price move in points', 'Price and range'], ['Price has moved {direction} by at least {points} points within the last {bars} bars', 'True when the last completed close is at least that many points above (up) or below (down) the open of the bar that many bars back. The move is in the units of what it looks at: index points, or premium on an option strike.'], [pick('direction', 'Direction', [['up', 'up'], ['down', 'down']], 'up'), num('points', 'Points', [0.05, 1000], 5), int('bars', 'Within bars', [1, 60], 1)], PRICED, [1, ['bars']]),
  rule(['ema_distance', 'Not stretched from the EMA', 'EMA, SMA, Hull, VWAP'], ['Close is no more than {pct}% away from EMA {length}', 'True while the last completed close is within that percentage of the average, so an entry is not taken after the price has already run away (the overextension guard).'], [num('pct', 'Percent', [0.05, 100], 1), int('length', 'EMA length', [2, 300], 21)], ALL, [0, ['length']]),
  rule(['rvol', 'Relative volume', 'Volume'], ['Volume is at least {multiple} × its average of {length} bars', 'True when the last completed bar\'s volume is at least the multiple of the recent average. It skips when the feed has no volume.'], [int('length', 'Average of', [5, 100], 20), num('multiple', 'Times', [0.5, 10], 1.5)], PRICED, [1, ['length']]),
  rule(['trend_decision', 'Trend decision', 'Market context'], ['The trend decision is {state}', 'The V1 multi-timeframe verdict from ROC, MACD expansion, the EMA stack, ADX and the stochastic, as it stands on the last completed bar.'], [pick('state', 'Verdict', [['STRONG_UP', 'strongly up'], ['LEAN_UP', 'leaning up'], ['CHOP', 'choppy'], ['LEAN_DOWN', 'leaning down'], ['STRONG_DOWN', 'strongly down']], 'LEAN_UP')], ['instrument'], [200]),
]
export const ruleOf = (type: string): RuleType | undefined => RULES.find((r) => r.type === type)
/** The sources a condition may look at. `STRIKE` is the option strike itself; the others are charts of an instrument or the VIX. */
export const STRIKE = 'STRIKE'
export const VIX = 'VIX'
export const sourceKind = (on: string): SourceKind | null => (on === STRIKE ? 'strike' : on === VIX ? 'vix' : on === '' ? null : 'instrument')
const frames = (...values: string[]): readonly Option[] => values.map((value) => ({ value, label: value }))
/** The bar sizes the market data supplies (11 §6): an instrument or the VIX 1m to 1d, an option strike 2m, 5m and 15m. */
export const FRAMES: Readonly<Record<SourceKind, readonly Option[]>> = { instrument: frames('1m', '2m', '5m', '10m', '15m', '30m', '1h', '1d'), vix: frames('1m', '2m', '5m', '10m', '15m', '30m', '1h', '1d'), strike: frames('2m', '5m', '15m') }
/** The completed bars one condition needs before it can evaluate. */
export function warmupOf(type: string, params: Readonly<Record<string, unknown>>): number {
  const r = ruleOf(type)
  return r === undefined ? 0 : r.warmup.base + r.warmup.add.reduce((n, k) => n + (typeof params[k] === 'number' ? params[k] : 0), 0)
}
