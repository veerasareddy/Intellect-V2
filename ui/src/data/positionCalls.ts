// The operations of 19 §4 that the Positions page asks and commands, as the bridge carries them.
import type {
  Accepted, AllCancelled, AllFlattened, AssignExecution, Flatten, FlattenAll, LimitExit, ModifyOrder, NoFields, Order,
  OrderRequest, Orders, OrderTrace, Positions, PositionsChanged, SetPolicy, Venues,
  OrderPlaced, OrderTicket, PlaceOrder, Preflight,
} from '@/contract/types'

export const POSITION_CALLS = {
  'orders.trace': 'orders_trace',
  'venues.list': 'venues_list',
  'orders.modify': 'orders_modify',
  'orders.cancel': 'orders_cancel',
  'orders.cancel_all': 'orders_cancel_all',
  'positions.limit_exit': 'positions_limit_exit',
  'positions.flatten': 'positions_flatten',
  'positions.flatten_all': 'positions_flatten_all',
  'positions.set_policy': 'positions_set_policy',
  'positions.assign_execution': 'positions_assign_execution',
  'orders.preflight': 'orders_preflight',
  'orders.place': 'orders_place',
} as const

export interface PositionQueries {
  'orders.trace': { request: OrderRequest; answer: OrderTrace }
  'venues.list': { request: NoFields; answer: Venues }
}

export interface PositionCommands {
  'orders.modify': { body: ModifyOrder; answer: Accepted }
  'orders.cancel': { body: OrderRequest; answer: Accepted }
  'orders.cancel_all': { body: NoFields; answer: AllCancelled }
  'positions.limit_exit': { body: LimitExit; answer: Accepted }
  'positions.flatten': { body: Flatten; answer: Accepted }
  'positions.flatten_all': { body: FlattenAll; answer: AllFlattened }
  'positions.set_policy': { body: SetPolicy; answer: Accepted }
  'positions.assign_execution': { body: AssignExecution; answer: Accepted }
  'orders.preflight': { body: OrderTicket; answer: Preflight }
  'orders.place': { body: PlaceOrder; answer: OrderPlaced }
}

export interface PositionTopics {
  positions: { snapshot: Positions; delta: PositionsChanged }
  orders: { snapshot: Orders; delta: Order }
}
