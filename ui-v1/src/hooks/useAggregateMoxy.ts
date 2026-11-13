/**
 * useAggregateMoxy — polls GET /api/options/moxy-aggregate/{symbol}
 *
 * Polls every 30 seconds. Accumulates each response point into a
 * session-only in-memory time series (max 120 points = 60 minutes).
 * History is never persisted — it resets on page refresh.
 *
 * Returns:
 *   current   — the latest raw response from the server
 *   history   — accumulated AggMoxyPoint[] for charting
 *
 * The history array is what the AggregateMoxySide SVG chart draws.
 * "Collecting data..." is shown until history.length >= 3.
 *
 * Uses useRef for the accumulator (survives re-renders without triggering
 * them) and useState for the display copy (triggers re-render on new point).
 *
 * @author  Veera Sareddy
 * @product Intellect FinLab
 */
import { useEffect, useRef, useState } from 'react'
import { useApi } from './useApi'

// ── Types ─────────────────────────────────────────────────────────────────────

export interface AggMoxySide {
  strikes_counted: number
  strikes_warm:    number
  coverage_pct:    number
  signal:          'BULL' | 'BEAR' | 'NEUTRAL'
  avg_momentum:    number | null
  avg_signal:      number | null
  hist_sum:        number | null
  bull_pct:        number | null
  mom_bull:        boolean | null
  accel_up:        boolean | null
  above_zero:      boolean | null
  /** Full session bar series — averaged across all warm strikes Δ10–70 */
  bars:            AggMoxyBar[]
}

/** One averaged bar in the aggregate Moxy time series */
export interface AggMoxyBar {
  mom:        number
  sig:        number
  hist:       number
  hist_color: 'green' | 'dark_green' | 'red' | 'dark_red'
  warm:       boolean
  /** Fraction of contributing strikes that were warm at this bar (0.0–1.0).
   *  Diagnostic only — warm=true when warm_frac >= 0.60. */
  warm_frac?: number
  mom_bull:   boolean
  accel_up:   boolean
  above_zero: boolean
}

export interface AggMoxyResponse {
  status:          'ok' | 'warming'
  symbol:          string
  timestamp:       string
  call:            AggMoxySide | null
  put:             AggMoxySide | null
  combined_signal: 'BULL' | 'BEAR' | 'NEUTRAL'
  data_source:     'ibkr' | 'dxfeed' | 'unknown'
  delta_min:       number
  delta_max:       number
}

/** One accumulated time-series data point */
export interface AggMoxyPoint {
  t:                 Date
  call_avg_momentum: number
  call_avg_signal:   number
  call_hist_sum:     number
  put_avg_momentum:  number
  put_avg_signal:    number
  put_hist_sum:      number
}

// ── Hook ──────────────────────────────────────────────────────────────────────

const MAX_HISTORY = 120  // 60 minutes at 30s interval

export function useAggregateMoxy(symbol: string | null) {
  const historyRef = useRef<AggMoxyPoint[]>([])
  const [history, setHistory] = useState<AggMoxyPoint[]>([])

  const { data } = useApi<AggMoxyResponse>(
    ['moxy-aggregate', symbol ?? '__none__'],
    symbol ? `/api/options/moxy-aggregate/${encodeURIComponent(symbol)}` : '/api/options/moxy-aggregate/SPX',
    30_000,
  )

  useEffect(() => {
    if (!data || data.status !== 'ok') return
    if (!data.call || !data.put) return
    // Only accumulate if both sides have actual data
    if (data.call.avg_momentum === null && data.put.avg_momentum === null) return

    const point: AggMoxyPoint = {
      t:                 new Date(),
      call_avg_momentum: data.call.avg_momentum ?? 0,
      call_avg_signal:   data.call.avg_signal   ?? 0,
      call_hist_sum:     data.call.hist_sum      ?? 0,
      put_avg_momentum:  data.put.avg_momentum   ?? 0,
      put_avg_signal:    data.put.avg_signal     ?? 0,
      put_hist_sum:      data.put.hist_sum       ?? 0,
    }

    const updated = [...historyRef.current, point].slice(-MAX_HISTORY)
    historyRef.current = updated
    setHistory([...updated])
  }, [data])

  return { current: data ?? null, history }
}
