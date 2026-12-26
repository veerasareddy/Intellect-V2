import type { Manual } from '@/data/manual'
import type { Positions } from '@/data/positions'
import type { Contract } from '../logic/market'
import type { ChainFeed, Market } from '../useMarket'
import type { useStripActions } from '../useStripActions'
import type { Switcher } from '../useSwitch'
import type { TicketSession } from '../useTicketSession'
import { ConflictDialog } from './ConflictDialog'
import { LegendDialog } from './LegendDialog'
import { OrderConfirm } from './OrderConfirm'
import { StripDialogs } from './StripDialogs'
import { StrikeChartModal } from './StrikeChartModal'
interface DialogsProps {
  readonly data: Manual
  readonly market: Market
  readonly chain: ChainFeed
  readonly contract: Contract | null
  readonly strip: Positions | null
  readonly session: TicketSession
  readonly sw: Switcher
  readonly actions: ReturnType<typeof useStripActions>
  readonly legend: boolean
  readonly onLegend: (open: boolean) => void
  readonly strikeChart: boolean
  readonly onStrikeChart: (open: boolean) => void
}
/** Every dialog on the page. Each one opens only for its own reason and sends nothing until it is confirmed. */
export function WorkstationDialogs({ data, market, chain, contract, strip,session, sw, actions, legend, onLegend, strikeChart, onStrikeChart }: DialogsProps) {
  const { flow, option } = session
  return (
    <>
      <OrderConfirm staged={flow.staged} route={data.route} currency={data.currency} label={option?.label ?? ''} busy={flow.busy} notice={flow.notice} onConfirm={flow.commit} onCancel={flow.cancel} />
      <ConflictDialog conflict={sw.conflict} busy={sw.switching !== null} onConfirm={sw.confirm} onCancel={sw.cancel} />
      <StripDialogs action={actions.action} busy={actions.busy} real={data.route.real_money} positions={strip?.summary.positions ?? 0} orders={strip?.summary.working_orders ?? 0} onConfirm={actions.confirm} onClose={actions.dismiss} />
      <StrikeChartModal open={strikeChart} market={market} chain={chain} symbol={data.symbol} currency={data.currency} zone={data.zone} contract={contract} onClose={() => { onStrikeChart(false) }} />
      <LegendDialog open={legend} onClose={() => { onLegend(false) }} />
    </>
  )
}
