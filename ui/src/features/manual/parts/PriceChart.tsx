import { useState } from 'react'
import type { Bars } from '@/data/manual'
import { Panel } from '@/shared/Panel'
import type { Feed } from '@/shared/useFeed'
import { DEFAULT_INDICATORS, type Indicators } from '@/shared/chart/indicators'
import { CandleChart } from '@/shared/chart/CandleChart'
import { ChartToolbar } from '@/shared/chart/ChartToolbar'
import styles from './PriceChart.module.css'
export type ChartSource = 'underlying' | 'contract'
interface ChartProps {
  readonly symbol: string
  readonly currency: string
  readonly zone: string
  readonly contractLabel: string | null
  readonly source: ChartSource
  readonly timeframe: string
  readonly feed: Feed<Bars>
  readonly onSource: (s: ChartSource) => void
  readonly onTimeframe: (t: string) => void
  readonly onOpenStrike: () => void
}
function Source({ symbol, label, source, onSource }: { symbol: string; label: string | null; source: ChartSource; onSource: (s: ChartSource) => void }) {
  return (
    <span className={styles.toggle} role="group" aria-label="Chart source">
      <button type="button" aria-pressed={source === 'underlying'} onClick={() => { onSource('underlying') }}>{symbol}</button>
      {label ? <button type="button" aria-pressed={source === 'contract'} onClick={() => { onSource('contract') }}>{label}</button> : null}
    </span>
  )
}
/** The chart in the page: the underlying, or the contract loaded in the ticket. The strike chart button opens the same contract large. */
export function PriceChart(p: ChartProps) {
  const [on, setOn] = useState<Indicators>(DEFAULT_INDICATORS)
  const bars = p.feed.state === 'ready' ? p.feed.value : null
  return (
    <Panel title="Chart" headerRight={<><Source symbol={p.symbol} label={p.contractLabel} source={p.source} onSource={p.onSource} />{p.contractLabel ? <button type="button" className={styles.open} onClick={p.onOpenStrike} title="Open the loaded contract's chart, large">⤢ Strike chart</button> : null}</>} className={styles.panel} bodyClassName={styles.body}>
      <ChartToolbar frames={bars?.frames ?? [p.timeframe]} frame={p.timeframe} on={on} onFrame={p.onTimeframe} onToggle={(key) => { setOn((o) => ({ ...o, [key]: !o[key] })) }} volumeNote={bars?.volume_note} />
      {bars ? <CandleChart bars={bars} currency={p.currency} zone={p.zone} on={on} height={300} moxyHeight={90} /> : <p className={styles.empty} role="status">{p.feed.state === 'failed' ? 'The chart could not be loaded.' : 'Loading the chart…'}</p>}
      {p.feed.state === 'ready' && p.feed.stale ? <p className={styles.stale} role="status">Chart not updating: showing the last bars received.</p> : null}
    </Panel>
  )
}
