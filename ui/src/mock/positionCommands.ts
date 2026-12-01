// The position and order commands of 19-api.md, answered by the mock engine: modify and cancel an order,
// cancel all, limit exit, market exit (flatten), flatten all, and set the management policy. A command is
// accepted with 202 and a command id, or refused with 4xx { reason_code, message, evidence } (REQ-API-001).
import type { CommandResult } from '@engine/contract/live'
import { parseContractId } from '@engine/contract/contractId'
import { fmtPx, parsePx } from '@engine/contract/money'
import { roundToTick } from '@engine/contract/tick'
import { instrument } from '@engine/fixtures/instruments'
import { engine } from './adapter'
interface Reply { status?: number; body: unknown }
type Body = Record<string, unknown> | undefined
const POLICIES = ['SYSTEM_MANAGED', 'USER_MANAGED', 'PROTECTION_ONLY']
let commandCount = 0
const accepted = (extra: Record<string, unknown> = {}): Reply => ({ status: 202, body: { command_id: `cmd_${String(++commandCount).padStart(6, '0')}`, ...extra } })
const refused = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Reply => ({ status, body: { reason_code, message, evidence } })
/** The price the engine really placed: the owner's price put onto the instrument's tick grid. */
const appliedOf = (r: { data?: Record<string, unknown> }): Record<string, unknown> => (typeof r.data?.appliedPx === 'number' ? { applied_limit: r.data.appliedPx / 1e6 } : {})
const reply = (r: CommandResult): Reply => (r.ok ? accepted(appliedOf(r)) : refused(r.status, r.reason_code, r.message, r.evidence))
const decode = (part: string): string => decodeURIComponent(part)
/** A price the owner typed: a positive decimal. Anything else is refused before it reaches the engine. */
const priceOf = (value: unknown): string | null => (typeof value === 'string' || typeof value === 'number') && Number(value) > 0 && Number.isFinite(Number(value)) ? String(value) : null
type Parsed<T> = { ok: true; value: T } | { ok: false; reply: Reply }
const bad = (status: number, code: string, message: string, evidence: Record<string, unknown>): { ok: false; reply: Reply } => ({ ok: false, reply: refused(status, code, message, evidence) })
interface Change { limit?: string; qty?: number }
function parseChange(b: Body): Parsed<Change> {
  const change: Change = {}
  if (b?.limit !== undefined) {
    const limit = priceOf(b.limit)
    if (limit === null) return bad(400, 'INVALID_PRICE', 'The limit price must be a positive number', { limit: b.limit })
    change.limit = limit
  }
  if (b?.qty !== undefined) {
    const qty = Number(b.qty)
    if (!Number.isInteger(qty) || qty < 1) return bad(400, 'INVALID_QTY', 'The quantity must be a whole number of at least 1', { qty: b.qty })
    change.qty = qty
  }
  return change.limit === undefined && change.qty === undefined ? bad(400, 'NOTHING_TO_CHANGE', 'Give a new limit price or quantity', {}) : { ok: true, value: change }
}
function modify(id: string, b: Body): Reply {
  const parsed = parseChange(b)
  return parsed.ok ? reply(engine.command('modify_order', { order_id: id, ...parsed.value })) : parsed.reply
}
/** The price that earns `pct` percent over what the position cost, on the instrument's tick grid and rounded up so it never earns less. */
function priceAbove(allocation: string, pct: number): string | null {
  const [exposure, ref] = allocation.split('#')
  const position = engine.positionsView().find((p) => p.exposureKey === exposure && (ref === undefined || p.tradeRef === ref))
  if (!position) return null
  const inst = instrument(parseContractId(position.contract).symbol)
  return fmtPx(roundToTick(inst, Math.round(parsePx(position.avgCost) * (1 + pct / 100)), 'up'), 6)
}
function limitExit(key: string, b: Body): Reply {
  const pct = typeof b?.target_pct === 'number' && b.target_pct > 0 ? b.target_pct : null
  if (pct !== null) {
    const price = priceAbove(key, pct)
    return price === null ? refused(404, 'POSITION_NOT_FOUND', 'No open position for this trade', { allocation: key }) : reply(engine.command('limit_exit', { exposure_key: key, limit: price }))
  }
  const limit = priceOf(b?.limit)
  return limit === null ? refused(400, 'INVALID_PRICE', 'The limit price must be a positive number', { limit: b?.limit }) : reply(engine.command('limit_exit', { exposure_key: key, limit }))
}
function policy(key: string, b: Body): Reply {
  const wanted = typeof b?.policy === 'string' ? b.policy : ''
  return POLICIES.includes(wanted) ? reply(engine.command('set_policy', { exposure_key: key, policy: wanted })) : refused(422, 'INVALID_POLICY', `The policy must be one of ${POLICIES.join(', ')}`, { policy: b?.policy })
}
interface Route { method: string; pattern: RegExp; run: (match: readonly string[], b: Body) => Reply }
const arg = (match: readonly string[]): string => decode(match[1] ?? '')
const ROUTES: readonly Route[] = [
  { method: 'PATCH', pattern: /^\/api\/orders\/([^/]+)$/, run: (m, b) => modify(arg(m), b) },
  { method: 'DELETE', pattern: /^\/api\/orders\/([^/]+)$/, run: (m) => reply(engine.command('cancel_order', { order_id: arg(m) })) },
  { method: 'POST', pattern: /^\/api\/orders\/cancel-all$/, run: () => reply(engine.command('cancel_all', {})) },
  { method: 'POST', pattern: /^\/api\/positions\/flatten-all$/, run: () => reply(engine.command('flatten_all', {})) },
  { method: 'POST', pattern: /^\/api\/positions\/([^/]+)\/limit-exit$/, run: (m, b) => limitExit(arg(m), b) },
  { method: 'POST', pattern: /^\/api\/positions\/([^/]+)\/flatten$/, run: (m) => reply(engine.command('flatten', { exposure_key: arg(m) })) },
  { method: 'PUT', pattern: /^\/api\/positions\/([^/]+)\/policy$/, run: (m, b) => policy(arg(m), b) },
]
/** Returns the reply for a position or order command, or undefined when the path is not one. */
export function handlePositionCommand(method: string, path: string, b: Body): Reply | undefined {
  for (const route of ROUTES) {
    const match = route.pattern.exec(path)
    if (match && route.method === method) return route.run(match, b)
  }
  return undefined
}
