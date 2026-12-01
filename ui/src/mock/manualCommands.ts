// The Manual page's endpoints (19-api.md): the page view, bars, pre-flight, placing one single-leg order and switching the
// instrument. A command is accepted with 202, or refused with 4xx { reason_code, message, evidence } (REQ-API-001).
import type { CommandResult } from '@engine/contract/live'
import { TRADEABLE } from '@engine/fixtures/instruments'
import { engine, ref } from './adapter'
import { manualWire } from './manual'
import { strikesWire } from './strikes'
import { manualBars } from './manualBars'
import { checkWire } from './manualChecks'
interface Reply { status?: number; body: unknown }
type Body = Record<string, unknown> | undefined
let commandCount = 0
const refused = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Reply => ({ status, body: { reason_code, message, evidence } })
const fail = (r: Extract<CommandResult, { ok: false }>): Reply => refused(r.status, r.reason_code, r.message, r.evidence)
const text = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' ? String(v) : '')
const flag = (v: unknown): boolean => v === true
type Fields = { ok: true; fields: Record<string, unknown> } | { ok: false; reply: Reply }
const LIMIT = /^\d+(\.\d{1,6})?$/
/** The target the owner asked for: on or off, and how many percent above the entry. */
function targetOf(b: Body): { trg: boolean; pct: number | null; gain: number | null } {
  const target = b?.target as { enabled?: unknown; pct?: unknown; gain?: unknown } | undefined
  const on = flag(target?.enabled)
  const gain = on && typeof target?.gain === 'number' && target.gain > 0 ? target.gain : null
  return { trg: on, pct: on && gain === null ? Number(target?.pct ?? 0) / 100 : null, gain }
}
const sizing = (b: Body): Record<string, unknown> => ({ qty_mode: b?.qty_mode === 'MAN' ? 'MAN' : 'AUTO', qty: Number(b?.qty ?? 0), capital: Number(b?.capital ?? 0) })
/** The price part of a ticket: a market order has none, a limit order needs a positive decimal. */
function priceOf(b: Body): { ok: true; fields: Record<string, unknown> } | { ok: false; reply: Reply } {
  if (b?.order_type === 'MKT') return { ok: true, fields: { type: 'MKT' } }
  const limit = text(b?.limit_px)
  return LIMIT.test(limit) ? { ok: true, fields: { type: 'LMT', limit } } : { ok: false, reply: refused(400, 'INVALID_PRICE', 'The limit price must be a positive number', { limit_px: b?.limit_px }) }
}
/** The fields both pre-flight and placing read, checked before the engine sees them. */
function ticket(b: Body): Fields {
  const contract = text(b?.contract_id)
  if (contract === '') return { ok: false, reply: refused(400, 'CONTRACT_REQUIRED', 'Choose a contract first', {}) }
  const price = priceOf(b)
  if (!price.ok) return price
  const { trg, pct, gain } = targetOf(b)
  return { ok: true, fields: { venue: text(b?.broker) || engine.executionVenue, contract, ...price.fields, ...sizing(b), target_pct: pct, target_gain: gain, trg } }
}
function preflight(b: Body): Reply {
  const t = ticket(b)
  if (!t.ok) return t.reply
  const r = engine.command('preflight_order', t.fields)
  if (!r.ok) return fail(r)
  const d = r.data ?? {}
  const checks = (d.checks as Parameters<typeof checkWire>[0][]).map(checkWire)
  const first = checks.find((c) => c.result === 'FAIL') ?? null
  return {
    body: {
      token: d.token, expires_in_ms: d.expires_in_ms, can_submit: d.can_submit, blocking: first ? { name: first.name, label: first.label, detail: first.detail } : null, checks, warnings: d.warnings,
      quote: { bid: Number(d.bid), ask: Number(d.ask), mid: Number(d.mid), tick: Number(d.tick) }, resolved: d.resolved,
    },
  }
}
function place(b: Body): Reply {
  const t = ticket(b)
  if (!t.ok) return t.reply
  const quick = flag(b?.quick)
  const qty = Number(b?.qty ?? 0)
  const r = engine.command('place_order', { ...t.fields, qty, quick, preflight_token: text(b?.preflight_token) })
  if (!r.ok) return fail(r)
  const d = r.data ?? {}
  const trade = engine.tradeById(text(d.tradeId))
  return { status: 202, body: { command_id: `ocmd_${String(++commandCount).padStart(6, '0')}`, trade_id: trade ? ref(trade.ref) : null, order_id: d.orderId ?? null } }
}
function focus(b: Body): Reply {
  const symbol = text(b?.symbol)
  if (!TRADEABLE.some((i) => i.symbol === symbol)) return refused(404, 'UNKNOWN_INSTRUMENT', `${symbol || 'That'} is not a tradeable instrument`, { symbol })
  const r = engine.command('focus', { symbol, confirm: flag(b?.confirm) })
  return r.ok ? { body: { symbol } } : fail(r)
}
const strikesOf = (q: URLSearchParams): Reply => { const w = strikesWire(q.get('symbol') ?? engine.focus); return w ? { body: w } : refused(404, 'UNKNOWN_INSTRUMENT', 'That is not a tradeable instrument', {}) }
const barsOf = (q: URLSearchParams): Reply => ({ body: manualBars(q.get('symbol') ?? engine.focus, q.get('timeframe') ?? '', q.get('contract_id')) })
interface Route { method: string; path: string; run: (q: URLSearchParams, b: Body) => Reply }
const ROUTES: readonly Route[] = [
  { method: 'GET', path: '/api/manual', run: (q) => ({ body: manualWire(q.get('symbol'), q.get('broker')) }) },
  { method: 'GET', path: '/api/manual/bars', run: (q) => barsOf(q) },
  { method: 'GET', path: '/api/market/strikes', run: (q) => strikesOf(q) },
  { method: 'POST', path: '/api/orders/preflight', run: (_q, b) => preflight(b) },
  { method: 'POST', path: '/api/orders', run: (_q, b) => place(b) },
  { method: 'PUT', path: '/api/market/focus', run: (_q, b) => focus(b) },
]
/** Returns the reply for a Manual read or command, or undefined when the path is not one. */
export function handleManual(method: string, path: string, query: URLSearchParams, b: Body): Reply | undefined {
  return ROUTES.find((r) => r.method === method && r.path === path)?.run(query, b)
}
