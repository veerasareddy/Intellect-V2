// The Manual page: the instruments and the option chain of the selected one, bars for the chart, pre-flight for one BUY, placing
// it, and switching the instrument. A value the engine cannot give is null, shown as "—" and never as zero.
import { z } from 'zod'
import { getJson, postJson, putJson, type ApiResult } from './http'
const entryPrice = z.object({ key: z.enum(['ASK', 'MID', 'BID', 'D5', 'D10', 'D15']), label: z.string(), price: z.number() })
const option = z.object({
  contract_id: z.string(), label: z.string(), itm: z.boolean(), bid: z.number(), ask: z.number(), mid: z.number(), delta: z.number(), iv: z.number(), age_ms: z.number(), moxy: z.enum(['bull', 'bear', 'warming']),
  tick: z.number(), entry_prices: z.array(entryPrice),
})
const chain = z.object({
  expiry: z.string(), health: z.enum(['LIVE', 'DELAYED', 'STALE', 'FROZEN']), spot: z.number(), atm_strike: z.number(), atm_iv: z.object({ call: z.number(), put: z.number() }), max_greeks_age_ms: z.number(),
  rows: z.array(z.object({ strike: z.number(), atm: z.boolean(), call: option, put: option })),
})
const manual = z.object({
  generated_at: z.string(), environment: z.string(), kill_switch: z.boolean(), dry_run: z.boolean(),
  route: z.object({ manual_route: z.string(), venue_id: z.string(), venue: z.string(), venue_state: z.string(), account: z.string().nullable(), environment: z.string(), real_money: z.boolean(), destination: z.string(), broker_connected: z.boolean(), choices: z.array(z.object({ id: z.string(), label: z.string(), account: z.string().nullable(), environment: z.string(), state: z.string(), is_default: z.boolean() })) }),
  defaults: z.object({ delta: z.number(), capital: z.number(), target_pct: z.number(), quick_mode: z.boolean(), arm_window_s: z.number() }),
  instruments: z.array(z.object({ symbol: z.string(), name: z.string(), currency: z.string().length(3), last: z.number().nullable(), change: z.number().nullable(), change_pct: z.number().nullable(), quality: z.string(), age_ms: z.number().nullable(), selected: z.boolean(), orders_allowed: z.boolean() })),
  symbol: z.string(), currency: z.string().length(3), zone: z.string(), multiplier: z.number(), chain: chain.nullable(),
  readiness: z.object({ state: z.enum(['READY', 'FILLING']), ready: z.number(), total: z.number(), min_bars: z.number(), blocking_reason: z.string().nullable() }),
  spreads_open: z.number(),
  rules: z.object({
    vix: z.object({ value: z.number(), change: z.number(), tier: z.string(), label: z.string(), scale_max: z.number() }).nullable(),
    trend: z.object({
      direction: z.enum(['STRONG_UP', 'LEAN_UP', 'CHOP', 'LEAN_DOWN', 'STRONG_DOWN']), bull_score: z.number(), bear_score: z.number(), confidence: z.number(), reason: z.string(), timeframe: z.string(), basis: z.string(),
      conditions: z.array(z.object({ name: z.string(), lean: z.enum(['bull', 'bear', 'flat']), detail: z.string() })),
    }),
  }),
  venues: z.array(z.object({ id: z.string(), label: z.string(), state: z.string(), linked: z.boolean(), net_liq: z.number().nullable(), data: z.boolean(), exec: z.boolean() })),
})
const candle = z.object({ t: z.string(), o: z.number(), h: z.number(), l: z.number(), c: z.number() })
const line = z.array(z.number().nullable())
/** The bars of one chart with every line drawn on it. Shared with the trade study. */
export const bars = z.object({
  symbol: z.string(), contract_id: z.string().nullable(), timeframe: z.string(), frames: z.array(z.string()), known: z.boolean(), bars: z.array(candle), origins: z.array(z.enum(['live', 'vendor_hist', 'snapshot'])), ha: z.array(candle),
  ema: z.record(z.string(), line), sma18: line, vwap: line, hma: z.record(z.string(), line), volume_available: z.boolean(), volume_note: z.string(),
  moxy: z.object({
    points: z.array(z.object({ mom: z.number(), signal: z.number(), hist: z.number() }).nullable()),
    state: z.object({ mom: z.enum(['BULL', 'BEAR']), accel: z.enum(['UP', 'DOWN']), zero: z.enum(['ABOVE', 'BELOW']), mom_value: z.number(), hist_value: z.number() }).nullable(),
  }),
})
const check = z.object({ name: z.string(), result: z.enum(['PASS', 'WARN', 'FAIL']), label: z.string(), detail: z.string() })
const resolved = z.object({
  qty: z.number(), price: z.string(), cost: z.string(), one_contract: z.string(), left_over: z.string().nullable(), capped: z.boolean(), target_px: z.string().nullable(), target_gain: z.string().nullable(), max_loss: z.string(),
})
const preflight = z.object({
  token: z.string(), expires_in_ms: z.number(), can_submit: z.boolean(), blocking: z.object({ name: z.string(), label: z.string(), detail: z.string() }).nullable(), checks: z.array(check), warnings: z.array(z.string()),
  quote: z.object({ bid: z.number(), ask: z.number(), mid: z.number(), tick: z.number() }), resolved,
})
const placed = z.object({ command_id: z.string(), trade_id: z.string().nullable(), order_id: z.string().nullable() })
const switched = z.object({ symbol: z.string() })
export type Manual = z.infer<typeof manual>
export type ChainRowView = NonNullable<Manual['chain']>['rows'][number]
export type OptionView = z.infer<typeof option>
export type InstrumentTab = Manual['instruments'][number]
export type Bars = z.infer<typeof bars>
export type Preflight = z.infer<typeof preflight>
export type PreflightCheck = z.infer<typeof check>
type Placed = z.infer<typeof placed>
/** Everything the order ticket sends, for pre-flight and for placing: the same fields, so a token is bound to exactly what was checked. */
export interface TicketRequest {
  /** The broker the owner picked for this order. Left out, the engine uses the order broker set in Config. */
  readonly broker?: string
  readonly contract_id: string
  readonly order_type: 'LMT' | 'MKT'
  readonly limit_px?: string
  readonly qty_mode: 'AUTO' | 'MAN'
  readonly qty: number
  readonly capital: number
  /** Either a percent above the entry, or the dollars the owner wants to make (`gain`): the engine works out the price for either. */
  readonly target: { readonly enabled: boolean; readonly pct: number; readonly gain?: number }
}
export const fetchManual = (symbol: string | null, broker: string | null) => {
  const query = [symbol === null ? '' : `symbol=${encodeURIComponent(symbol)}`, broker === null ? '' : `broker=${encodeURIComponent(broker)}`].filter((q) => q !== '').join('&')
  return getJson(query === '' ? '/api/manual' : `/api/manual?${query}`, manual)
}
export const fetchBars = (symbol: string, timeframe: string, contractId: string | null) =>
  getJson(`/api/manual/bars?symbol=${encodeURIComponent(symbol)}&timeframe=${timeframe}${contractId === null ? '' : `&contract_id=${encodeURIComponent(contractId)}`}`, bars)
export const runPreflight = (ticket: TicketRequest): Promise<ApiResult<Preflight>> => postJson('/api/orders/preflight', { ...ticket, side: 'BUY' }, preflight)
/** Places the order the owner confirmed: the ticket as it was checked, the quantity the engine worked out for it, and the token it gave (or quick mode). */
export const placeOrder = (ticket: TicketRequest, qty: number, how: { readonly token: string } | { readonly quick: true }): Promise<ApiResult<Placed>> =>
  postJson('/api/orders', { ...ticket, qty, side: 'BUY', ...('token' in how ? { preflight_token: how.token } : { quick: true }) }, placed)
export const switchInstrument = (symbol: string, confirm: boolean): Promise<ApiResult<{ symbol: string }>> => putJson('/api/market/focus', { symbol, confirm }, switched)
const conflict = z.object({ previous: z.string(), positions: z.array(z.string()), working_orders: z.number() })
export type SwitchConflict = z.infer<typeof conflict>
/** The open exposure that stands in the way of an instrument switch, read from a refusal's evidence. Null when it is not that. */
export function switchConflict(evidence: Readonly<Record<string, unknown>> | undefined): SwitchConflict | null {
  const parsed = conflict.safeParse(evidence)
  return parsed.success ? parsed.data : null
}
