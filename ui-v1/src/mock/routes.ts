// V1 REST endpoints answered from the V2 mock engine. Reads come from adapter.ts; actions call the
// V2 engine's own commands, so every rule (preflight, protection, ledger, wealth) is the V2 one.
import * as A from './adapter'
import { EXPIRY } from '@v2/mock/engine/market'
import type { CommandResult } from '@v2/contract/live'
import healthFull from './fixtures/health_full.json'
import runtimeState from './fixtures/config_runtime-state.json'
import configDomains from './fixtures/config_domains.json'
import configDomainIb from './fixtures/config_domain_ib.json'
import configExport from './fixtures/config_export.json'
import configInstruments from './fixtures/config_instruments.json'
import readiness from './fixtures/system_readiness.json'
import portfolioRisk from './fixtures/views_portfolio-risk.json'
import flowHistory from './fixtures/flow_ES_history.json'

export interface MockResponse { status?: number; body: unknown }
type Body = Record<string, unknown> | undefined
const ok = (body: unknown): MockResponse => ({ body })
const fail = (status: number, message: string): MockResponse => ({ status, body: { detail: { status: 'rejected', message }, message } })

/** Fixtures were captured once from V1 (scrubbed). Freshen every timestamp so V1 freshness checks pass. */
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

function contractOf(b: Body): string {
  const sym = String(b?.symbol ?? 'SPX').toUpperCase()
  const right = String(b?.right ?? 'C').toUpperCase().startsWith('P') ? 'P' : 'C'
  return `${sym}:${EXPIRY}:${Number(b?.strike)}:${right}`
}
function result(r: CommandResult, msg: string) {
  if (r.ok) { did(msg); return ok({ status: 'ok', success: true, message: `${msg} (mock)`, trade_id: String(r.data?.tradeId ?? ''), order_id: null, latency_ms: 12 }) }
  return fail(r.status ?? 400, `${r.reason_code}: ${r.message}`)
}

export function handle(method: string, path: string, q: URLSearchParams, raw: unknown): MockResponse | undefined {
  const b = (raw && typeof raw === 'object' ? raw : undefined) as Body
  const E = A.engine
  const GET = method === 'GET', POST = method !== 'GET'
  // ── session ──
  if (GET && path === '/api/config/meta') return ok({ status: 'ok', data: { active_environment: 'paper', environment: 'paper' } })
  if (GET && path === '/api/auth/tws-status') return ok({ status: 'live', data: { paper: true, live: false, paper_port: 7497, live_port: 7496, neither: false } })
  if (POST && path === '/api/auth/login') return ok({ token: btoa(JSON.stringify({ sub: 'veera', role: 'owner' })), username: 'veera', display_name: 'Veera', environment: 'paper' })
  if (GET && path === '/api/auth/me') return ok({ username: 'veera', role: 'owner', environment: 'paper' })
  // ── system ──
  if (GET && path === '/api/system/app-version') return ok(A.envelope({ version: 'v2.0-proto (V1 UI on V2 mock)', git_sha: 'mock', boot_id: 'mock', in_docker: false, seed_date: 'unknown' }))
  if (GET && path === '/api/system/update-status') return ok(A.envelope({ update_available: false, current_version: 'v2.0-proto', latest_version: null, in_docker: false }))
  if (GET && path === '/api/system/readiness') return ok(fresh(readiness))
  if (GET && path === '/api/system/safety-status') return ok(A.safety())
  if (GET && path === '/api/system/status') return ok(A.envelope({ ...A.safety(), running: true }))
  if (POST && path === '/api/system/dry-run') { const en = q.get('enabled') === 'true'; const prev = A.safety().dry_run; E.command('set_dry_run', { environment: 'paper', enabled: en, confirm: true }); did(`Dry Run ${en ? 'ON' : 'OFF'}`); return ok(A.envelope({ message: `Dry Run ${en ? 'enabled' : 'disabled'} (mock)`, dry_run: en, previous: prev })) }
  if (POST && path === '/api/system/restart') { did('restart (mock)'); return ok({ status: 'ok', message: 'MOCK — restart simulated' }) }
  if (POST && path === '/api/system/stop') return ok({ status: 'ok', message: 'MOCK — stop not performed' })
  if (GET && path === '/api/health/full') return ok(healthLive())
  if (GET && path === '/api/health/pipeline') return ok(pipeline())
  if (GET && path === '/api/health/option-readiness') return ok(A.optionReadiness((q.get('symbol') ?? E.focus).toUpperCase()))
  if (GET && path === '/api/health/option-bars-full') return ok(A.optionBarsFull((q.get('symbol') ?? E.focus).toUpperCase(), Number(q.get('strike')), q.get('right') ?? 'C', Number(q.get('n') ?? 120), Number(q.get('timeframe') ?? 120)))
  if (GET && path === '/api/health/bars-multi') return ok(A.barsMulti((q.get('symbol') ?? 'ES').toUpperCase(), q.get('timeframes') ?? '1 min,2 mins,5 mins,10 mins', Number(q.get('max_bars') ?? 60)))
  if (GET && path.startsWith('/api/options/chain-moxy-states/')) return ok(A.chainMoxyStates(decodeURIComponent(path.split('/').pop()!).toUpperCase()))
  if (GET && (path === '/api/health/bars-1m' || path === '/api/health/bars-5m')) return ok(A.bars(q.get('symbol') ?? 'ES', path.endsWith('1m') ? '1m' : '5m'))
  if (GET && path === '/api/charts/moxy') return ok(A.moxyBars(q.get('symbol') ?? 'SPX', q.get('timeframe') ?? '5m'))
  if (GET && path.startsWith('/api/flow/')) return ok(path.endsWith('/history') ? fresh(flowHistory) : A.envelope({ symbol: path.split('/')[3], expiry: EXPIRY, call_premium: 1.2e6, put_premium: 0.9e6, net_premium: 0.3e6, cp_ratio: 1.33, delta_1m: 0.02, delta_5m: 0.05, trend: 'bullish', contracts_expected: 82, contracts_live: 82, sample_count: 400, basis: 'mock' }))
  if (GET && path === '/api/prices') return ok(A.envelope(A.prices()))
  if (GET && path === '/api/trend-decision') return ok({ direction: 'bullish', confidence: 0.64, bull_score: 4, bear_score: 1, reason: 'EMA stack up, Moxy bull', conditions: [{ name: 'ema', dir: 'bull', strength: 'strong', reason: 'EMA21 > EMA100' }], timestamp: Date.now() / 1000, symbol: q.get('symbol') ?? 'SPX' })
  if (GET && path === '/api/config/instruments') return ok(configInstruments)
  // ── manual orders ──
  if (GET && path === '/api/v2/manual/broker-status') return ok(A.brokerStatus())
  if (GET && path === '/api/v2/manual/all-positions') return ok(A.allPositions())
  if (GET && path === '/api/v2/manual/all-orders') return ok(A.allOrders())
  if (GET && path === '/api/v2/manual/spread-counts') return ok({ working: A.spreadWorking().count, open: A.spreadPositions().count })
  if (GET && path === '/api/v2/manual/preferred-instrument') return ok({ instrument: E.focus, active_instrument: E.focus })
  if (POST && path === '/api/v2/manual/preferred-instrument') { const sym = String(b?.instrument ?? b?.symbol ?? 'SPX'); E.command('focus', { symbol: sym, confirm: true }); return ok({ instrument: sym, active_instrument: sym, status: 'ok' }) }
  if (GET && path.startsWith('/api/v2/options/delta-ladder/')) return ok(A.deltaLadder(path.split('/').pop()!.toUpperCase()))
  if (GET && path === '/api/v2/options/contract-quote') { const lad = A.deltaLadder(q.get('symbol') ?? 'SPX'); const right = (q.get('right') ?? 'C').toUpperCase().startsWith('P') ? 'puts' : 'calls'; const r = (lad[right] as { strike: number }[]).find((x) => x.strike === Number(q.get('strike'))) as Record<string, unknown> | undefined; return ok({ contract_key: `${q.get('symbol')}_${q.get('strike')}_${q.get('right')}`, symbol: q.get('symbol'), strike: Number(q.get('strike')), right: q.get('right'), bid: r?.bid ?? null, ask: r?.ask ?? null, mid: r?.mid ?? null, spread: r?.spread ?? null, last: r?.mid ?? null, iv: r?.iv ?? null, delta: r?.delta ?? null, greeks_age_ms: 300, stale: false, data_version: 1 }) }
  if (GET && path === '/api/orders/status') return ok(A.ordersStatus())
  if (POST && path === '/api/v2/manual/preflight') {
    const r = E.command('preflight_order', { venue: String(b?.broker ?? 'ibkr'), contract: contractOf(b), qty: Number(b?.quantity), limit: b?.limit_price ? String(b.limit_price) : b?.price ? String(b.price) : undefined })
    if (!r.ok) return ok({ can_submit: false, preflight_token: null, blocking_reasons: [`${r.reason_code}: ${r.message}`], warnings: [], checks: [] })
    const d = r.data as { checks: { name: string; result: string; values: Record<string, unknown> }[]; blocked: string[]; can_submit: boolean; warnings: string[] }
    return ok({ can_submit: d.can_submit, preflight_token: 'mock-preflight', blocking_reasons: d.blocked, warnings: d.warnings, checks: d.checks.map((c) => ({ category: c.name, status: c.result === 'PASS' ? 'pass' : c.result === 'WARN' ? 'warn' : 'fail', message: `${c.name}: ${JSON.stringify(c.values)}` })) })
  }
  if (POST && (path === '/api/v2/manual/order' || path === '/api/v2/manual/quick-order' || path === '/api/v2/manual/multi-order')) {
    // /order and /quick-order send action + limit_price + sell_percentage; /multi-order sends side + price + target_pct.
    if (String(b?.action ?? b?.side ?? 'BUY').toUpperCase().startsWith('S')) return fail(400, 'MOCK_UNSUPPORTED: opening SELL orders are not simulated; exit from the position row')
    const mkt = String(b?.order_type ?? '').toLowerCase().startsWith('m')
    const pct = Number(b?.sell_percentage ?? b?.target_pct ?? 25)
    const r = E.command('place_order', { quick: true, venue: String(b?.broker ?? 'ibkr'), contract: contractOf(b), qty: Number(b?.quantity), type: mkt ? 'MKT' : 'LMT', limit: mkt ? undefined : String(b?.limit_price ?? b?.price), trg: Boolean(b?.trg_mode), target_pct: pct / (pct > 1 ? 100 : 1) })
    return result(r, `BUY ${String(b?.quantity)} ${contractOf(b)}`)
  }
  if (POST && path === '/api/v2/manual/pre-trade-alert') return ok({ status: 'ok', sent: false, message: 'MOCK — not sent' })
  if (POST && (path === '/api/trade/cancel-order' || path === '/api/v2/manual/cancel')) { const id = A.orderIds.get(Number(b?.order_id)) ?? String(b?.order_id); return result(E.command('cancel_order', { order_id: id }), `cancel ${id}`) }
  if (POST && path === '/api/trade/cancel-all-orders') return result(E.command('cancel_all', {}), 'cancel all')
  if (POST && (path === '/api/v2/manual/modify-order' || path === '/api/v2/manual/modify-broker-order')) { const id = A.orderIds.get(Number(b?.order_id)) ?? String(b?.order_id); return result(E.command('modify_order', { order_id: id, limit: String(b?.new_price ?? b?.price), qty: b?.new_quantity }), `modify ${id}`) }
  if (POST && (path === '/api/trade/emergency-sell' || path === '/api/trade/limit-sell')) {
    const key = exposureFor(b)
    if (!key) return fail(404, 'POSITION_NOT_FOUND: no open position for this contract')
    return path.endsWith('emergency-sell') ? result(E.command('flatten', { exposure_key: key }), 'market exit') : result(E.command('limit_exit', { exposure_key: key, limit: String(b?.price) }), `limit exit @ ${String(b?.price)}`)
  }
  if (POST && path === '/api/trade/close-all') return result(E.command('flatten_all', {}), 'close all')
  // ── spreads ──
  if (GET && path === '/api/v2/manual/spread-positions') return ok(A.spreadPositions())
  if (GET && path === '/api/v2/manual/spread-working-orders') return ok(A.spreadWorking())
  if (GET && path === '/api/v2/manual/spread-history') return ok(A.spreadHistory())
  if (POST && path === '/api/v2/manual/spread-preflight') return ok({ can_submit: true, preflight_token: 'mock-spread', blocking_reasons: [], warnings: ['Manual spreads reach the broker even with Dry Run on'], checks: [{ category: 'combo', status: 'pass', message: 'native combo supported' }], spread_details: null })
  if (POST && path === '/api/v2/manual/spread-quick-order') return placeSpread(b)
  if (POST && path === '/api/v2/manual/spread-close') return result(E.command('close_spread', { trade_id: String(b?.trade_id) }), `close spread ${String(b?.trade_id)}`)
  // ── portfolio, wealth, trades ──
  if (GET && path === '/api/views/portfolio-risk') return ok(portfolio())
  if (GET && path === '/api/wealth/full') return ok(A.wealthFull(q.get('model')))
  if (GET && path === '/api/wealth/models') return ok(A.wealthModels())
  if (POST && path === '/api/wealth/reconcile') return ok({ ok: true, environment: 'paper', models: [{ model: A.engine.wealth.active, drift: 0, trade_rows: 0 }], unapplied_closed_trades: [], unapplied_count: 0 })
  if (GET && path === '/api/views/trade-center') return ok(A.tradeCenter())
  if (GET && path === '/api/views/review') return ok(A.review((q.get('range') ?? 'all') as 'all'))
  if (GET && path === '/api/trades') return ok(A.trades())
  // ── config (read-only in this prototype; V1 config shape is mapped in Phase 2) ──
  if (GET && path === '/api/config/runtime-state') return ok(fresh(runtimeState))
  if (GET && path === '/api/config/domains') return ok(configDomains)
  if (GET && path.startsWith('/api/config/domain/')) return ok(configDomainIb)
  if (GET && path === '/api/config/export') return ok(configExport)
  if (GET && path === '/api/config/audit-log') return ok({ status: 'ok', data: { entries: [] }, entries: [] })
  if (POST && path.startsWith('/api/config/')) { did(`config change ${path} (mock, not stored)`); return ok({ status: 'ok', success: true, message: 'MOCK — saved in this session only' }) }
  return undefined
}

function exposureFor(b: Body): string | null {
  const contract = b?.con_id !== undefined ? A.conIds.get(Number(b.con_id)) : undefined
  const tradeId = b?.trade_id ? A.tradeIds.get(String(b.trade_id)) : undefined
  const p = A.engine.positionsView().find((x) => (contract && x.contract === contract) || (tradeId && x.tradeId === tradeId))
  return p?.exposureKey ?? null
}

function placeSpread(b: Body): MockResponse {
  const sym = String(b?.symbol ?? 'SPX'), qty = Number(b?.quantity ?? 1)
  const c = (k: number, r: 'C' | 'P') => `${sym}:${EXPIRY}:${k}:${r}`
  const st = String(b?.strategy_type ?? 'credit_spread')
  let legs: { contract: string; side: 'BUY' | 'SELL'; ratio: number }[] = []
  let width = 5, credit = true, structure = 'CREDIT_SPREAD'
  if (st === 'iron_condor') {
    structure = 'IRON_CONDOR'
    legs = [{ contract: c(Number(b?.short_strike), 'P'), side: 'SELL', ratio: 1 }, { contract: c(Number(b?.long_strike), 'P'), side: 'BUY', ratio: 1 }, { contract: c(Number(b?.call_short_strike), 'C'), side: 'SELL', ratio: 1 }, { contract: c(Number(b?.call_long_strike), 'C'), side: 'BUY', ratio: 1 }]
    width = Math.abs(Number(b?.short_strike) - Number(b?.long_strike))
  } else if (st === 'straddle' || st === 'strangle') {
    structure = st.toUpperCase(); credit = false
    const ck = Number(b?.straddle_strike ?? b?.strangle_call_strike), pk = Number(b?.straddle_strike ?? b?.strangle_put_strike)
    legs = [{ contract: c(ck, 'C'), side: 'BUY', ratio: 1 }, { contract: c(pk, 'P'), side: 'BUY', ratio: 1 }]
  } else {
    const r = String(b?.direction ?? 'PUT').startsWith('C') ? 'C' : 'P'
    legs = [{ contract: c(Number(b?.short_strike), r), side: 'SELL', ratio: 1 }, { contract: c(Number(b?.long_strike), r), side: 'BUY', ratio: 1 }]
    width = Math.abs(Number(b?.short_strike) - Number(b?.long_strike))
  }
  const net = Number(b?.limit_price) || 1
  return result(A.engine.command('place_spread', { venue: String(b?.broker ?? 'ibkr'), structure, qty, net: net.toFixed(2), credit, width: String(width), legs }), `${st} ×${qty} @ ${net}`)
}

/** V1 /api/health/full: captured layout, with every market number replaced by live mock values. */
function healthLive() {
  const copy = fresh(JSON.parse(JSON.stringify(healthFull))) as { data: Record<string, unknown> }
  const d = copy.data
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

function portfolio() {
  const t = JSON.parse(JSON.stringify(portfolioRisk)) as { data: Record<string, unknown> }
  const v = A.engine.venuesView(), ib = v.find((x) => x.venue === 'ibkr')?.accounts[0], tt = v.find((x) => x.venue === 'tastytrade')?.accounts[0]
  const pos = A.engine.positionsView(), rs = A.singleReceipts().filter((r) => r.book !== 'DRY')
  const unreal = pos.reduce((s, p) => s + Number(p.pnl), 0), realized = rs.reduce((s, r) => s + Number(r.net), 0)
  const wins = rs.filter((r) => Number(r.net) > 0), losses = rs.filter((r) => Number(r.net) <= 0)
  const w = A.wealthFull().data.wealth
  const d = t.data
  d.system = { running: true, broker_connected: true, environment: 'paper', dry_run: A.safety().dry_run, pid: 4242, shutdown: false }
  d.account = { ...(d.account as object), net_liq: Number(ib?.netLiq ?? 0), cash: Number(ib?.cash ?? 0), pos_val: Number(ib?.netLiq ?? 0) - Number(ib?.cash ?? 0), buying_power: Number(ib?.buyingPower ?? 0), available: Number(ib?.buyingPower ?? 0), wealth_model: w.model_name, wealth_week: w.current_week, wealth_phase: w.phase, wealth_seed: w.start_capital, realized_pnl_total: realized, reconciled_total: realized, reconcile_drift: 0, source: 'mock' }
  d.pnl = { unrealized: unreal, realized, combined: unreal + realized, daily: unreal + realized, today_trades: rs.length }
  d.positions_summary = { open: pos.length, total_contracts: pos.reduce((s, p) => s + p.qty, 0), winners: pos.filter((p) => Number(p.pnl) > 0).length, losers: pos.filter((p) => Number(p.pnl) < 0).length, best: pos[0]?.label ?? '—', worst: pos[pos.length - 1]?.label ?? '—' }
  d.trade_analytics = { total: rs.length, wins: wins.length, losses: losses.length, win_rate: rs.length ? (wins.length / rs.length) * 100 : 0, decided: rs.length, gross_pnl: realized, avg_win: wins.length ? wins.reduce((s, r) => s + Number(r.net), 0) / wins.length : 0, avg_loss: losses.length ? losses.reduce((s, r) => s + Number(r.net), 0) / losses.length : 0, avg_hold: '12m', open: pos.length }
  d.risk_summary = { total_open_positions: pos.length, total_unrealized_pnl: unreal, largest_single_loss: Math.min(0, ...pos.map((p) => Number(p.pnl))) }
  d.open_positions = A.tradeCenter().data.active_trades.map((a) => ({ ...a, management_policy: 'SYSTEM_MANAGED' }))
  d.trade_log = rs.map((r, i) => ({ trade_id: r.tradeRef, session_trade_num: r.seq, num: i + 1, symbol: r.contract.split(' ')[0], contract: r.contract, direction: r.direction === 'CALL' ? 'bullish' : 'bearish', strategy: r.strategy, qty: r.qty, entry_price: Number(r.entryVwap), exit_price: Number(r.exitVwap), pnl: Number(r.net), pct: r.returnPct, outcome: Number(r.net) > 0 ? 'WIN' : 'LOSS', entry_time: A.iso(r.firstEntryTs), exit_time: A.iso(r.lastExitTs), hold_seconds: r.holdS, duration: `${Math.round(r.holdS / 60)}m`, environment: 'paper', broker: r.venue }))
  d.tastytrade_account = { connected: true, account_id: tt?.account ?? '5WT20481', environment: 'paper', net_liquidation: Number(tt?.netLiq ?? 0), buying_power: Number(tt?.buyingPower ?? 0), cash_balance: Number(tt?.cash ?? 0), broker_name: 'Tastytrade', today_pl: Number(tt?.todayPnl ?? 0), all_time_pl: Number(tt?.allTime ?? 0) }
  d.tradier_account = null
  d.schwab_account = null
  return { ...t, generated_at: A.iso() }
}
