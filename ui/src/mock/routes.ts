// UI REST endpoints answered from the V2 mock engine. Reads come from adapter.ts; actions call the
// V2 engine's own commands, so every rule (preflight, protection, ledger, wealth) is the V2 one.
import * as A from './adapter'
import { analyticsWire } from './analytics'
import { contextWire } from './context'
import { intelWire } from './intel'
import { portfolioWire } from './portfolio'
import { positionsWire } from './positions'
import { handlePositionCommand } from './positionCommands'
import { handleManual } from './manualCommands'
import { handleSpreads } from './spreadCommands'
import { handleSettings } from './settingsCommands'
import { handleStudio } from './studioCommands'
import { handleWealth } from './wealthCommands'
import { decisionWire, scannerWire, storyWire, tapeWire } from './story'
import { studyWire } from './tradeStudy'
import { EXPIRY } from '@engine/market'
import healthFull from './fixtures/health_full.json'
import configInstruments from './fixtures/config_instruments.json'
import flowHistory from './fixtures/flow_ES_history.json'

export interface MockResponse { status?: number; body: unknown }
type Body = Record<string, unknown> | undefined
const ok = (body: unknown): MockResponse => ({ body })
const fail = (status: number, message: string): MockResponse => ({ status, body: { detail: { status: 'rejected', message }, message } })

/** Layout fixtures (scrubbed, no account data). Freshen every timestamp so the UI freshness checks pass. */
function fresh<T>(v: T): T {
  const now = A.iso()
  const walk = (x: unknown, k = ''): unknown => {
    if (Array.isArray(x)) return x.map((y) => walk(y, k))
    if (x && typeof x === 'object') return Object.fromEntries(Object.entries(x as Record<string, unknown>).map(([kk, y]) => [kk, walk(y, kk)]))
    if (typeof x === 'string' && /^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}/.test(x) && /(_at|timestamp|^ts$|updated|generated|last_)/i.test(k)) return now
    if (typeof x === 'number' && /freshness_sec|age_s|age_sec|_age$/.test(k)) return 0.4
    return x
  }
  return walk(v) as T
}

let lastEvent = 0
export const actionLog: string[] = []
const did = (what: string) => { actionLog.unshift(`${new Date().toLocaleTimeString()} ${what}`); lastEvent = Date.now() }
export const changedAt = () => lastEvent


export function handle(method: string, path: string, q: URLSearchParams, raw: unknown): MockResponse | undefined {
  const b = (raw && typeof raw === 'object' ? raw : undefined) as Body
  const E = A.engine
  const GET = method === 'GET', POST = method !== 'GET'
  // ── session ──
  if (GET && path === '/api/config/meta') return ok({ status: 'ok', data: { active_environment: 'paper', environment: 'paper' } })
  if (GET && path === '/api/auth/tws-status') return ok({ status: 'live', data: { paper: true, live: false, paper_port: 7497, live_port: 7496, neither: false } })
  if (POST && path === '/api/auth/login') return ok({ token: btoa(JSON.stringify({ sub: 'veera', role: 'owner' })), username: 'veera', display_name: 'Veera', environment: 'paper' })
  // ── system ──
  if (GET && path === '/api/system/app-version') return ok(A.envelope({ version: 'v2.0 · mock engine', git_sha: 'mock', boot_id: 'mock', in_docker: false, seed_date: 'unknown' }))
  if (POST && path === '/api/system/dry-run') { const en = q.get('enabled') === 'true'; const prev = A.safety().dry_run; E.command('set_dry_run', { environment: 'paper', enabled: en, confirm: true }); did(`Dry Run ${en ? 'ON' : 'OFF'}`); return ok(A.envelope({ message: `Dry Run ${en ? 'enabled' : 'disabled'} (mock)`, dry_run: en, previous: prev })) }
  if (POST && path === '/api/system/kill-switch') { const on = q.get('engaged') === 'true'; const r = E.command('set_kill_switch', { engaged: on }); did(`Kill switch ${on ? 'ON' : 'OFF'}`); return r.ok ? ok(A.envelope({ message: `Kill switch ${on ? 'engaged' : 'released'}`, kill_switch: on })) : fail(r.status, r.message) }
  if (POST && path === '/api/system/restart') { did('restart (mock)'); return ok({ status: 'ok', message: 'MOCK — restart simulated' }) }
  if (POST && path === '/api/system/stop') return ok({ status: 'ok', message: 'MOCK — stop not performed' })
  if (GET && path === '/api/health/full') return ok(healthLive())
  if (GET && path === '/api/health/pipeline') return ok(pipeline())
  if (GET && path === '/api/health/option-readiness') return ok(A.optionReadiness((q.get('symbol') ?? E.focus).toUpperCase()))
  if (GET && path.startsWith('/api/flow/')) return ok(path.endsWith('/history') ? fresh(flowHistory) : A.envelope({ symbol: path.split('/')[3], expiry: EXPIRY, call_premium: 1.2e6, put_premium: 0.9e6, net_premium: 0.3e6, cp_ratio: 1.33, delta_1m: 0.02, delta_5m: 0.05, trend: 'bullish', contracts_expected: 82, contracts_live: 82, sample_count: 400, basis: 'mock' }))
  if (GET && path === '/api/config/instruments') return ok(configInstruments)
  // ── manual orders ──
  // ── spreads ──
  // ── portfolio, wealth, trades ──
  if (GET && path === '/api/trades') return ok(A.trades())
  if (GET && path === '/api/portfolio') return ok(portfolioWire())
  if (GET && path === '/api/analytics') return ok(analyticsWire(q.get('range'), q.get('book')))
  if (GET && path === '/api/market/context') { const wire = contextWire((q.get('symbol') ?? E.focus).toUpperCase()); return wire ? ok(wire) : fail(404, 'That instrument is not watched, or has no option chain.') }
  if (GET && path === '/api/market/intelligence') { const wire = intelWire(q.get('symbol')); return wire ? ok(wire) : fail(404, 'That instrument is not watched, or has no option chain.') }
  if (GET && path === '/api/positions') return ok(positionsWire())
  const command = handlePositionCommand(method, path, b) ?? handleWealth(method, path, q, b) ?? handleManual(method, path, q, b) ?? handleSpreads(method, path, q, b) ?? handleSettings(method, path, b) ?? handleStudio(method, path, q, b)
  if (command) return command
  if (GET && path === '/api/scanners') return ok({ scanners: A.engine.scannersView().map(scannerWire) })
  if (GET && path === '/api/signals/tape') return ok({ tape: A.engine.tape.slice(0, Number(q.get('limit') ?? 50)).map(tapeWire) })
  if (GET && path === '/api/decisions') {
    const outcome = q.get('outcome'), scanner = q.get('scanner')
    const all = A.engine.decisions.filter((d) => (!outcome || d.outcome === outcome) && (!scanner || d.source === scanner))
    return ok({ decisions: all.slice(0, Number(q.get('limit') ?? 100)).map(decisionWire), total: all.length })
  }
  if (GET && path.startsWith('/api/decisions/')) {
    const found = A.engine.decisions.find((d) => d.decisionId === decodeURIComponent(path.slice('/api/decisions/'.length)))
    return found ? ok({ decision: decisionWire(found) }) : fail(404, 'No such decision')
  }
  if (GET && path.startsWith('/api/trades/') && path.endsWith('/story')) {
    const story = storyWire(decodeURIComponent(path.slice('/api/trades/'.length, -'/story'.length)))
    return story ? ok(story) : fail(404, 'No such trade')
  }
  if (GET && path.startsWith('/api/trades/') && path.endsWith('/study')) {
    const study = studyWire(decodeURIComponent(path.slice('/api/trades/'.length, -'/study'.length)))
    return study ? ok(study) : fail(404, 'No such trade')
  }
  // ── config (read-only on the mock; the manifest-generated Config replaces it, 28 A12) ──
  return undefined
}



/** /api/health/full: captured layout, with every market number replaced by live mock values. */
function healthLive() {
  const copy = fresh(JSON.parse(JSON.stringify(healthFull))) as { data: Record<string, unknown> }
  const d = copy.data
  d.system = { ...(d.system as object), dry_run: A.safety().dry_run }
  const live = A.prices()
  d.prices = Object.fromEntries(live.map((p) => [p.symbol, p.last]))
  d.prices_meta = Object.fromEntries(live.map((p) => [p.symbol, { source: 'tick', age_sec: +p.freshness_sec.toFixed(2), stale: p.status !== 'live' }]))
  const es2 = A.ohlc(A.engine.barsView('U:ES', '2m').bars)
  d.es_2m_closes = es2.map((b) => b.c)
  d.es_2m_timestamps = es2.map((b) => b.t)
  const symbols = d.symbols as Record<string, Record<string, unknown>>
  for (const sym of Object.keys(symbols)) {
    const lad = A.deltaLadder(sym), info = symbols[sym]!
    if (!lad.calls.length) continue
    const atm = (lad.calls as { strike: number; is_atm: boolean }[]).find((r) => r.is_atm)?.strike ?? lad.calls[Math.floor(lad.calls.length / 2)]!.strike
    const pick = (rows: Record<string, unknown>[]) => rows.find((r) => r.strike === atm)!
    const c = pick(lad.calls as Record<string, unknown>[]), p = pick(lad.puts as Record<string, unknown>[])
    const leg = (r: Record<string, unknown>) => ({ strike: atm, delta: r.delta, delta_error: +Math.abs(Math.abs(Number(r.delta)) - 0.5).toFixed(6), requested_tolerance: 0.1, age_sec: 0.4, bid: r.bid, ask: r.ask, status: 'exact' })
    const ks = (lad.calls as { strike: number }[]).map((r) => r.strike), range = `${Math.min(...ks)}-${Math.max(...ks)}`
    info.delta50 = { C: leg(c), P: leg(p), _diagnostic: { atm, call_strike: atm, call_delta: c.delta, call_valid: true, put_strike: atm, put_delta: p.delta, put_valid: true, same_strike: true, both_valid: true } }
    info.expiry = EXPIRY; info.strikes = ks.length; info.strike_range = range; info.greeks_range = range; info.greeks_count = ks.length * 2
    info.contracts_expected = ks.length * 2; info.contracts_live = ks.length * 2; info.greeks_age_ms = 120
    info.atm_band = { atm, required: ks, ready: true }
  }
  return copy
}

function pipeline() {
  const now = A.iso(), ib = A.engine.venueState.ibkr === 'READY'
  const c = (status: string, details: string) => ({ status, details, last_check: now })
  return { status: ib ? 'healthy' : 'degraded', components: { ib_connection: c(ib ? 'healthy' : 'unhealthy', ib ? 'Connected (mock)' : 'Disconnected (mock)'), order_status_cache: c('healthy', 'mock'), portfolio_cache: c('healthy', 'mock'), fill_dispatcher: c('healthy', 'mock'), execution_pipeline: c('healthy', 'V2 mock engine') }, trading_safe: ib, failed: ib ? [] : ['ib_connection'] }
}

