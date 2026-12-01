import { KeyValueRow } from '@/shared/KeyValueRow'
import type { HealthSnapshot } from '@/data/health'
import { Gauge } from '@/shared/Gauge'
import { Panel } from '@/shared/Panel'
import { slotPercent, slotTone } from '../logic/gauges'
import { RoleChip } from './RoleChip'
import { useStableMax } from './useStableMax'
import styles from './MarketDataPanel.module.css'

const DATA_BROKER: Readonly<Record<string, string>> = { ibkr: 'IBKR', tastytrade: 'DXFeed', dxfeed: 'DXFeed', tradier: 'Tradier', schwab: 'Schwab' }
const EXEC_BROKER: Readonly<Record<string, string>> = { ibkr: 'IBKR', tastytrade: 'Tastytrade', tradier: 'Tradier', schwab: 'Schwab' }
const label = (names: Readonly<Record<string, string>>, raw: string | undefined): string => (raw ? (names[raw] ?? raw.toUpperCase()) : '')

/** Data source → execution broker, as chips. Unknown routing is shown as unknown, never defaulted to a broker. */
function Routing({ routing }: { routing: HealthSnapshot['broker_routing'] }) {
  const data = label(DATA_BROKER, routing?.data_broker)
  const exec = label(EXEC_BROKER, routing?.execution_broker)
  if (!routing || !data || !exec) {
    return <RoleChip text="routing unknown" hue="unknown" title="The data source and execution broker could not be read. They are unknown, not defaulted to IBKR." />
  }
  if (routing.data_broker === routing.execution_broker) {
    return <RoleChip text={data} hue="feed" title="Market data source and order execution broker" />
  }
  return (
    <>
      <RoleChip text={data} hue="feed" title="Market data source" />
      <span className={styles.arrow}>→</span>
      <RoleChip text={exec} hue="orders" title="Order execution broker" />
    </>
  )
}

export function MarketDataPanel({ snapshot }: { snapshot: HealthSnapshot }) {
  const { mdm, prices, greek_streaming: greeks } = snapshot.data
  const metrics = snapshot.market_data_metrics
  const slots = useStableMax(mdm.total)
  const unlimited = mdm.limit >= 999
  const tone = slotTone(slots, mdm.limit)
  const pricesLive = Object.values(prices).filter((p) => p != null && p > 0).length
  const activeGreeks = Object.entries(greeks).filter(([, n]) => n > 0)
  const totalGreeks = activeGreeks.reduce((sum, [, n]) => sum + n, 0)
  const dataName = label(DATA_BROKER, snapshot.broker_routing?.data_broker)
  return (
    <Panel title="📊 Market Data">
      <KeyValueRow label="Slots">{slots}{unlimited ? ` · ∞${dataName ? ` (${dataName})` : ''}` : ` / ${String(mdm.limit)}`}</KeyValueRow>
      <Gauge percent={slotPercent(slots, mdm.limit)} tone={tone} label="Market data slots in use" />
      {metrics ? <KeyValueRow label="Breakdown"><span className={styles.small}>Prices {metrics.slots_by_type.prices} · Greeks {metrics.slots_by_type.greeks}</span></KeyValueRow> : null}
      <KeyValueRow label="Price Feeds" tone={pricesLive > 0 ? 'good' : 'bad'}>{pricesLive} streaming</KeyValueRow>
      {activeGreeks.map(([symbol, count]) => <KeyValueRow key={symbol} label={`Greeks ${symbol}`}>{count} streaming</KeyValueRow>)}
      <KeyValueRow label="Total Greeks">{totalGreeks}</KeyValueRow>
      <KeyValueRow label="Data Type"><Routing routing={snapshot.broker_routing} /><span className={styles.live}>LIVE</span></KeyValueRow>
      {metrics ? <Extended metrics={metrics} /> : null}
    </Panel>
  )
}

function Extended({ metrics }: { metrics: NonNullable<HealthSnapshot['market_data_metrics']> }) {
  const showContracts = metrics.chain_contracts_live > 0 || metrics.chain_contracts_expected > 0
  return (
    <>
      <hr className={styles.rule} />
      {showContracts ? (
        <KeyValueRow label="Chain Contracts">
          {metrics.chain_contracts_live}{metrics.chain_contracts_expected > 0 ? ` / ${String(metrics.chain_contracts_expected)}` : ''} live
        </KeyValueRow>
      ) : null}
      <KeyValueRow label="Timeframes">{metrics.timeframes_active} active</KeyValueRow>
      <KeyValueRow label="Bars Cached" tone="muted">{metrics.total_bars_cached.toLocaleString()}</KeyValueRow>
    </>
  )
}
