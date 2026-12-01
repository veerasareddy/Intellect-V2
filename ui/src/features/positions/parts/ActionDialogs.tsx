import type { PositionRow, WorkingOrder } from '@/data/positions'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { formatMoney } from '@/shared/money'
import type { Action } from '../actions'
import { confirmationFor } from '../logic/dialogText'
import { PriceDialog } from '@/shared/PriceDialog'
interface ActionDialogsProps {
  readonly action: Action | null
  readonly busy: boolean
  readonly real: boolean
  readonly positions: number
  readonly orders: number
  readonly onConfirm: (price?: number, qty?: number) => void
  readonly onClose: () => void
}
type Send = (price?: number, qty?: number) => void
const quote = (bid: number | null, ask: number | null, currency: string): string => `bid ${bid === null ? '—' : formatMoney(bid, currency)} / ask ${ask === null ? '—' : formatMoney(ask, currency)}`
const reference = (row: PositionRow): string => `${row.contract} · ${quote(row.bid, row.ask, row.currency)} · entry ${formatMoney(row.avg_cost, row.currency, { decimals: 4 })}`
const orderReference = (o: WorkingOrder): string => `${o.contract} · ${quote(o.bid, o.ask, o.currency)}${o.entry_px === null ? '' : ` · entry ${formatMoney(o.entry_px, o.currency, { decimals: 4 })}`}`
function Words({ action, busy, real, positions, orders, onConfirm, onClose }: ActionDialogsProps) {
  const text = confirmationFor(action, real, positions, orders)
  return <ConfirmDialog open={text !== null} title={text?.title ?? ''} message={text?.message ?? ''} confirmLabel={busy ? 'Sending…' : (text?.confirmLabel ?? '')} danger={text?.danger ?? false} onConfirm={() => { if (!busy) onConfirm() }} onCancel={onClose} />
}
function LimitForm({ action, busy, onConfirm, onClose }: { action: Action | null; busy: boolean; onConfirm: Send; onClose: () => void }) {
  const row = action?.kind === 'limit-exit' ? action.row : null
  return <PriceDialog open={row !== null} title={`Limit exit for ${row?.trade_id ?? ''}`} context={row ? reference(row) : ''} priceLabel="Sell limit price" initialPrice={row ? String(row.target?.px ?? row.bid) : ''} submitLabel="Place limit exit" busy={busy} onSubmit={(price) => { onConfirm(price) }} onCancel={onClose} />
}
function ModifyForm({ action, busy, onConfirm, onClose }: { action: Action | null; busy: boolean; onConfirm: Send; onClose: () => void }) {
  const open = action?.kind === 'modify' ? action : null
  return <PriceDialog open={open !== null} title={`Change order on ${open?.order.trade_id ?? ''}`} context={open ? orderReference(open.order) : ''} priceLabel="New limit price" initialPrice={String(open?.order.limit_px ?? '')} initialQty={String(open?.order.qty ?? '')} submitLabel="Change order" busy={busy} onSubmit={(price, qty) => { onConfirm(price, qty) }} onCancel={onClose} />
}
/** Whichever dialog the open action needs: a confirmation in words, or a small price form. Nothing is sent until it is confirmed. */
export function ActionDialogs(props: ActionDialogsProps) {
  return (
    <>
      <Words {...props} />
      <LimitForm action={props.action} busy={props.busy} onConfirm={props.onConfirm} onClose={props.onClose} />
      <ModifyForm action={props.action} busy={props.busy} onConfirm={props.onConfirm} onClose={props.onClose} />
    </>
  )
}
