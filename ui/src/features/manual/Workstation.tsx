import { useState } from 'react'
import type { TicketEngine } from '@/data/ticketEngine'
import type { Actions } from '@/shared/positions/useActions'
import { isOld } from '@/shared/useAsked'
import { followOrder } from './logic/follow'
import { atStrike } from './logic/market'
import { Banners } from './parts/Banners'
import { ChainPanel } from './parts/ChainPanel'
import { InstrumentTabs } from './parts/InstrumentTabs'
import { MetricsStrip } from './parts/MetricsStrip'
import { PriceChart } from './parts/PriceChart'
import { SpreadLine } from './parts/SpreadLine'
import { StripArea } from './parts/StripArea'
import { TicketPanel } from './parts/TicketPanel'
import { WorkstationDialogs } from './parts/WorkstationDialogs'
import type { Book } from './useBook'
import type { Entry } from './useEntry'
import { useManualKeys } from './useManualKeys'
import { CONTEXT_MS, useChain, useVix, type Market } from './useMarket'
import { useTicketSession } from './useTicketSession'
import styles from './Workstation.module.css'

interface WorkstationProps {
  readonly symbol: string
  readonly market: Market
  /** The commands on what is held live above the instrument, so a change of it forgets none. */
  readonly actions: Actions
  readonly orders: TicketEngine
  readonly book: Book
  readonly entry: Entry
  readonly onInstrument: (symbol: string) => void
  readonly legend: boolean
  readonly onLegend: (open: boolean) => void
}

/** The VIX for the gauge, and the word on how current it is. */
function vixShown(market: Market, vix: ReturnType<typeof useVix>) {
  const old = isOld(vix, CONTEXT_MS, Date.now()) || market.quoteProblem('VIX') !== null
  return { vix: market.known ? (vix.data?.vix ?? null) : null, vixQuality: old ? 'STALE' as const : (market.quoteOf('VIX')?.quality ?? null) }
}

/** The whole Manual workstation for one instrument. Remounted when the instrument changes, so nothing carries over from the last one. */
export function Workstation({ symbol, market, actions, orders,book, entry, onInstrument, legend, onLegend }: WorkstationProps) {
  const chain = useChain(market.engine, symbol)
  // Nothing of a chain whose source is not known is shown, so nothing of it can be ordered.
  const known = market.known ? chain.data : null
  const session = useTicketSession({ symbol, chain: known, engine: orders, route: book.route, entry })
  const [strikeChart, setStrikeChart] = useState(false)
  const [picked, setPicked] = useState<string | null>(null)
  const mine = book.positions.filter((p) => p.contract?.instrument === symbol)
  // The row the keys exit: the one the owner clicked, else the one of the contract on the ticket, else the only one.
  const selected = mine.find((p) => p.trade_id === picked) ?? mine.find((p) => p.contract?.contract_id === session.contract?.contractId) ?? (mine.length === 1 ? mine[0] : undefined) ?? null
  const vix = useVix(market.engine)
  const contract = atStrike(known, session.ticket.strike, session.ticket.right)
  const followed = entry.placed === null ? null : followOrder(entry.placed, book.orders ?? [], book.positions, book.old)
  useManualKeys({ symbol, session, selectedRow: selected, pending: actions.pending, legend, onLegend, onInstrument, onAsk: actions.ask })
  const openChart = (): void => { setStrikeChart(true) }
  return (
    <div className={styles.body}>
      <MetricsStrip book={book} {...vixShown(market, vix)} />
      <Banners book={book} />
      <InstrumentTabs selected={symbol} market={market} onSelect={onInstrument} />
      <div className={styles.grid}>
        <PriceChart market={market} symbol={symbol} currency="USD" contract={contract} onOpenStrike={openChart} />
        <ChainPanel symbol={symbol} feed={chain} known={market.known} sourceProblem={market.readiness.problem} strike={session.ticket.strike} right={session.ticket.right} positions={book.positions} orders={book.orders ?? []} onLoad={(right, strike, entryKey) => { session.dispatch({ kind: 'load', right, strike, ...(entryKey === undefined ? {} : { entry: entryKey }) }) }} onChart={(right, strike) => { session.dispatch({ kind: 'load', right, strike }); openChart() }} />
        <TicketPanel symbol={symbol} session={session} route={book.route} entry={entry} followed={followed} onChart={openChart} />
      </div>
      <StripArea symbol={symbol} book={book} actions={actions} selected={selected?.trade_id ?? null} onSelect={setPicked} />
      <SpreadLine />
      <WorkstationDialogs symbol={symbol} market={market} chain={chain} route={book.route} entry={entry} session={session} legend={legend} onLegend={onLegend} strikeChart={strikeChart} onStrikeChart={setStrikeChart} />
    </div>
  )
}
