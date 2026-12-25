// The Spreads page's endpoints (19-api.md): the page view, pre-flight, placing one combo order and closing a spread. A command is
// accepted with 202, or refused with 4xx { reason_code, message, evidence } (REQ-API-001). The legs are built here from the live
// chain; the engine works out the prices, the risk and the quantity and checks them.
import { contractShort } from '@engine/contract/contractId'
import type { CommandResult } from '@engine/contract/live'
import { TRADEABLE } from '@engine/fixtures/instruments'
import type { Check } from '@engine/preflight'
import { structureOf } from '@engine/spreadOrders'
import type { PriceMode, SpreadStructure } from '@engine/spreadPreflight'
import { engine, ref } from './adapter'
import { buildLegs, type BuiltLeg } from './spreadBuilder'
import { spreadCheckWire } from './spreadChecks'
import { spreadsWire } from './spreads'
interface Reply { status?: number; body: unknown }
type Body = Record<string, unknown> | undefined
let commandCount = 0
const refused = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Reply => ({ status, body: { reason_code, message, evidence } })
const fail = (r: Extract<CommandResult, { ok: false }>): Reply => refused(r.status, r.reason_code, r.message, r.evidence)
const text = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' ? String(v) : '')
const DECIMAL = /^\d+(\.\d{1,6})?$/
interface Ticket {
  readonly venue: string; readonly symbol: string; readonly structure: SpreadStructure; readonly right: 'C' | 'P'; readonly delta: number; readonly width: number
  readonly priceMode: PriceMode; readonly customNet: string; readonly qtyMode: 'AUTO' | 'AMOUNT' | 'MAN'; readonly qty: number; readonly amount: number; readonly shift: number; readonly plan: string
}
type Read = { ok: true; ticket: Ticket } | { ok: false; reply: Reply }
const qtyModeOf = (v: unknown): 'AUTO' | 'AMOUNT' | 'MAN' => (v === 'MAN' || v === 'AMOUNT' ? v : 'AUTO')
const priceModeOf = (v: unknown): PriceMode => (v === 'NATURAL' || v === 'CUSTOM' ? v : 'MID')
const isVertical = (s: SpreadStructure): boolean => s === 'CREDIT_SPREAD' || s === 'DEBIT_SPREAD' || s === 'IRON_CONDOR'
type Fields = Record<string, unknown>
type Rule = (f: Fields) => Reply | null
const RULES: readonly Rule[] = [
  (f) => (TRADEABLE.some((i) => i.symbol === text(f.symbol)) ? null : refused(400, 'UNKNOWN_INSTRUMENT', `${text(f.symbol) || 'That'} is not a tradeable instrument`, { symbol: f.symbol })),
  (f) => (structureOf(f.structure) ? null : refused(400, 'UNKNOWN_STRUCTURE', 'Choose one of the five structures', { structure: f.structure })),
  (f) => (engine.venuesView().some((v) => v.venue === text(f.venue)) ? null : refused(400, 'UNKNOWN_VENUE', 'Choose a broker', { venue: f.venue })),
  (f) => { const d = Number(f.delta ?? 0.3); return d >= 0.05 && d <= 0.5 ? null : refused(400, 'INVALID_DELTA', 'The short-strike delta must be between 0.05 and 0.50', { delta: f.delta }) },
  (f) => { const s = structureOf(f.structure); return s && isVertical(s) && !(Number(f.width ?? 0) > 0) ? refused(400, 'INVALID_WIDTH', 'The width must be above zero', { width: f.width }) : null },
  (f) => { const n = Number(f.shift ?? 0); return Number.isInteger(n) && Math.abs(n) <= 5 ? null : refused(400, 'INVALID_SHIFT', 'Move the strikes by a whole number of rows, up to 5 either way', { shift: f.shift }) },
  (f) => { const a = Number(f.amount ?? 0); return Number.isFinite(a) && a >= 0 && a <= 1e9 ? null : refused(400, 'INVALID_AMOUNT', 'The amount must be a positive number of dollars', { amount: f.amount }) },
  (f) => (priceModeOf(f.price_mode) === 'CUSTOM' && !DECIMAL.test(text(f.custom_net)) ? refused(400, 'INVALID_PRICE', 'The net price must be a positive number', { custom_net: f.custom_net }) : null),
]
/** The fields pre-flight and placing both read, checked before the engine sees them. */
function readTicket(b: Body): Read {
  const f: Fields = b ?? {}
  for (const rule of RULES) { const problem = rule(f); if (problem) return { ok: false, reply: problem } }
  const structure = structureOf(f.structure)
  if (!structure) return { ok: false, reply: refused(400, 'UNKNOWN_STRUCTURE', 'Choose one of the five structures', {}) }
  return {
    ok: true,
    ticket: {
      venue: text(f.venue), symbol: text(f.symbol), structure, right: f.right === 'C' ? 'C' : 'P', delta: Number(f.delta ?? 0.3), width: Number(f.width ?? 0), priceMode: priceModeOf(f.price_mode), customNet: text(f.custom_net),
      qtyMode: qtyModeOf(f.qty_mode), qty: Number(f.qty ?? 0), amount: Number(f.amount ?? 0), shift: Number(f.shift ?? 0), plan: text(f.wealth_plan) || text(engine.config.get('wealth.active_plan')),
    },
  }
}
interface Prepared { readonly legs: BuiltLeg[]; readonly width: number; readonly checked: Extract<CommandResult, { ok: true }> }
/** The legs from the live chain, then the engine's pre-flight on them. */
function prepare(t: Ticket): { ok: true; value: Prepared } | { ok: false; reply: Reply } {
  const chain = engine.chainView(t.symbol)
  if (!chain) return { ok: false, reply: refused(404, 'UNKNOWN_INSTRUMENT', `${t.symbol} has no option chain`, { symbol: t.symbol }) }
  const built = buildLegs(chain, { structure: t.structure, right: t.right, delta: t.delta, width: t.width, shift: t.shift })
  if (!built.ok) return { ok: false, reply: refused(422, built.code, built.message, { symbol: t.symbol, structure: t.structure }) }
  const checked = engine.command('preflight_spread', {
    venue: t.venue, structure: t.structure, legs: built.legs.map((l) => ({ contract: l.contract, side: l.side, ratio: l.ratio })), width: String(built.width),
    price_mode: t.priceMode, ...(t.priceMode === 'CUSTOM' ? { custom_net: t.customNet } : {}), qty_mode: t.qtyMode, qty: t.qty, amount: t.amount, wealth_plan: t.plan,
  })
  return checked.ok ? { ok: true, value: { legs: built.legs, width: built.width, checked } } : { ok: false, reply: fail(checked) }
}
const num = (v: unknown): number | null => (v === null || v === undefined ? null : Number(v))
const legWire = (l: BuiltLeg) => ({ contract_id: l.contract, label: contractShort(l.contract), side: l.side, right: l.right, strike: l.strike, delta: l.delta, bid: Number(l.bid), ask: Number(l.ask) })
function resolvedWire(d: Record<string, unknown>) {
  const r = d.resolved as Record<string, unknown>
  return {
    credit: r.credit === true, net: Number(r.net), natural: Number(r.natural), mid: Number(r.mid), qty: Number(r.qty), width: Number(r.width), max_loss_unit: Number(r.max_loss_unit), max_loss: Number(r.max_loss),
    max_profit: num(r.max_profit), breakevens: (r.breakevens as string[]).map(Number), take_profit_net: Number(r.take_profit_net), stop_loss_net: num(r.stop_loss_net), left_over: num(r.left_over),
    capped: r.capped === true, payoff: (r.payoff as { price: string; pnl: string }[]).map((p) => ({ price: Number(p.price), pnl: Number(p.pnl) })),
  }
}
function preflight(b: Body): Reply {
  const read = readTicket(b)
  if (!read.ok) return read.reply
  const p = prepare(read.ticket)
  if (!p.ok) return p.reply
  const d = p.value.checked.data ?? {}
  const checks = (d.checks as Check[]).map(spreadCheckWire)
  const first = checks.find((c) => c.result === 'FAIL') ?? null
  return {
    body: {
      token: d.token, expires_in_ms: d.expires_in_ms, can_submit: d.can_submit, blocking: first ? { name: first.name, label: first.label, detail: first.detail } : null, checks, tick: Number(d.tick),
      wealth_plan: d.wealth_plan, spot: num(d.spot), buying_power: num(d.buying_power), legs: p.value.legs.map(legWire), resolved: resolvedWire(d),
    },
  }
}
function place(b: Body): Reply {
  const read = readTicket(b)
  if (!read.ok) return read.reply
  const token = text(b?.preflight_token)
  if (token === '') return refused(400, 'PREFLIGHT_TOKEN_REQUIRED', 'Check the spread first: a spread is sent only after its pre-flight', {})
  const t = read.ticket
  const p = prepare(t)
  if (!p.ok) return p.reply
  const d = p.value.checked.data ?? {}
  if (d.can_submit !== true) return refused(409, 'PREFLIGHT_BLOCKED', 'The checks no longer pass', { blocked: d.blocked })
  const r = resolvedWire(d)
  const placed = engine.command('place_spread', {
    venue: t.venue, structure: t.structure, legs: p.value.legs.map((l) => ({ contract: l.contract, side: l.side, ratio: l.ratio })), qty: r.qty, net: String((d.resolved as Record<string, unknown>).net),
    credit: r.credit, width: String(p.value.width), wealth_plan: t.plan, preflight_token: token,
  })
  if (!placed.ok) return fail(placed)
  const trade = engine.tradeById(text(placed.data?.tradeId))
  return { status: 202, body: { command_id: `scmd_${String(++commandCount).padStart(6, '0')}`, trade_id: trade ? ref(trade.ref) : null } }
}
const SPREAD_PATH = /^\/api\/spreads\/(S[0-9A-Za-z]+)\/(close|exits|exits\/preview)$/
const ORDER_PATH = /^\/api\/spreads\/orders\/([\w-]+)\/(modify|cancel)$/
const accepted = (id: string | null): Reply => ({ status: 202, body: { command_id: `scmd_${String(++commandCount).padStart(6, '0')}`, trade_id: id } })
/** The engine's open spread for a displayed reference (S…), or the reply that says there is none. */
function spreadOf(display: string): { ok: true; id: string } | { ok: false; reply: Reply } {
  const found = engine.tradeByRef(`T-${display.slice(1)}`)
  return found?.trade.spread ? { ok: true, id: found.trade.id } : { ok: false, reply: refused(404, 'SPREAD_NOT_FOUND', `${display} is not an open spread`, { trade_id: display }) }
}
function close(display: string, b: Body): Reply {
  const target = spreadOf(display)
  if (!target.ok) return target.reply
  const limit = text(b?.limit)
  if (limit !== '' && !DECIMAL.test(limit)) return refused(400, 'INVALID_PRICE', 'The close price must be a positive number', { limit: b?.limit })
  const r = engine.command('close_spread', { trade_id: target.id, ...(limit === '' ? {} : { limit }) })
  return r.ok ? accepted(display) : fail(r)
}
const percentOf = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null)
/** The two percentages of an exits request, or the refusal for a missing one. */
function exitsBody(b: Body): { ok: true; fields: { take_profit_pct: number; stop_loss_pct: number } } | { ok: false; reply: Reply } {
  const tp = percentOf(b?.take_profit_pct), sl = percentOf(b?.stop_loss_pct)
  return tp === null || sl === null ? { ok: false, reply: refused(400, 'INVALID_EXITS', 'Give a take-profit and a stop-loss as percentages', { take_profit_pct: b?.take_profit_pct, stop_loss_pct: b?.stop_loss_pct }) } : { ok: true, fields: { take_profit_pct: tp, stop_loss_pct: sl } }
}
function exits(display: string, b: Body, preview: boolean): Reply {
  const target = spreadOf(display), pct = exitsBody(b)
  if (!target.ok) return target.reply
  if (!pct.ok) return pct.reply
  const r = engine.command(preview ? 'preview_spread_exits' : 'set_spread_exits', { trade_id: target.id, ...pct.fields })
  if (!r.ok) return fail(r)
  const d = r.data ?? {}
  return preview
    ? { body: { take_profit_net: Number(d.take_profit_net), stop_loss_net: Number(d.stop_loss_net), take_profit_pnl: Number(d.take_profit_pnl), stop_loss_pnl: Number(d.stop_loss_pnl), problems: d.problems, warnings: d.warnings } }
    : accepted(display)
}
function orderCommand(orderId: string, what: string, b: Body): Reply {
  if (what === 'cancel') { const r = engine.command('cancel_order', { order_id: orderId }); return r.ok ? accepted(null) : fail(r) }
  const net = text(b?.net)
  if (!DECIMAL.test(net) || Number(net) <= 0) return refused(400, 'INVALID_PRICE', 'The net price must be a positive number', { net: b?.net })
  const r = engine.command('modify_order', { order_id: orderId, limit: net })
  return r.ok ? accepted(null) : fail(r)
}
/** Returns the reply for a Spreads read or command, or undefined when the path is not one. */
export function handleSpreads(method: string, path: string, query: URLSearchParams, b: Body): Reply | undefined {
  if (method === 'GET' && path === '/api/spreads') return { body: spreadsWire({ range: query.get('range'), from: query.get('from'), to: query.get('to') }) }
  if (method !== 'POST') return undefined
  if (path === '/api/spreads/preflight') return preflight(b)
  if (path === '/api/spreads') return place(b)
  const order = ORDER_PATH.exec(path)
  if (order?.[1] && order[2]) return orderCommand(order[1], order[2], b)
  const spread = SPREAD_PATH.exec(path)
  if (!spread?.[1]) return undefined
  return spread[2] === 'close' ? close(spread[1], b) : exits(spread[1], b, spread[2] === 'exits/preview')
}
