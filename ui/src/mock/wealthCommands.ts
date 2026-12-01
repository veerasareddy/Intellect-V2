// The Wealth page's endpoints (19-api.md /v1/wealth/*): the plan view, the reset preview, and the owner's commands.
// A command is accepted with 202 and a command id, or refused with 4xx { reason_code, message, evidence } (REQ-API-001).
// Every rule (reason of at least five characters, never below zero, one posting per event) is the engine's.
import type { CommandResult } from '@engine/contract/live'
import { engine } from './adapter'
import { resetPreviewWire, wealthWire } from './wealth'
interface Reply { status?: number; body: unknown }
type Body = Record<string, unknown> | undefined
let commandCount = 0
const accepted = (extra: Record<string, unknown> = {}): Reply => ({ status: 202, body: { command_id: `wcmd_${String(++commandCount).padStart(6, '0')}`, ...extra } })
const refused = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Reply => ({ status, body: { reason_code, message, evidence } })
const reply = (r: CommandResult): Reply => (r.ok ? accepted(r.data ?? {}) : refused(r.status, r.reason_code, r.message, r.evidence))
const planOf = (b: Body): string => (typeof b?.plan === 'string' ? b.plan : '')
const amountOf = (b: Body): string => (typeof b?.amount === 'string' || typeof b?.amount === 'number' ? String(b.amount) : '')
function owner(name: 'wealth_withdraw' | 'wealth_adjust', b: Body, extra: Record<string, unknown> = {}): Reply {
  return reply(engine.command(name, { plan: planOf(b), amount: amountOf(b), reason: typeof b?.reason === 'string' ? b.reason : '', ...extra }))
}
function adjust(b: Body): Reply {
  const kind = typeof b?.kind === 'string' ? b.kind : ''
  return owner('wealth_adjust', b, { kind })
}
function verify(b: Body): Reply {
  const r = engine.command('wealth_verify', { plan: planOf(b) })
  return r.ok ? { status: 200, body: { plan: planOf(b), checks: (r.data?.checks ?? []) as unknown } } : reply(r)
}
interface Route { method: string; path: string; run: (query: URLSearchParams, b: Body) => Reply }
const previewOf = (query: URLSearchParams): Reply => {
  const plan = query.get('plan') ?? ''
  return engine.wealth.ladders[plan] ? { body: resetPreviewWire(plan) } : refused(404, 'PLAN_NOT_FOUND', `No plan ${plan}`)
}
const ROUTES: readonly Route[] = [
  { method: 'GET', path: '/api/wealth', run: (q) => ({ body: wealthWire(q.get('plan')) }) },
  { method: 'GET', path: '/api/wealth/reset-preview', run: (q) => previewOf(q) },
  { method: 'POST', path: '/api/wealth/verify', run: (_q, b) => verify(b) },
  { method: 'POST', path: '/api/wealth/withdrawals', run: (_q, b) => owner('wealth_withdraw', b) },
  { method: 'POST', path: '/api/wealth/adjustments', run: (_q, b) => adjust(b) },
  { method: 'PUT', path: '/api/wealth/active-plan', run: (_q, b) => reply(engine.command('wealth_active', { plan: planOf(b) })) },
]
/** Returns the reply for a wealth read or command, or undefined when the path is not one. */
export function handleWealth(method: string, path: string, query: URLSearchParams, b: Body): Reply | undefined {
  return ROUTES.find((r) => r.method === method && r.path === path)?.run(query, b)
}
