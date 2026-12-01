import { useState } from 'react'
import type { HealthSnapshot } from '@/data/health'
import { Tabs } from '@/shared/Tabs'
import { CandlesPanel } from '../panels/CandlesPanel'
import { ChainPanel } from '../panels/ChainPanel'
import { FlowPanel } from '../panels/FlowPanel'
import { InstrumentPanel } from '../panels/InstrumentPanel'
import { MarketDataPanel } from '../panels/MarketDataPanel'
import { PipelineStrip } from '../panels/PipelineStrip'
import { PricesPanel } from '../panels/PricesPanel'
import { SystemPanel } from '../panels/SystemPanel'
import type { Dashboard } from '../useDashboard'
import styles from './Command.module.css'
type Tab = 'markets' | 'candles' | 'system'
const TABS = [{ key: 'markets', label: 'Markets' }, { key: 'candles', label: 'Candles and flow' }, { key: 'system', label: 'System' }] as const
/** Everything V1's Health page showed, kept whole and one press away: prices, the trading instrument and its chain; candles and the 0DTE flow; the engine's own figures and the pipeline. */
export function LiveDetails({ snapshot, dashboard }: { readonly snapshot: HealthSnapshot; readonly dashboard: Dashboard }) {
  const [tab, setTab] = useState<Tab>('markets')
  const { data } = snapshot
  const chainSymbol = (data.instrument.configured_trade ?? 'ES').toUpperCase()
  const flowInfo = data.symbols[dashboard.flowSymbol]
  return (
    <section className={styles.details} aria-label="Live details">
      <p className={styles.caption}>Live details <span>everything V1 showed, one press away</span></p>
      <Tabs label="Live details" tabs={TABS} current={tab} onChange={setTab} />
      {tab === 'markets' ? (
        <div className={styles.markets}>
          <PricesPanel data={data} />
          <InstrumentPanel data={data} />
          <ChainPanel symbol={chainSymbol} info={data.symbols[chainSymbol]} />
        </div>
      ) : null}
      {tab === 'candles' ? (
        <div className={styles.candles}>
          <CandlesPanel candles={data.candles} />
          <FlowPanel symbol={dashboard.flowSymbol === 'SPX' ? 'SPX' : 'ES'} atm={flowInfo?.atm_band?.atm} snapshot={dashboard.flow.snapshot} history={dashboard.flow.history} />
        </div>
      ) : null}
      {tab === 'system' ? (
        <>
          <div className={styles.system}><MarketDataPanel snapshot={snapshot} /><SystemPanel snapshot={snapshot} /></div>
          <PipelineStrip view={dashboard.pipeline} />
        </>
      ) : null}
    </section>
  )
}
