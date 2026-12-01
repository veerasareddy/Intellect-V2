import type { ApiResult } from '@/data/http'
import { cancelAllOrders, cancelOrder, flattenAll, limitExit, marketExit, modifyOrder, setPolicy, type Accepted, type ManagementPolicy, type PositionRow, type WorkingOrder } from '@/data/positions'
/** Everything the owner can ask for that needs a dialog first. */
export type Action =
  | { readonly kind: 'market-exit'; readonly row: PositionRow }
  | { readonly kind: 'limit-exit'; readonly row: PositionRow }
  | { readonly kind: 'modify'; readonly order: WorkingOrder }
  | { readonly kind: 'cancel'; readonly order: WorkingOrder }
  | { readonly kind: 'policy'; readonly row: PositionRow; readonly to: ManagementPolicy }
  | { readonly kind: 'flatten-all' }
  | { readonly kind: 'cancel-all' }
export interface Banner { readonly kind: 'ok' | 'error'; readonly text: string }
type Run = () => Promise<ApiResult<Accepted>>
interface Plan { readonly label: string; readonly run: Run }
/** What running a confirmed action does, and how it is named in the confirmation of what happened. */
export function planOf(action: Action, price?: number, qty?: number): Plan {
  switch (action.kind) {
    case 'market-exit': return { label: `Market exit for ${action.row.trade_id}`, run: () => marketExit(action.row.allocation_id) }
    case 'limit-exit': return { label: `Limit exit for ${action.row.trade_id}`, run: () => limitExit(action.row.allocation_id, price ?? 0) }
    case 'modify': return { label: `Change of order on ${action.order.trade_id}`, run: () => modifyOrder(action.order.order_id, { ...(price === undefined ? {} : { limit: price }), ...(qty === undefined ? {} : { qty }) }) }
    case 'cancel': return { label: `Cancel of order on ${action.order.trade_id}`, run: () => cancelOrder(action.order.order_id) }
    case 'policy': return { label: `Management of ${action.row.trade_id} set to ${action.to}`, run: () => setPolicy(action.row.allocation_id, action.to) }
    case 'flatten-all': return { label: 'Close all positions', run: flattenAll }
    case 'cancel-all': return { label: 'Cancel all orders', run: cancelAllOrders }
  }
}
