import type { PositionRow, WorkingOrder } from '@/data/positions'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { formatMoney } from '@/shared/money'
import { PriceDialog } from '@/shared/PriceDialog'
import { wordsFor, type StripAction } from '../logic/stripText'
interface DialogsProps { readonly action: StripAction | null; readonly busy: boolean; readonly real: boolean; readonly positions: number; readonly orders: number; readonly onConfirm: (price?: number, qty?: number) => void; readonly onClose: () => void }
type Send = (price?: number, qty?: number) => void
const quote = (bid: number | null, ask: number | null, currency: string): string => `bid ${bid === null ? '—' : formatMoney(bid, currency)} / ask ${ask === null ? '—' : formatMoney(ask, currency)}`
const rowContext = (r: PositionRow): string => `${r.contract} · ${quote(r.bid, r.ask, r.currency)} · entry ${formatMoney(r.avg_cost, r.currency, { decimals: 4 })}`
function Words({ action, busy, real, positions, orders, onConfirm, onClose }: DialogsProps) {
  const words = action ? wordsFor(action, { positions, orders, real }) : null
  return <ConfirmDialog open={words !== null} title={words?.title ?? ''} message={words?.message ?? ''} confirmLabel={busy ? 'Sending…' : (words?.confirmLabel ?? '')} danger={words?.danger ?? false} onConfirm={() => { onConfirm() }} onCancel={onClose} />
}
function LimitForm({ row, busy, onConfirm, onClose }: { row: PositionRow | null; busy: boolean; onConfirm: Send; onClose: () => void }) {
  return <PriceDialog open={row !== null} title={`Limit exit for ${row?.trade_id ?? ''}`} context={row ? rowContext(row) : ''} priceLabel="Sell limit price" initialPrice={row ? String(row.target?.px ?? row.bid) : ''} submitLabel="Place limit exit" busy={busy} onSubmit={(price) => { onConfirm(price) }} onCancel={onClose} />
}
function ModifyForm({ order, busy, onConfirm, onClose }: { order: WorkingOrder | null; busy: boolean; onConfirm: Send; onClose: () => void }) {
  return <PriceDialog open={order !== null} title={`Change order on ${order?.trade_id ?? ''}`} context={order ? `${order.contract} · ${quote(order.bid, order.ask, order.currency)}` : ''} priceLabel="New limit price" initialPrice={String(order?.limit_px ?? '')} initialQty={String(order?.qty ?? '')} submitLabel="Change order" busy={busy} onSubmit={(price, qty) => { onConfirm(price, qty) }} onCancel={onClose} />
}
/** Whichever dialog the open command needs: a confirmation in words, or a small price form. Nothing is sent until it is confirmed. */
export function StripDialogs(props: DialogsProps) {
  const { action, busy, onConfirm, onClose } = props
  return (
    <>
      <Words {...props} />
      <LimitForm row={action?.kind === 'limit' ? action.row : null} busy={busy} onConfirm={onConfirm} onClose={onClose} />
      <ModifyForm order={action?.kind === 'modify' ? action.order : null} busy={busy} onConfirm={onConfirm} onClose={onClose} />
    </>
  )
}
