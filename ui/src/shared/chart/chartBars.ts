// What a chart needs to draw: the candles, the Heikin-Ashi candles, the lines and the Moxy panel. The Manual page's bars and a trade study's bars both have this shape.
export interface ChartCandle { readonly t: string; readonly o: number; readonly h: number; readonly l: number; readonly c: number }
export interface ChartBars {
  readonly bars: readonly ChartCandle[]
  readonly ha: readonly ChartCandle[]
  /** Where each bar came from, in the order of `bars`: stored vendor history, or seen live. A chart that shows the difference shades the history. */
  readonly origins?: readonly ('live' | 'vendor_hist' | 'snapshot')[]
  readonly ema: Readonly<Record<string, readonly (number | null)[]>>
  readonly sma18: readonly (number | null)[]
  readonly vwap: readonly (number | null)[]
  readonly hma: Readonly<Record<string, readonly (number | null)[]>>
  readonly moxy: {
    readonly points: readonly ({ readonly mom: number; readonly signal: number; readonly hist: number } | null)[]
    readonly state: { readonly mom: 'BULL' | 'BEAR'; readonly accel: 'UP' | 'DOWN'; readonly zero: 'ABOVE' | 'BELOW'; readonly mom_value: number; readonly hist_value: number } | null
  }
}
