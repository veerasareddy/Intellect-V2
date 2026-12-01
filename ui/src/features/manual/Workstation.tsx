import { useState } from 'react'
import type { Manual } from '@/data/manual'
import type { Positions } from '@/data/positions'
import { Banners } from './parts/Banners'
import { ChainPanel } from './parts/ChainPanel'
import { InstrumentTabs } from './parts/InstrumentTabs'
import { MetricsStrip } from './parts/MetricsStrip'
import { PriceChart, type ChartSource } from './parts/PriceChart'
import { SpreadLine } from './parts/SpreadLine'
import { StripArea } from './parts/StripArea'
import { TicketPanel } from './parts/TicketPanel'
import { WorkstationDialogs } from './parts/WorkstationDialogs'
import { useBars } from './useBars'
import { useManualKeys } from './useManualKeys'
import { useStripActions } from './useStripActions'
import { useStripView } from './useStripView'
import { useSwitch } from './useSwitch'
import { useTicketSession } from './useTicketSession'
import styles from './Workstation.module.css'
interface WorkstationProps { readonly data: Manual; readonly stale: boolean; readonly strip: Positions | null; readonly reload: () => void; readonly reloadStrip: () => void; readonly legend: boolean; readonly onLegend: (open: boolean) => void }
function Chart({ data, contract, label, onOpenStrike }: { data: Manual; contract: string | null; label: string | null; onOpenStrike: () => void }) {
  const [source, setSource] = useState<ChartSource>('underlying')
  const [timeframe, setTimeframe] = useState('1m')
  const useContract = source === 'contract' && contract !== null
  const feed = useBars(data.symbol, useContract && !['2m', '5m', '15m'].includes(timeframe) ? '2m' : timeframe, useContract ? contract : null)
  return <PriceChart symbol={data.symbol} currency={data.currency} zone={data.zone} contractLabel={label} source={useContract ? 'contract' : 'underlying'} timeframe={feed.state === 'ready' ? feed.value.timeframe : timeframe} feed={feed} onSource={setSource} onTimeframe={setTimeframe} onOpenStrike={onOpenStrike} />
}
/** The whole Manual workstation for one instrument. Remounted when the instrument changes, so nothing carries over from the last one. */
export function Workstation({ data, stale, strip, reload, reloadStrip, legend, onLegend }: WorkstationProps) {
  const session = useTicketSession(data, strip, reloadStrip)
  const [strikeChart, setStrikeChart] = useState(false)
  const sw = useSwitch(data.symbol, reload)
  const actions = useStripActions(reloadStrip)
  const view = useStripView(strip, data.symbol, session.contractId)
  const dialogOpen = session.flow.staged?.mode === 'confirm' || sw.conflict !== null || actions.action !== null
  useManualKeys({ data, session, selectedRow: view.selected, dialogOpen, legend, onLegend, onInstrument: sw.request, onAsk: actions.ask })
  return (
    <div className={styles.body}>
      <MetricsStrip data={data} strip={strip} />
      <Banners data={data} stale={stale} switching={sw.switching} switchError={sw.error} />
      <InstrumentTabs instruments={data.instruments} switching={sw.switching} history={{ ready: data.readiness.ready, total: data.readiness.total, reason: data.readiness.blocking_reason }} onSelect={sw.request} />
      <div className={styles.grid}>
        <Chart data={data} contract={session.contractId} label={session.option?.label ?? null} onOpenStrike={() => { setStrikeChart(true) }} />
        <ChainPanel data={data} strike={session.ticket.strike} right={session.ticket.right} positions={view.positions} orders={view.orders} onLoad={(right, strike, entry) => { session.dispatch({ kind: 'load', right, strike, ...(entry === undefined ? {} : { entry }) }) }} onChart={(right, strike) => { session.dispatch({ kind: 'load', right, strike }); setStrikeChart(true) }} />
        <TicketPanel data={data} session={session} onChart={() => { setStrikeChart(true) }} />
      </div>
      <StripArea symbol={data.symbol} strip={strip} view={view} actions={actions} />
      <SpreadLine open={data.spreads_open} />
      <WorkstationDialogs data={data} strip={strip} session={session} sw={sw} actions={actions} legend={legend} onLegend={onLegend} strikeChart={strikeChart} onStrikeChart={setStrikeChart} />
    </div>
  )
}
