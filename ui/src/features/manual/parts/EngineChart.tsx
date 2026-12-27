import { useMemo } from 'react'
import type { BarsRequest } from '@/contract/types'
import { CandleChart } from '@/shared/chart/CandleChart'
import { ChartToolbar } from '@/shared/chart/ChartToolbar'
import { chartOf } from '@/shared/chart/engineBars'
import type { Indicators } from '@/shared/chart/indicators'
import { Stale } from '@/shared/Stale'
import { shadedNote, sourceLine } from '../logic/market'
import { CHAIN_MS, useChartBars, type Market } from '../useMarket'
import styles from './EngineChart.module.css'

export type Timeframe = BarsRequest['tf']
const UNDERLYING_FRAMES: readonly Timeframe[] = ['1m', '2m', '5m', '10m', '15m']
export const CONTRACT_FRAMES: readonly Timeframe[] = ['2m', '5m', '15m']
const NO_VOLUME = 'No traded volume, so there is no VWAP.'

interface Props {
  readonly market: Market
  readonly symbol: string
  /** Null draws the instrument itself; an id draws that contract and nothing else. */
  readonly contractId: string | null
  readonly frame: Timeframe
  readonly on: Indicators
  readonly currency: string
  readonly zone: string
  readonly height: number
  readonly moxyHeight: number
  readonly onFrame: (frame: Timeframe) => void
  readonly onToggle: (key: keyof Indicators) => void
}

/** The candles, that there are none, or why they are not here yet. */
function Candles({ p, asked }: { readonly p: Props; readonly asked: ReturnType<typeof useChartBars> }) {
  const { data, problem } = asked
  const chart = useMemo(() => (data === null ? null : chartOf(data)), [data])
  // Without the source of the figures none is drawn, so a failed question for it is said too.
  const failed = problem ?? (p.market.known ? null : p.market.readiness.problem)
  if (!p.market.known || data === null || chart === null) return <p className={styles.empty} role="status">{failed === null ? 'Loading the chart…' : `The chart could not be loaded. ${failed}`}</p>
  // Above the chart: the panel scrolls, and what stands under the chart is out of sight.
  return (
    <>
      <Stale asked={asked} everyMs={CHAIN_MS} className={styles.stale} />
      {data.bars.length === 0 ? <p className={styles.empty} role="status">There are no bars of {p.symbol} yet.</p> : (
        <CandleChart bars={chart} currency={p.currency} zone={p.zone} on={p.on} height={p.height} moxyHeight={p.moxyHeight} shadeHistory note={shadedNote(data.origins)} />
      )}
    </>
  )
}

/** The toolbar and the engine's bars of one instrument or one contract, with where they came from. */
export function EngineChart(p: Props) {
  const asked = useChartBars(p.market.engine, p.symbol, p.frame, p.contractId)
  const frames = p.contractId === null ? UNDERLYING_FRAMES : CONTRACT_FRAMES
  const pick = (chosen: string): void => { const frame = frames.find((f) => f === chosen); if (frame) p.onFrame(frame) }
  // The source stands in the row of the buttons, so it takes no height from the chart.
  const drawn = p.market.known && asked.data !== null && asked.data.bars.length > 0
  return (
    <>
      <ChartToolbar frames={frames} frame={p.frame} on={p.on} onFrame={pick} onToggle={p.onToggle} volumeNote={asked.data?.vwap === null ? NO_VOLUME : undefined}
        beside={drawn ? <span className={styles.source}>{sourceLine(p.market.readinessOf(p.symbol)?.source ?? null)}</span> : null} />
      <Candles p={p} asked={asked} />
    </>
  )
}
