import type { Positions } from '@/data/positions'
import { CommandBanner } from '@/shared/CommandBanner'
import type { StripView } from '../useStripView'
import type { useStripActions } from '../useStripActions'
import { OrdersStrip } from './OrdersStrip'
import { PositionsStrip } from './PositionsStrip'
import styles from './StripArea.module.css'
interface AreaProps { readonly symbol: string; readonly strip: Positions | null; readonly view: StripView; readonly actions: ReturnType<typeof useStripActions> }
/** The working orders and positions of the instrument on screen. If they could not be loaded the strip says so instead of looking empty. */
export function StripArea({ symbol, strip, view, actions }: AreaProps) {
  return (
    <>
      <CommandBanner banner={actions.banner} onClose={actions.clearBanner} />
      <div className={styles.strip}>
        <OrdersStrip symbol={symbol} orders={view.orders} busy={actions.busy} onAsk={actions.ask} />
        <PositionsStrip symbol={symbol} rows={view.positions} selected={view.selected?.trade_id ?? null} busy={actions.busy} onSelect={view.select} onAsk={actions.ask} />
      </div>
      {strip === null ? <p className={styles.note} role="alert">Positions and orders could not be loaded. Do not rely on this strip.</p> : null}
    </>
  )
}
