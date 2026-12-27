// The engine's bars as a chart draws them: texts become the numbers that a drawing needs. Nothing here
// works out a figure.
import type { ChartBars as Answer } from '@/contract/types'
import type { ChartBars } from './chartBars'

const numbers = (line: readonly (string | null)[]): (number | null)[] => line.map((v) => (v === null ? null : Number(v)))
const candle = (t: string, b: { open: string; high: string; low: string; close: string }) => ({ t, o: Number(b.open), h: Number(b.high), l: Number(b.low), c: Number(b.close) })

function moxyOf({ moxy, moxy_state: state }: Answer): ChartBars['moxy'] {
  const points = moxy.map((p) => (p === null ? null : { mom: Number(p.momentum), signal: Number(p.signal), hist: Number(p.histogram) }))
  const last = points[points.length - 1]
  if (state === null || !last) return { points, state: null }
  return { points, state: { mom: state.momentum, accel: state.acceleration, zero: state.zero_line, mom_value: last.mom, hist_value: last.hist } }
}

export function chartOf(answer: Answer): ChartBars {
  const at = (i: number): string => answer.bars[i]?.start ?? ''
  return {
    bars: answer.bars.map((b) => candle(b.start, b)),
    ha: answer.heikin_ashi.map((b, i) => candle(at(i), b)),
    // The chart shades one kind: history and snapshots were both not seen live.
    origins: answer.origins.map((o) => (o === 'live' ? 'live' : 'vendor_hist')),
    ema: { '8': numbers(answer.ema_8), '21': numbers(answer.ema_21), '50': numbers(answer.ema_50), '100': numbers(answer.ema_100) },
    sma18: numbers(answer.sma_18),
    vwap: answer.vwap === null ? answer.bars.map(() => null) : numbers(answer.vwap),
    hma: { '21': numbers(answer.hma_21) },
    moxy: moxyOf(answer),
  }
}
