import type { Route } from '../logic/route'
import type { Entry } from '../useEntry'
import type { ChainFeed, Market } from '../useMarket'
import type { TicketSession } from '../useTicketSession'
import { LegendDialog } from './LegendDialog'
import { OrderConfirm } from './OrderConfirm'
import { StrikeChartModal } from './StrikeChartModal'

interface DialogsProps {
  readonly symbol: string
  readonly market: Market
  readonly chain: ChainFeed
  readonly route: Route
  readonly entry: Entry
  readonly session: TicketSession
  readonly legend: boolean
  readonly onLegend: (open: boolean) => void
  readonly strikeChart: boolean
  readonly onStrikeChart: (open: boolean) => void
}

/** The ticket's dialogs, the strike chart and the keys. Each opens only for its own reason and sends nothing until it is confirmed. */
export function WorkstationDialogs({ symbol, market, chain, route, entry, session, legend, onLegend, strikeChart, onStrikeChart }: DialogsProps) {
  const { flow, contract } = session
  return (
    <>
      <OrderConfirm staged={flow.staged} route={route} label={contract?.label ?? ''} busy={entry.busy} notice={flow.notice} onConfirm={flow.commit} onCancel={flow.cancel} />
      <StrikeChartModal open={strikeChart} market={market} chain={chain} symbol={symbol} currency="USD" contract={contract} onClose={() => { onStrikeChart(false) }} />
      <LegendDialog open={legend} onClose={() => { onLegend(false) }} />
    </>
  )
}
