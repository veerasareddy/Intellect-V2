import { useState } from 'react'
import { DEFAULT_INDICATORS, type Indicators } from '@/shared/chart/indicators'
import { Panel } from '@/shared/Panel'
import type { Contract } from '../logic/market'
import type { Market } from '../useMarket'
import { CONTRACT_FRAMES, EngineChart, type Timeframe } from './EngineChart'
import styles from './PriceChart.module.css'

type ChartSource = 'underlying' | 'contract'
interface ChartProps {
  readonly market: Market
  readonly symbol: string
  readonly currency: string
  readonly zone: string
  /** The contract of the engine's chain at the ticket's strike, when there is one. */
  readonly contract: Contract | null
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
/** The chart in the page: the underlying, or the contract chosen in the chain. The strike chart button opens the same contract large. */
export function PriceChart(p: ChartProps) {
  const [on, setOn] = useState<Indicators>(DEFAULT_INDICATORS)
  const [source, setSource] = useState<ChartSource>('underlying')
  const [timeframe, setTimeframe] = useState<Timeframe>('1m')
  const contract = source === 'contract' ? p.contract : null
  const frame = contract !== null && !CONTRACT_FRAMES.includes(timeframe) ? '2m' : timeframe
  return (
    <Panel title="Chart" headerRight={<><Source symbol={p.symbol} label={p.contract?.label ?? null} source={contract === null ? 'underlying' : 'contract'} onSource={setSource} />{p.contract ? <button type="button" className={styles.open} onClick={p.onOpenStrike} title="Open the chosen contract's chart, large">⤢ Strike chart</button> : null}</>} className={styles.panel} bodyClassName={styles.body}>
      <EngineChart market={p.market} symbol={p.symbol} contractId={contract?.contractId ?? null} frame={frame} on={on} currency={p.currency} zone={p.zone} height={300} moxyHeight={90} onFrame={setTimeframe} onToggle={(key) => { setOn((o) => ({ ...o, [key]: !o[key] })) }} />
    </Panel>
  )
}
