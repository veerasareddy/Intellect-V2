import { useState } from 'react'
import type { Manual } from '@/data/manual'
import type { Positions } from '@/data/positions'
import { NeedsApp } from '@/shared/NeedsApp'
import { isOld } from '@/shared/useAsked'
import { atStrike, TRADED } from './logic/market'
import { Banners } from './parts/Banners'
import { ChainPanel } from './parts/ChainPanel'
import { InstrumentTabs } from './parts/InstrumentTabs'
import { MetricsStrip } from './parts/MetricsStrip'
import { PriceChart } from './parts/PriceChart'
import { SpreadLine } from './parts/SpreadLine'
import { StripArea } from './parts/StripArea'
import { TicketPanel } from './parts/TicketPanel'
import { WorkstationDialogs } from './parts/WorkstationDialogs'
import { useManualKeys } from './useManualKeys'
import { CONTEXT_MS, useChain, useVix, type Market } from './useMarket'
import { useStripActions } from './useStripActions'
import { useStripView } from './useStripView'
import { useSwitch } from './useSwitch'
import { useTicketSession } from './useTicketSession'
import styles from './Workstation.module.css'

interface WorkstationProps { readonly data: Manual; readonly market: Market; readonly stale: boolean; readonly strip: Positions | null; readonly reload: () => void; readonly reloadStrip: () => void; readonly legend: boolean; readonly onLegend: (open: boolean) => void }

/** The VIX for the gauge, and the word on how current it is. */
function vixShown(market: Market, vix: ReturnType<typeof useVix>) {
  const old = isOld(vix, CONTEXT_MS, Date.now()) || market.quoteProblem('VIX') !== null
  return { vix: market.known ? (vix.data?.vix ?? null) : null, vixQuality: old ? 'STALE' as const : (market.quoteOf('VIX')?.quality ?? null) }
}

/** The whole Manual workstation for one instrument. Remounted when the instrument changes, so nothing carries over from the last one. */
export function Workstation({ data, market, stale, strip, reload, reloadStrip, legend, onLegend }: WorkstationProps) {
  const session = useTicketSession(data, strip, reloadStrip)
  const [strikeChart, setStrikeChart] = useState(false)
  const sw = useSwitch(data.symbol, reload)
  const actions = useStripActions(reloadStrip)
  const view = useStripView(strip, data.symbol, session.contractId)
  const chain = useChain(market.engine, data.symbol)
  const vix = useVix(market.engine)
  // The engine's contract at the strike and side of the ticket, for the charts. No price of it goes into the ticket.
  const contract = atStrike(market.known ? chain.data : null, session.ticket.strike, session.ticket.right)
  useManualKeys({ data, session, selectedRow: view.selected, legend, onLegend, onInstrument: sw.request, onAsk: actions.ask })
  const openChart = (): void => { setStrikeChart(true) }
  return (
    <div className={styles.body}>
      <MetricsStrip data={data} strip={strip} inApp={market.engine !== null} {...vixShown(market, vix)} />
      <Banners data={data} inApp={market.engine !== null} stale={stale} switching={sw.switching} switchError={sw.error} />
      <InstrumentTabs instruments={data.instruments.filter((i) => TRADED.includes(i.symbol))} market={market} switching={sw.switching} onSelect={sw.request} />
      <div className={styles.grid}>
        {market.engine === null ? <div className={styles.need}><NeedsApp title="Chart and option chain" /></div> : (
          <>
            <PriceChart market={market} symbol={data.symbol} currency={data.currency} zone={data.zone} contract={contract} onOpenStrike={openChart} />
            <ChainPanel symbol={data.symbol} feed={chain} known={market.known} sourceProblem={market.readiness.problem} strike={session.ticket.strike} right={session.ticket.right} positions={view.positions} orders={view.orders} onLoad={(right, strike, entry) => { session.dispatch({ kind: 'load', right, strike, ...(entry === undefined ? {} : { entry }) }) }} onChart={(right, strike) => { session.dispatch({ kind: 'load', right, strike }); openChart() }} />
          </>
        )}
        <TicketPanel data={data} session={session} oldPrices={market.engine !== null} onChart={openChart} />
      </div>
      <StripArea symbol={data.symbol} strip={strip} view={view} actions={actions} />
      <SpreadLine open={data.spreads_open} />
      <WorkstationDialogs data={data} market={market} chain={chain} contract={contract}strip={strip} session={session} sw={sw} actions={actions} legend={legend} onLegend={onLegend} strikeChart={strikeChart} onStrikeChart={setStrikeChart} />
    </div>
  )
}
