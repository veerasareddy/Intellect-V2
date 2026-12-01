// Which lines are drawn on a chart. A display choice only: the lines themselves come from the engine's one indicator library.
export interface Indicators { readonly ha: boolean; readonly ema8: boolean; readonly ema21: boolean; readonly ema50: boolean; readonly ema100: boolean; readonly sma18: boolean; readonly vwap: boolean; readonly hma21: boolean; readonly moxy: boolean }
export const DEFAULT_INDICATORS: Indicators = { ha: true, ema8: false, ema21: true, ema50: true, ema100: false, sma18: false, vwap: false, hma21: false, moxy: true }
export const LINE_COLOURS: Readonly<Record<'ema8' | 'ema21' | 'ema50' | 'ema100' | 'sma18' | 'vwap', string>> = { ema8: '#e2e8f0', ema21: '#f97316', ema50: '#a78bfa', ema100: '#22d3ee', sma18: '#94a3b8', vwap: '#f472b6' }
export const TOGGLES: readonly { readonly key: keyof Indicators; readonly label: string }[] = [
  { key: 'ha', label: 'HA' }, { key: 'ema8', label: 'EMA 8' }, { key: 'ema21', label: 'EMA 21' }, { key: 'ema50', label: 'EMA 50' }, { key: 'ema100', label: 'EMA 100' }, { key: 'sma18', label: 'SMA 18' }, { key: 'vwap', label: 'VWAP' }, { key: 'hma21', label: 'HMA 21' }, { key: 'moxy', label: 'MOXY' },
]
