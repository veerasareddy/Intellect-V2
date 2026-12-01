// Translates V2 MockEngine state into the reply shapes the UI expects. This file is the
// written-down contract between the screens and the V2 engine: Phase 2 implements these
// shapes (or moves each page to the V2 contract) and deletes the mock.
import { MockEngine } from '@engine/engine'
import type { Bar } from '@engine/indicators'
import { parseContractId } from '@engine/contract/contractId'
import { historyOfOption, readiness, rulesFor } from '@engine/optionHistory'
import type { ReceiptView } from '@engine/contract/live'
import { toPx } from '@engine/contract/money'

const scenario = new URLSearchParams(window.location.search).get('scenario') ?? 'NORMAL_SESSION'
export const engine = new MockEngine({ scenario: scenario as 'NORMAL_SESSION' })
/**
 * The demo book of the UI mock, so a screen shows what a busy desk looks like: two more spreads that open within a few seconds, and two
 * orders resting above the market (a credit above the mid waits), which are what the working-order controls are for. Only the default session.
 */
function seedDemoBook(): void {
  if (scenario !== 'NORMAL_SESSION') return
  engine.creditSpread('SPX', 'C', 2)
  engine.ironCondor('SPX', 3)
  engine.ironCondor('SPX', 4, 'ibkr', 5, toPx(1.2))
  engine.creditSpread('SPX', 'C', 3, 'ibkr', { edge: toPx(0.9) })
}
seedDemoBook()
setInterval(() => engine.tick(500), 500)

/** Simulated exchange time → wall clock, so the UI freshness checks see live data. */
export const real = (simMs: number) => Date.now() - (engine.market.now - simMs)
export const iso = (simMs: number = engine.market.now) => new Date(real(simMs)).toISOString()
/** The date an option expires, as the screens show it: today's New York date. A 0DTE option expires the day it is looked at, and every other time on screen is already moved onto the real clock (`iso`). */
export const expiryToday = (compact: boolean): string => { const d = new Intl.DateTimeFormat('en-CA', { timeZone: 'America/New_York' }).format(new Date(iso())); return compact ? d.replaceAll('-', '') : d }
export const envelope = <T>(data: T) => ({ status: 'live', reason: null, freshness_sec: 0.4, timestamp: iso(), data })
const n = (s: string | null | undefined) => (s === null || s === undefined ? 0 : Number(s))
const SYM = ['ES', 'SPX', 'SPY', 'NQ', 'QQQ', 'IWM', 'VIX']

export const ref = (tradeRef: string) => tradeRef.replace(/^T-/, 'S')
export function prices() {
  return engine.quotesView().filter((q) => SYM.includes(q.symbol)).map((q) => {
    const px = Number(q.px), tick = q.symbol === 'VIX' ? 0.01 : px > 1000 ? 0.25 : 0.01
    return { symbol: q.symbol, last: px, bid: +(px - tick).toFixed(2), ask: +(px + tick).toFixed(2), timestamp: iso(), written_at: iso(), source: 'mock', freshness_sec: q.ageMs / 1000, status: q.quality === 'LIVE' ? 'live' : 'stale' }
  })
}

export function deltaLadder(sym: string) {
  const ch = engine.chainView(sym)
  if (!ch) return { symbol: sym, underlying_price: null, calls: [], puts: [], data_version: 0, timestamp: iso(), all_stale: true, data_health: 'frozen' }
  const row = (q: typeof ch.rows[number]['call'], strike: string) => ({
    delta_target: Math.round(Math.abs(q.delta) * 100) / 100, strike: Number(strike), delta: q.delta,
    bid: n(q.bid), ask: n(q.ask), mid: n(q.mid), spread: +(n(q.ask) - n(q.bid)).toFixed(2), iv: q.iv / 100, gamma: q.gamma, theta: q.theta, vega: null,
    // Quiet strikes keep their last quote while the chain is LIVE; the chain reads quote age as greeks
    // freshness, so cap it then. Stale/frozen scenarios report the real age.
    greeks_age_ms: ch.health === 'LIVE' ? Math.min(q.ageMs, 1500) : q.ageMs, stale: ch.health !== 'LIVE' && q.ageMs > 60_000, is_atm: strike === ch.atmStrike,
  })
  return {
    symbol: sym, underlying_price: Number(ch.spot), calls: ch.rows.map((r) => row(r.call, r.strike)), puts: ch.rows.map((r) => row(r.put, r.strike)),
    data_version: engine.journal.records.length, timestamp: iso(), all_stale: ch.health !== 'LIVE', effective_underlying: Number(ch.spot),
    underlying_source: 'price_feed', parity_implied_underlying: null, parity_drift_points: null, max_greeks_age_ms: ch.health === 'LIVE' ? Math.min(ch.maxGreeksAgeMs, 1500) : ch.maxGreeksAgeMs,
    data_health: ch.health === 'LIVE' ? 'live' : ch.health === 'FROZEN' ? 'frozen' : 'stale', atm_source: 'delta', chain_expiry: ch.expiry,
  }
}

const barTs = (t: number) => new Date(real(t)).toISOString().replace('T', ' ').replace(/\.\d+Z$/, '+00:00')
/** The trading day of an instant: the New York calendar date, never the UTC date (05 §3a). */
const SESSION_DATE = new Intl.DateTimeFormat('en-CA', { timeZone: 'America/New_York', year: 'numeric', month: '2-digit', day: '2-digit' })
const sessionDate = (simMs: number = engine.market.now) => SESSION_DATE.format(real(simMs))
export const ohlc = (bs: Bar[], fmt = barTs) => bs.map((b) => ({ t: fmt(b.t), o: +b.o.toFixed(2), h: +b.h.toFixed(2), l: +b.l.toFixed(2), c: +b.c.toFixed(2) }))
const AVAILABLE = { state: 'OK', reason: 'data available', detail: '', broker: 'mock', hint: '' }
const TF_LABEL: Record<string, string> = { '1m': '1 min', '2m': '2 mins', '5m': '5 mins', '10m': '10 mins', '15m': '15 mins' }

export function bars(sym: string, tf: '1m' | '5m') {
  const b = engine.barsView(`U:${sym}`, tf).bars
  return { status: 'live', symbol: sym, timeframe: TF_LABEL[tf], closes: b.map((x) => x.c), timestamps: b.map((x) => barTs(x.t)), candles: ohlc(b), bars: b.length, availability: AVAILABLE }
}

/** The most VOG minimum bars any lane asks for: a strike needs that many before anything reads it (REQ-MD-018). */
export const vogMinBars = (): number => Math.max(...['spx_oss_2m', 'es_5pt_scalper'].map((l) => engine.config.num(`lane.${l}.vog.min_bars`)))
const STATES = ['COMPLETE', 'FILLING', 'GAPPED', 'LISTED_LATE', 'VENDOR_UNAVAILABLE', 'UNFILLED'] as const
/** /api/health/option-readiness: the history state of every contract of the instrument, recomputed from its stored bars (REQ-MD-018, REQ-MD-022). */
export function optionReadiness(sym: string) {
  const now = engine.market.now
  const rules = rulesFor(vogMinBars(), 10)
  const opts = [...(engine.market.underlying(sym)?.opts.values() ?? [])]
  const hist = opts.map((o) => ({ o, h: historyOfOption(o, now, rules) }))
  const ready = readiness(hist.map((x) => x.h.state))
  const count = (state: string): number => hist.filter((x) => x.h.state === state).length
  const fillable = hist.filter((x) => x.h.state !== 'LISTED_LATE' && x.h.state !== 'VENDOR_UNAVAILABLE')
  const gate = engine.config.num('md.history.entry_gate_coverage_pct')
  const WARM = 50
  const TOPUP_MS = engine.config.num('md.history.topup_interval_min') * 60_000
  const label = (o: (typeof opts)[number]): string => `${o.symbol} ${String(o.strike)} ${o.right === 'C' ? 'call' : 'put'}`
  return {
    symbol: sym, ready: ready.pct !== null && ready.pct >= gate, gate_pct: gate, strikes_total: ready.fillable, strikes_ready: ready.complete, strikes_warming: count('FILLING') + count('GAPPED'), strikes_empty: count('UNFILLED'),
    pct_ready: ready.pct ?? 0, eta_minutes: null, data_source: 'dxfeed', backfill_running: false,
    vog_min_bars: rules.minBars, moxy_warm_bars: WARM, window_sessions: 5, window_bars: 5 * 195,
    strikes_vog_ready: fillable.filter((x) => x.h.bars >= rules.minBars).length, strikes_moxy_warm: fillable.filter((x) => x.h.bars >= WARM).length, strikes_full_history: fillable.filter((x) => x.h.sessions >= 5).length,
    states: Object.fromEntries(STATES.map((st) => [st, count(st)])),
    last_topup_at: new Date(Math.floor(now / TOPUP_MS) * TOPUP_MS).toISOString(), next_topup_at: new Date((Math.floor(now / TOPUP_MS) + 1) * TOPUP_MS).toISOString(),
    excluded: hist.filter((x) => x.h.state !== 'COMPLETE').sort((a, b) => a.h.bars - b.h.bars).slice(0, 12).map((x) => ({ contract: label(x.o), state: x.h.state, reason: x.h.reason ?? '' })), backfill_breaker: {},
  }
}
export function safety() { const m = engine.modeView(); return { kill_switch: m.killSwitch, broker_connected: engine.venueState.ibkr === 'READY', dry_run: m.dryRun[m.environment], ready: m.platform === 'READY', environment: m.environment } }

// ── trades and receipts ───────────────────────────────────────────────────
const latest = (rs: ReceiptView[]) => { const m = new Map<string, ReceiptView>(); for (const r of rs) if (!m.has(r.receiptId) || m.get(r.receiptId)!.revision < r.revision) m.set(r.receiptId, r); return [...m.values()].sort((a, b) => b.lastExitTs - a.lastExitTs) }
export const singleReceipts = () => latest(engine.receiptsView('SINGLE'))
export function trades() {
  const closed = singleReceipts().map((r) => {
    const parts = r.contract.split(' '), strike = Number(parts[1]?.slice(0, -1)), right = parts[1]?.slice(-1) === 'C' ? 'call' : 'put'
    return { trade_id: ref(r.tradeRef), source: r.strategy === 'manual' ? 'manual_ui' : 'automation', direction: r.direction === 'CALL' ? 'bullish' : 'bearish', underlying_symbol: parts[0], strategy_name: r.strategy, scanner_name: r.strategy, environment: r.book === 'DRY' ? 'dry_run' : 'paper', session_date: sessionDate(r.lastExitTs), current_stage: 'closed', created_at: iso(r.firstEntryTs), updated_at: iso(r.lastExitTs), contract_symbol: r.contract, strike, right, quantity: r.qty, entry_price: n(r.entryVwap), exit_price: n(r.exitVwap), realized_pnl: n(r.net), is_terminal: true, is_active_position: false, signal_to_fill_ms: 38 }
  })
  const open = engine.positionsView().map((p) => { const c = parseContractId(p.contract); return { trade_id: ref(p.tradeRef), source: p.origin === 'MANUAL' ? 'manual_ui' : 'automation', direction: c.right === 'C' ? 'bullish' : 'bearish', underlying_symbol: c.symbol, strategy_name: p.strategy, scanner_name: p.strategy, environment: 'paper', session_date: sessionDate(), current_stage: 'buy_filled', created_at: iso(p.openedTs), updated_at: iso(), strike: c.strike / 1e6, right: c.right === 'C' ? 'call' : 'put', quantity: p.qty, entry_price: n(p.avgCost), exit_price: 0, realized_pnl: 0, is_terminal: false, is_active_position: true, signal_to_fill_ms: 38 } })
  const all = [...open, ...closed]
  return { trades: all, total: all.length, offset: 0, limit: 100, filters_applied: { environment: 'paper' } }
}