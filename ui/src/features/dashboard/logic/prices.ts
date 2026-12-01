const DISPLAY_ORDER = ['ES', 'SPX', 'SPY', 'VIX', 'NQ', 'QQQ', 'IWM', 'TQQQ', 'GLD']

/** Known symbols first in a fixed order, then any others alphabetically. */
export function orderSymbols(symbols: readonly string[]): string[] {
  const known = DISPLAY_ORDER.filter((s) => symbols.includes(s))
  return [...known, ...symbols.filter((s) => !DISPLAY_ORDER.includes(s)).sort()]
}
