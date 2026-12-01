// Groups the backend's candle-health rows by symbol and orders each symbol's timeframes small → large.
import type { CandleStatus } from '@/data/health'

const FALLBACK_SYMBOLS = ['ES', 'SPX', 'SPY', 'QQQ', 'NQ', 'VIX', 'IWM', 'TQQQ', 'GLD']

const TIMEFRAME_ORDER: Readonly<Record<string, number>> = {
  '1 min': 1, '2 mins': 2, '5 mins': 3, '10 mins': 4, '15 mins': 5, '30 mins': 6, '1 hour': 7, '4 hours': 8, '1 day': 9, '1 week': 10,
}

interface CandleGroup {
  readonly symbol: string
  readonly rows: readonly CandleStatus[]
}

export function groupCandles(candles: readonly CandleStatus[], scannable: readonly string[]): CandleGroup[] {
  const wanted = scannable.length > 0 ? scannable : FALLBACK_SYMBOLS
  return wanted
    .map((symbol) => ({
      symbol,
      rows: candles.filter((c) => c.symbol === symbol).sort((a, b) => (TIMEFRAME_ORDER[a.timeframe] ?? 99) - (TIMEFRAME_ORDER[b.timeframe] ?? 99)),
    }))
    .filter((group) => group.rows.length > 0)
}

type Freshness = 'none' | 'stale' | 'fresh'

/** Decided only by the backend's `ok` flag: it knows each timeframe's real freshness limit. */
export const candleFreshness = (row: Pick<CandleStatus, 'ok' | 'bars'>): Freshness =>
  row.bars === 0 ? 'none' : row.ok ? 'fresh' : 'stale'
