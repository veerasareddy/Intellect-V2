// The Positions page: single-leg positions with their working orders nested, and the commands the owner
// can give them (19-api: /v1/positions, /v1/orders). A value the engine does not know is null and shows as
// a dash, never as zero. Every command answers "accepted" or a refusal with its reason code.
import { z } from 'zod'
import { deleteJson, getJson, patchJson, postJson, putJson, type ApiResult } from './http'
const policy = z.enum(['SYSTEM_MANAGED', 'USER_MANAGED', 'PROTECTION_ONLY', 'UNRESOLVED'])
const order = z.object({
  order_id: z.string(),
  /** The canonical contract and its instrument, so a screen can match an order to a chain row without reading the label. */
  contract_id: z.string(),
  symbol: z.string(),
  trade_id: z.string(),
  contract: z.string(),
  currency: z.string().length(3),
  role: z.enum(['ENTRY', 'PROTECT', 'EXIT', 'LEG']),
  side: z.enum(['BUY', 'SELL']),
  type: z.enum(['LMT', 'MKT']),
  qty: z.number(),
  filled_qty: z.number(),
  limit_px: z.number().nullable(),
  avg_px: z.number().nullable(),
  entry_px: z.number().nullable(),
  bid: z.number().nullable(),
  ask: z.number().nullable(),
  state: z.string(),
  reason: z.string().nullable(),
  created_at: z.string(),
  target_pct: z.number().nullable(),
  route: z.object({ venue: z.string(), account: z.string(), environment: z.string() }),
  has_position: z.boolean(),
})
const position = z.object({
  /** The broker position; several trades can hold it at once. */
  exposure_key: z.string(),
  /** One trade's share of it (05 §1): what every position command is addressed to, so a command can never act on another trade. */
  allocation_id: z.string(),
  contract_id: z.string(),
  symbol: z.string(),
  trade_id: z.string(),
  contract: z.string(),
  currency: z.string().length(3),
  side: z.literal('LONG'),
  qty: z.number(),
  multiplier: z.number(),
  avg_cost: z.number(),
  bid: z.number(),
  ask: z.number(),
  pnl: z.number(),
  pnl_pct: z.number(),
  pnl_basis: z.literal('bid'),
  cost: z.number(),
  value: z.number(),
  policy,
  origin: z.string(),
  strategy: z.string(),
  book: z.string(),
  opened_at: z.string(),
  quote_age_ms: z.number(),
  reconciling: z.boolean(),
  entry_working: z.boolean(),
  route: z.object({ venue: z.string(), account: z.string(), environment: z.string() }),
  protection: z.object({ state: z.string(), required: z.number(), working: z.number(), target_px: z.number().nullable() }),
  shield: z.object({
    name: z.string(), state: z.string(), next_rule: z.string(), eta_s: z.number().nullable(), profit_locked: z.boolean(), hard_stop_px: z.number(), ladder_rung: z.string().nullable(),
  }).nullable(),
  target: z.object({ px: z.number(), to_go: z.number(), if_fills: z.number(), progress_pct: z.number() }).nullable(),
})
const positions = z.object({
  generated_at: z.string(),
  system: z.object({ environment: z.string(), dry_run: z.boolean(), kill_switch: z.boolean(), broker_connected: z.boolean() }),
  summary: z.object({
    net_pnl: z.number(), positions: z.number(), working_orders: z.number(), if_targets_fill: z.number(), deployed: z.number(), value_now: z.number(), max_risk: z.number(),
    reward_to_risk: z.number().nullable(), covered: z.number(), contracts: z.number(), avg_hold_s: z.number().nullable(), seconds_to_close: z.number(), market_open: z.boolean(),
  }),
  positions: z.array(position),
  orders: z.array(order),
  pulse: z.object({
    fills: z.number(), events: z.number(),
    recent_fills: z.array(z.object({ ts: z.string(), side: z.enum(['BOT', 'SLD']), qty: z.number(), contract: z.string(), price: z.number(), currency: z.string().length(3).nullable() })),
  }),
})
const accepted = z.object({ command_id: z.string(), applied_limit: z.number().optional() })
export type Positions = z.infer<typeof positions>
export type PositionRow = Positions['positions'][number]
export type WorkingOrder = Positions['orders'][number]
export type ManagementPolicy = z.infer<typeof policy>
export const fetchPositions = () => getJson('/api/positions', positions)
const orderPath = (id: string): string => `/api/orders/${encodeURIComponent(id)}`
const positionPath = (key: string, action: string): string => `/api/positions/${encodeURIComponent(key)}/${action}`
export type Accepted = z.infer<typeof accepted>
export const modifyOrder = (id: string, change: { limit?: number; qty?: number }): Promise<ApiResult<Accepted>> => patchJson(orderPath(id), change, accepted)
export const cancelOrder = (id: string): Promise<ApiResult<Accepted>> => deleteJson(orderPath(id), accepted)
export const cancelAllOrders = (): Promise<ApiResult<Accepted>> => postJson('/api/orders/cancel-all', {}, accepted)
export const limitExit = (allocationId: string, limit: number): Promise<ApiResult<Accepted>> => postJson(positionPath(allocationId, 'limit-exit'), { limit }, accepted)
/** Sells with a limit that earns `pct` percent over what the position cost. The engine works the price out and puts it on the tick grid. */
export const limitExitAbove = (allocationId: string, pct: number): Promise<ApiResult<Accepted>> => postJson(positionPath(allocationId, 'limit-exit'), { target_pct: pct }, accepted)
export const marketExit = (allocationId: string): Promise<ApiResult<Accepted>> => postJson(positionPath(allocationId, 'flatten'), {}, accepted)
export const flattenAll = (): Promise<ApiResult<Accepted>> => postJson('/api/positions/flatten-all', {}, accepted)
export const setPolicy = (allocationId: string, to: ManagementPolicy): Promise<ApiResult<Accepted>> => putJson(positionPath(allocationId, 'policy'), { policy: to }, accepted)
