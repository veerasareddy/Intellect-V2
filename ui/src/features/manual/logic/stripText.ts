// The words around each command on the strip: what the owner is asked to confirm, and what is said afterwards. A live account
// reads as real money (REQ-UI-050): the confirmation begins REAL ORDER.
import type { PositionRow, WorkingOrder } from '@/data/positions'
export type StripAction =
  | { readonly kind: 'exit'; readonly row: PositionRow }
  | { readonly kind: 'limit'; readonly row: PositionRow }
  | { readonly kind: 'sell-above'; readonly row: PositionRow; readonly pct: number }
  | { readonly kind: 'modify'; readonly order: WorkingOrder }
  | { readonly kind: 'cancel'; readonly order: WorkingOrder }
  | { readonly kind: 'cancel-all' }
  | { readonly kind: 'flatten-all' }
interface Words { readonly title: string; readonly message: string; readonly confirmLabel: string; readonly danger: boolean }
interface Counts { readonly positions: number; readonly orders: number; readonly real: boolean }
const plural = (n: number, one: string, many: string): string => `${String(n)} ${n === 1 ? one : many}`
const real = (on: boolean, text: string): string => (on ? `REAL ORDER. ${text}` : text)
/** What a command that needs a confirmation says, or null for a command that has a form instead (limit exit, modify). */
export function wordsFor(action: StripAction, c: Counts): Words | null {
  switch (action.kind) {
    case 'exit': return { title: `Exit ${action.row.contract}?`, message: real(c.real, `Sell ${plural(action.row.qty, 'contract', 'contracts')} of ${action.row.contract} (${action.row.trade_id}) at market, now. The fill price can differ from the bid you see.`), confirmLabel: 'Exit at market', danger: true }
    case 'sell-above': return { title: `Sell ${action.row.contract} at +${String(action.pct)}%?`, message: real(c.real, `Place a limit order to sell ${plural(action.row.qty, 'contract', 'contracts')} of ${action.row.contract} (${action.row.trade_id}) ${String(action.pct)}% above what it cost. The engine works the price out and puts it on the tick grid. It rests until it fills or you cancel it.`), confirmLabel: `Sell at +${String(action.pct)}%`, danger: false }
    case 'cancel': return { title: `Cancel this order?`, message: `Cancel the ${action.order.side} order on ${action.order.contract} (${action.order.trade_id}). ${action.order.role === 'PROTECT' ? 'This is a protective target: cancelling it hands the position to you to manage.' : 'Nothing has been bought by the part that has not filled.'}`, confirmLabel: 'Cancel order', danger: false }
    case 'cancel-all': return { title: 'Cancel every working order?', message: `This cancels ${plural(c.orders, 'working order', 'working orders')} on every instrument, not only the one on screen. Protective targets are included: their positions become yours to manage.`, confirmLabel: 'Cancel all orders', danger: true }
    case 'flatten-all': return { title: 'Close every position?', message: real(c.real, `This sells ${plural(c.positions, 'position', 'positions')} at market on every instrument, not only the one on screen.`), confirmLabel: 'Close all positions', danger: true }
    default: return null
  }
}
/** What was done, once the engine has accepted it. A refusal is worded by the caller from the engine's reason. */
export function doneText(action: StripAction): string {
  switch (action.kind) {
    case 'exit': return `Market exit for ${action.row.trade_id}`
    case 'limit': return `Limit exit for ${action.row.trade_id}`
    case 'sell-above': return `Limit sell at +${String(action.pct)}% for ${action.row.trade_id}`
    case 'modify': return `Change of order on ${action.order.trade_id}`
    case 'cancel': return `Cancel of order on ${action.order.trade_id}`
    case 'cancel-all': return 'Cancel all orders'
    case 'flatten-all': return 'Close all positions'
  }
}
