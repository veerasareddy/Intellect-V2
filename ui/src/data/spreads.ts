// The Spreads page: working combo orders, open spreads, history and statistics, pre-flight for one new spread, placing it and
// closing one. A value the engine cannot give is null, shown as "—" and never as zero.
import { z } from 'zod'
import { getJson, postJson, type ApiResult } from './http'
const structure = z.enum(['CREDIT_SPREAD', 'DEBIT_SPREAD', 'IRON_CONDOR', 'STRADDLE', 'STRANGLE'])
const money = z.number()
const currency = z.string().length(3)
const leg = z.object({
  contract_id: z.string(), label: z.string(), short: z.string(), side: z.enum(['BUY', 'SELL']), right: z.enum(['C', 'P']), strike: z.number(), qty: z.number(), fill_px: z.number(), bid: z.number(), ask: z.number(), mid: z.number(),
  pnl: z.number(), cushion_pts: z.number().nullable(), cushion_em: z.number().nullable(),
})
const open = z.object({
  trade_id: z.string(), symbol: z.string(), currency, structure, structure_label: z.string(), bias: z.enum(['BULLISH', 'BEARISH', 'NEUTRAL']), legs: z.array(leg), leg_text: z.string(), qty: z.number(), multiplier: z.number(),
  credit: z.boolean(), entry_net: money, current_net: money, close_natural_net: money, tick: money, target_net: money, stop_net: money, spot: z.number().nullable(), expected_move: z.number().nullable(), breakevens: z.array(z.number()), pnl: money, pct_of_max: z.number().nullable(),
  max_loss: money, max_profit: money.nullable(), width: money, held_s: z.number(), venue: z.string(), origin: z.string(), state: z.string(), state_text: z.string(),
  exits: z.object({ take_profit_pct: z.number(), stop_loss_pct: z.number(), eod: z.string().nullable(), armed: z.boolean() }), wealth_plan: z.string().nullable(), book: z.string(), opened_at: z.string(), working: z.boolean(),
  payoff: z.array(z.object({ price: z.number(), pnl: z.number() })),
})
const working = z.object({
  order_id: z.string(), trade_id: z.string(), symbol: z.string(), structure_label: z.string(), qty: z.number(), side: z.enum(['BUY', 'SELL']), role: z.enum(['ENTRY', 'EXIT']), net: money, market_net: money, natural_net: money, tick: money, width: money,
  credit: z.boolean(), state: z.string(), age_s: z.number(), venue: z.string(), book: z.string(), currency, legs: z.array(leg), leg_text: z.string(),
})
const closedLeg = z.object({ short: z.string(), label: z.string(), side: z.enum(['BUY', 'SELL']), right: z.enum(['C', 'P']), strike: z.number(), qty: z.number(), fill_in: z.number().nullable(), fill_out: z.number().nullable() })
const direction = z.enum(['BULLISH', 'BEARISH', 'NEUTRAL'])
const history = z.object({
  trade_id: z.string(), symbol: z.string(), currency, structure, structure_label: z.string(), qty: z.number(), credit: z.boolean(), direction, width: z.number(), risk: money, legs: z.array(closedLeg), entry_net: money, close_net: money, gross: money, fees: money, net: money,
  return_pct: z.number().nullable(), credit_captured_pct: z.number().nullable(), held_s: z.number(), venue: z.string(), exit_reason: z.string(), closed_at: z.string(), receipt_status: z.string(), wealth_plan: z.string().nullable(), book: z.string(),
})
const stats = z.object({
  by_structure: z.array(z.object({ structure, label: z.string(), trades: z.number(), win_rate: z.number(), avg_credit_kept_pct: z.number().nullable(), breaches: z.number(), net: money })),
  exits: z.array(z.object({ reason: z.string(), count: z.number(), share: z.number(), avg_net: money.nullable() })),
  counted: z.number(), dry_run_left_out: z.number(), provisional_left_out: z.number(),
})
const split = z.object({ trades: z.number(), win_rate: z.number(), net: money })
const account = z.object({
  curve: z.array(z.object({ at: z.string(), total: money })),
  grid: z.object({
    trades: z.number(), net: money, win_rate: z.number().nullable(), profit_factor: z.number().nullable(), expectancy: money.nullable(), avg_win: money.nullable(), avg_loss: money.nullable(),
    best: money.nullable(), worst: money.nullable(), max_drawdown: money, avg_hold_s: z.number().nullable(), streak: z.object({ kind: z.enum(['WIN', 'LOSS']), length: z.number() }).nullable(),
  }),
  by_direction: z.array(split.extend({ direction })), by_width: z.array(split.extend({ width: z.number() })),
})
const streak = z.object({ recent: z.array(z.enum(['WIN', 'LOSS'])), win_rate: z.number().nullable(), current: z.object({ kind: z.enum(['WIN', 'LOSS']), length: z.number() }).nullable() })
const risk = z.object({ max_profit: money.nullable(), nearest_short: z.object({ trade_id: z.string(), label: z.string(), cushion_pts: z.number(), cushion_em: z.number().nullable() }).nullable() })
const setup = z.object({
  structures: z.array(z.object({ key: structure, label: z.string(), enabled: z.boolean() })),
  venues: z.array(z.object({ id: z.string(), label: z.string(), state: z.string(), linked: z.boolean(), combo: z.boolean() })),
  instruments: z.array(z.object({ symbol: z.string(), width_presets: z.array(z.number()), multiplier: z.number(), currency })),
  defaults: z.object({ symbol: z.string(), width: z.number(), delta: z.number(), price_mode: z.enum(['NATURAL', 'MID', 'CUSTOM']), take_profit_pct: z.number(), stop_loss_pct: z.number() }),
  wealth_plans: z.array(z.object({ plan: z.string(), active: z.boolean() })),
  sizing: z.object({ amounts: z.array(z.number()), quantities: z.array(z.number()), default_amount: z.number() }),
})
const spreads = z.object({
  generated_at: z.string(), environment: z.string(), real_money: z.boolean(), dry_run: z.boolean(), kill_switch: z.boolean(),
  kpis: z.object({ currency: currency.nullable(), open: z.number(), unrealized: money, at_risk: money, closed_today: z.number(), closed_today_pnl: money, total_today: money, session_seconds_left: z.number() }),
  working: z.array(working), open: z.array(open), history: z.array(history), stats, account, streak, risk,
  range: z.object({ range: z.enum(['all', 'today', '7d', '30d', 'custom']), from: z.string().nullable(), to: z.string().nullable() }), setup,
})
const check = z.object({ name: z.string(), result: z.enum(['PASS', 'WARN', 'FAIL']), label: z.string(), detail: z.string() })
const previewLeg = z.object({ contract_id: z.string(), label: z.string(), side: z.enum(['BUY', 'SELL']), right: z.enum(['C', 'P']), strike: z.number(), delta: z.number(), bid: z.number(), ask: z.number() })
const resolved = z.object({
  credit: z.boolean(), net: money, natural: money, mid: money, qty: z.number(), width: money, max_loss_unit: money, max_loss: money, max_profit: money.nullable(), breakevens: z.array(z.number()),
  take_profit_net: money, stop_loss_net: money.nullable(), left_over: money.nullable(), capped: z.boolean(), payoff: z.array(z.object({ price: z.number(), pnl: money })),
})
const preflight = z.object({
  token: z.string(), expires_in_ms: z.number(), can_submit: z.boolean(), blocking: z.object({ name: z.string(), label: z.string(), detail: z.string() }).nullable(), checks: z.array(check), tick: z.number(),
  wealth_plan: z.string(), spot: z.number().nullable(), buying_power: money.nullable(), legs: z.array(previewLeg), resolved,
})
const accepted = z.object({ command_id: z.string(), trade_id: z.string().nullable() })
export type Spreads = z.infer<typeof spreads>
export type SpreadStructure = z.infer<typeof structure>
export type OpenSpread = z.infer<typeof open>
export type WorkingSpreadOrder = z.infer<typeof working>
export type SpreadHistoryRow = z.infer<typeof history>
export type SpreadStats = z.infer<typeof stats>
export type SpreadAccount = z.infer<typeof account>
export type SpreadStreak = z.infer<typeof streak>
export type SpreadClosedLeg = z.infer<typeof closedLeg>
export type SpreadSetup = z.infer<typeof setup>
export type SpreadPreflight = z.infer<typeof preflight>
/** What the Quick spread dialog sends, for pre-flight and for placing: the same fields, so a token is bound to what was checked. */
export interface SpreadRequest {
  readonly symbol: string
  readonly venue: string
  readonly structure: SpreadStructure
  readonly right: 'C' | 'P'
  readonly delta: number
  readonly width: number
  readonly price_mode: 'NATURAL' | 'MID' | 'CUSTOM'
  readonly custom_net?: string
  /** AUTO sizes from the wealth plan, AMOUNT from the dollars the owner will risk, MAN is a number of spreads. */
  readonly qty_mode: 'AUTO' | 'AMOUNT' | 'MAN'
  readonly qty: number
  readonly amount: number
  /** How many strikes to move the short strikes away from the money (negative: closer), after the delta has chosen them. */
  readonly shift: number
  readonly wealth_plan: string
}
const exitsPreview = z.object({
  take_profit_net: money, stop_loss_net: money, take_profit_pnl: money, stop_loss_pnl: money,
  problems: z.array(z.object({ field: z.string(), code: z.string(), message: z.string() })), warnings: z.array(z.object({ field: z.string(), code: z.string(), message: z.string() })),
})
export type ExitsPreview = z.infer<typeof exitsPreview>
type Accepted = z.infer<typeof accepted>
/** Any command's result: used by callers that only care whether it was accepted and, if not, why. */
export type ApiResultLike = ApiResult<unknown>
/** The page, with its closed spreads and account figures for the days asked for: `all`, `today`, `7d`, `30d`, or `custom` with `from` and `to` as YYYY-MM-DD. */
export interface SpreadRange { readonly range: 'all' | 'today' | '7d' | '30d' | 'custom'; readonly from?: string; readonly to?: string }
export const fetchSpreads = (r: SpreadRange = { range: 'all' }) => getJson(`/api/spreads?range=${r.range}${r.from ? `&from=${encodeURIComponent(r.from)}` : ''}${r.to ? `&to=${encodeURIComponent(r.to)}` : ''}`, spreads)
export const preflightSpread = (request: SpreadRequest): Promise<ApiResult<SpreadPreflight>> => postJson('/api/spreads/preflight', request, preflight)
export const placeSpread = (request: SpreadRequest, token: string): Promise<ApiResult<Accepted>> => postJson('/api/spreads', { ...request, preflight_token: token }, accepted)
/** Closes the whole spread: at the current net, or at the net price given, which keeps working until the market reaches it. */
export const closeSpread = (tradeId: string, limit?: string): Promise<ApiResult<Accepted>> => postJson(`/api/spreads/${encodeURIComponent(tradeId)}/close`, limit === undefined ? {} : { limit }, accepted)
export const changeOrderPrice = (orderId: string, net: string): Promise<ApiResult<Accepted>> => postJson(`/api/spreads/orders/${encodeURIComponent(orderId)}/modify`, { net }, accepted)
export const cancelSpreadOrder = (orderId: string): Promise<ApiResult<Accepted>> => postJson(`/api/spreads/orders/${encodeURIComponent(orderId)}/cancel`, {}, accepted)
export const previewExits = (tradeId: string, takeProfitPct: number, stopLossPct: number): Promise<ApiResult<ExitsPreview>> =>
  postJson(`/api/spreads/${encodeURIComponent(tradeId)}/exits/preview`, { take_profit_pct: takeProfitPct, stop_loss_pct: stopLossPct }, exitsPreview)
export const setExits = (tradeId: string, takeProfitPct: number, stopLossPct: number): Promise<ApiResult<Accepted>> =>
  postJson(`/api/spreads/${encodeURIComponent(tradeId)}/exits`, { take_profit_pct: takeProfitPct, stop_loss_pct: stopLossPct }, accepted)
