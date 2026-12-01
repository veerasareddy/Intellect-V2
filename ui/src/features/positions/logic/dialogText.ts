// The words of every confirmation. Each says what will happen, what it stops, and, for a live account, that it is
// real money. Written as functions of the action so the screen never invents a sentence of its own.
import { POLICIES } from './policy'
import { confirmText } from './outcome'
import type { Action } from '../actions'
interface DialogText { readonly title: string; readonly message: string; readonly confirmLabel: string; readonly danger: boolean }
const orderWord = (role: string): string => (role === 'PROTECT' ? 'protective target' : role === 'EXIT' ? 'exit' : 'entry')
export function dialogText(action: Action, real: boolean, positions: number, orders: number): DialogText {
  switch (action.kind) {
    case 'market-exit': return { title: 'Sell at market?', confirmLabel: 'Sell at market', danger: true, message: confirmText(real, `Sell all ${String(action.row.qty)} contracts of ${action.row.contract} (${action.row.trade_id}) at market. The engine works the exit down a ladder until it fills, and the protective order is replaced by it.`) }
    case 'flatten-all': return { title: 'Close every position?', confirmLabel: 'Close all positions', danger: true, message: confirmText(real, `Sell all ${String(positions)} open ${positions === 1 ? 'position' : 'positions'} at market and cancel their working orders.`) }
    case 'cancel-all': return { title: 'Cancel every working order?', confirmLabel: 'Cancel all orders', danger: true, message: `Cancel all ${String(orders)} working ${orders === 1 ? 'order' : 'orders'}. This includes protective targets: a position whose protection is cancelled moves to "You manage", and the engine will not place it again.` }
    case 'cancel': return action.order.role === 'PROTECT'
      ? { title: 'Cancel the protective target?', confirmLabel: 'Cancel the target', danger: true, message: `${action.order.trade_id} will have no protective order, and it moves to "You manage": the shield stops and the engine will not place a new target. You will have to exit it yourself.` }
      : { title: `Cancel this ${orderWord(action.order.role)} order?`, confirmLabel: 'Cancel order', danger: false, message: `Cancel the ${action.order.side} ${String(action.order.qty)} order on ${action.order.trade_id}.` }
    case 'policy': return { title: `Manage ${action.row.trade_id} yourself?`, confirmLabel: 'You manage it', danger: true, message: `${POLICIES[action.to].detail} Its working protective order stays until you change or cancel it.` }
    case 'limit-exit': case 'modify': return { title: '', confirmLabel: '', danger: false, message: '' }
  }
}
/** The confirmation for an action, or null when the action uses a price form instead (limit exit, modify) or there is none open. */
export function confirmationFor(action: Action | null, real: boolean, positions: number, orders: number): DialogText | null {
  if (action === null || action.kind === 'limit-exit' || action.kind === 'modify') return null
  return dialogText(action, real, positions, orders)
}
