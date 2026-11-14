// Translates V2 MockEngine state into the reply shapes the V1 UI expects. This file is the
// written-down contract between the V1 screens and the V2 engine: Phase 2 implements these
// shapes (or moves each page to the V2 contract) and deletes the mock.
import { MockEngine } from '@v2/mock/engine/engine'
import { ema, heikinAshi, moxy, moxyState, type Bar } from '@v2/mock/engine/indicators'
import { EXPIRY } from '@v2/mock/engine/market'
import { parseContractId } from '@v2/contract/contractId'
import type { OrderView, PositionView, ReceiptView, SpreadView } from '@v2/contract/live'
import { instrument } from '@v2/mock/fixtures/instruments'

const scenario = new URLSearchParams(window.location.search).get('scenario') ?? 'NORMAL_SESSION'
export const engine = new MockEngine({ scenario: scenario as 'NORMAL_SESSION' })
setInterval(() => engine.tick(500), 500)

/** Simulated exchange time → wall clock, so V1 freshness checks see live data. */
export const real = (simMs: number) => Date.now() - (engine.market.now - simMs)
export const iso = (simMs: number = engine.market.now) => new Date(real(simMs)).toISOString()
export const envelope = <T>(data: T) => ({ status: 'live', reason: null, freshness_sec: 0.4, timestamp: iso(), data })
const n = (s: string | null | undefined) => (s === null || s === undefined ? 0 : Number(s))
const SYM = ['ES', 'SPX', 'SPY', 'NQ', 'QQQ', 'IWM', 'VIX']

export function localSymbol(contract: string): string {
  const c = parseContractId(contract)
  const cls = c.symbol === 'SPX' ? 'SPXW' : c.symbol
  return `${cls.padEnd(6)}${c.expiry.slice(2)}${c.right}${String(Math.round(c.strike / 1000)).padStart(8, '0')}`
}
export const conId = (contract: string) => { let h = 0; for (const ch of contract) h = (h * 31 + ch.charCodeAt(0)) >>> 0; const id = 900_000_000 + (h % 99_999_999); conIds.set(id, contract); return id }
const ref = (tradeRef: string) => tradeRef.replace(/^T-/, 'S')
/** V1 uses numeric order ids and con_ids; these registries map them back to V2 identities. */
export const orderIds = new Map<number, string>()
export const conIds = new Map<number, string>()
export const tradeIds = new Map<string, string>()
export function orderNum(v2: string): number { let h = 7; for (const ch of v2) h = (h * 33 + ch.charCodeAt(0)) >>> 0; const id = 300_000 + (h % 600_000); orderIds.set(id, v2); return id }

// ── market ────────────────────────────────────────────────────────────────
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
    delta_target: Math.round(Math.abs(q.delta) * 100) / 100, strike: Number(strike), contract_symbol: localSymbol(q.contract), delta: q.delta,
    bid: n(q.bid), ask: n(q.ask), mid: n(q.mid), spread: +(n(q.ask) - n(q.bid)).toFixed(2), iv: q.iv / 100, gamma: q.gamma, theta: q.theta, vega: null,
    // Quiet strikes keep their last quote while the chain is LIVE; V1 reads quote age as greeks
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
const isoTs = (t: number) => new Date(real(t)).toISOString()
export const ohlc = (bs: Bar[], fmt = barTs) => bs.map((b) => ({ t: fmt(b.t), o: +b.o.toFixed(2), h: +b.h.toFixed(2), l: +b.l.toFixed(2), c: +b.c.toFixed(2) }))
const AVAILABLE = { state: 'OK', reason: 'data available', detail: '', broker: 'mock', hint: '' }
const TF_LABEL: Record<string, string> = { '1m': '1 min', '2m': '2 mins', '5m': '5 mins', '10m': '10 mins', '15m': '15 mins' }

export function bars(sym: string, tf: '1m' | '5m') {
  const b = engine.barsView(`U:${sym}`, tf).bars
  return { status: 'live', symbol: sym, timeframe: TF_LABEL[tf], closes: b.map((x) => x.c), timestamps: b.map((x) => barTs(x.t)), candles: ohlc(b), bars: b.length, availability: AVAILABLE }
}

/** /ws/bars "bars" message for the Manual Orders QuickChart. */
export function barsMessage(sym: string) {
  const b1 = engine.barsView(`U:${sym}`, '1m').bars, b5 = engine.barsView(`U:${sym}`, '5m').bars
  const live = engine.quotesView().find((q) => q.symbol === sym)
  return { type: 'bars', symbol: sym, bars_1m: ohlc(b1), bars_5m: ohlc(b5), tf_5m: '5 mins', live_price: live ? Number(live.px) : null, live_candle_5m: b5.length ? ohlc(b5.slice(-1))[0] : null }
}

/** /api/health/bars-multi for the Health page candle grid. */
export function barsMulti(sym: string, tfs: string, maxBars: number) {
  const timeframes: Record<string, { candles: ReturnType<typeof ohlc>; actual_tf: string; bars: number }> = {}
  for (const label of tfs.split(',').map((s) => s.trim()).filter(Boolean)) {
    const key = label.replace(/ mins?$/, 'm').replace(/ hours?$/, 'h')
    const b = engine.barsView(`U:${sym}`, key).bars.slice(-maxBars)
    timeframes[key] = { candles: ohlc(b), actual_tf: TF_LABEL[key] ?? label, bars: b.length }
  }
  return { status: 'live', symbol: sym, timeframes, availability: AVAILABLE }
}

const finite = (x: number) => (Number.isFinite(x) ? +x.toFixed(4) : 0)
const histColor = (h: number, prev: number | undefined) => (h >= 0 ? (prev !== undefined && h >= prev ? 'green' : 'dark_green') : (prev !== undefined && h <= prev ? 'red' : 'dark_red'))

/** Option contract for a chain strike, or null when the strike is not listed. */
export function optionContract(sym: string, strike: number, right: string): string | null {
  const id = `${sym.toUpperCase()}:${EXPIRY}:${strike}:${right.toUpperCase().startsWith('P') ? 'P' : 'C'}`
  return engine.market.quote(id) ? id : null
}

/** /api/health/option-bars-full: HA, EMA 8/21/50 on HA closes, and Moxy for one strike. */
export function optionBarsFull(sym: string, strike: number, right: string, n: number, tfSecs: number) {
  const r = right.toUpperCase().startsWith('P') ? 'P' : 'C'
  const contract = optionContract(sym, strike, r)
  const base = { symbol: sym, strike, right: r, bars: [], ha_bars: [], ema8: [], ema21: [], ema50: [], moxy: [], bar_count: 0, con_id: null, display_start_t: null, data_source: 'dxfeed', live_bid: null, live_ask: null, live_delta: null }
  if (!contract) return { ...base, status: 'not_subscribed' }
  const all = engine.barsView(contract, tfSecs === 300 ? '5m' : '2m').bars as Bar[]
  if (!all.length) return { ...base, status: 'no_bars', con_id: conId(contract) }
  const ha = heikinAshi(all), haC = ha.map((b) => b.c)
  const e8 = ema(haC, 8), e21 = ema(haC, 21), e50 = ema(haC, 50), mx = moxy(all)
  const from = Math.max(0, all.length - n)
  const cut = <T>(xs: T[]) => xs.slice(from)
  const emaOut = (xs: number[]) => cut(xs).map((x) => (Number.isFinite(x) ? +x.toFixed(4) : null))
  const q = engine.market.quote(contract)!
  return {
    ...base, status: 'ok', bars: ohlc(cut(all), isoTs), ha_bars: ohlc(cut(ha), isoTs), ema8: emaOut(e8), ema21: emaOut(e21), ema50: emaOut(e50),
    moxy: cut(mx).map((p, i) => {
      const j = from + i, prev = mx[j - 1], warm = Number.isFinite(p.hist)
      return { t: isoTs(all[j]!.t), mom: finite(p.mom), sig: finite(p.signal), hist: finite(p.hist), hist_color: histColor(finite(p.hist), prev && Number.isFinite(prev.hist) ? prev.hist : undefined), warm, mom_bull: warm && p.mom > p.signal, accel_up: warm && prev !== undefined && p.hist > prev.hist, above_zero: warm && p.mom > 0 }
    }),
    bar_count: all.length - from, con_id: conId(contract), display_start_t: isoTs(all[from]!.t), live_bid: q.bid / 1e6, live_ask: q.ask / 1e6, live_delta: +q.delta.toFixed(3),
  }
}

/** /api/options/chain-moxy-states/{sym}: last Moxy state per chain strike (2m bars). */
export function chainMoxyStates(sym: string) {
  const ch = engine.chainView(sym)
  const states: Record<string, { mom_bull: boolean; accel_up: boolean; above_zero: boolean; warm: boolean }> = {}
  for (const row of ch?.rows ?? []) for (const q of [row.call, row.put]) {
    const st = moxyState(moxy(engine.barsView(q.contract, '2m').bars as Bar[]).slice(-3))
    states[`${Number(row.strike)}:${parseContractId(q.contract).right}`] = { mom_bull: Boolean(st?.momBull), accel_up: Boolean(st?.accelUp), above_zero: Boolean(st?.aboveZero), warm: st !== null }
  }
  return { status: 'ok', symbol: sym, states }
}

/** /api/health/option-readiness: bar depth per chain strike. */
export function optionReadiness(sym: string) {
  const ch = engine.chainView(sym)
  const counts = (ch?.rows ?? []).flatMap((r) => [r.call, r.put]).map((q) => engine.market.quote(q.contract)?.bars['2m'].bars.length ?? 0)
  const VOG = 200, WARM = 50, FULL = 2000
  const total = counts.length, ready = counts.filter((c) => c >= VOG).length
  return {
    symbol: sym, ready: total > 0 && ready / total >= 0.8, strikes_total: total, strikes_ready: ready, strikes_warming: counts.filter((c) => c > 0 && c < VOG).length, strikes_empty: counts.filter((c) => c === 0).length,
    pct_ready: total ? +((ready / total) * 100).toFixed(1) : 0, eta_minutes: null, data_source: 'dxfeed', backfill_running: false,
    vog_min_bars: VOG, moxy_warm_bars: WARM, full_history_bars: FULL, strikes_vog_ready: ready, strikes_moxy_warm: counts.filter((c) => c >= WARM).length, backfill_breaker: {},
  }
}

export function moxyBars(sym: string, tf: string) {
  const b = engine.barsView(`U:${sym}`, tf.startsWith('5') ? '5m' : '2m').bars as Bar[]
  const m = moxy(b)
  return {
    symbol: sym, timeframe: tf, bars: m.slice(-200).map((p, i, arr) => {
      const bar = b[b.length - arr.length + i]!
      const prev = arr[i - 1]
      const st = moxyState(arr.slice(0, i + 1))
      return {
        timestamp: new Date(real(bar.t)).toISOString(), momentum_value: p.mom, signal_value: p.signal, hist_value: p.hist,
        mom_state: st?.momBull ? 'BULL' : 'BEAR', accel_state: st?.accelUp ? 'UP' : 'DOWN', zero_state: st?.aboveZero ? 'ABOVE' : 'BELOW',
        hist_color: p.hist >= 0 ? (prev && p.hist >= prev.hist ? 'green' : 'dark_green') : (prev && p.hist <= prev.hist ? 'red' : 'dark_red'),
        is_warm: Number.isFinite(p.mom), bull_cross: Boolean(prev && prev.mom <= prev.signal && p.mom > p.signal), bear_cross: Boolean(prev && prev.mom >= prev.signal && p.mom < p.signal),
      }
    }),
  }
}

// ── orders and positions ──────────────────────────────────────────────────
function openOrder(o: OrderView, i: number) {
  const c = o.contract ? parseContractId(o.contract) : null
  return {
    order_id: orderNum(o.orderId), action: o.side, symbol: c?.symbol ?? '', local_symbol: o.contract ? localSymbol(o.contract) : '', underlying: c?.symbol ?? '',
    right: c?.right ?? '', strike: c ? c.strike / 1e6 : 0, expiry: c?.expiry ?? '', qty: o.qty, filled_qty: o.filledQty, lmt_price: n(o.limitPx), order_type: o.type,
    status: o.state === 'PARTIAL' ? 'PartiallyFilled' : o.state === 'ACKED' ? 'Resting' : o.state, parent_id: 0, trade_id: ref(o.tradeRef), entry_price: n(o.entryPx),
    current_price: n(o.bid), bid: n(o.bid), ask: n(o.ask), con_id: o.contract ? conId(o.contract) : 0, error_msg: '', quote_age: 0, crossed_duration: 0,
    raw_status: o.state === 'ACKED' ? 'Submitted' : o.state, target_price: o.role === 'PROTECT' ? n(o.limitPx) : 0, target_percent: 0.25, session_trade_num: i + 1, broker: o.venue,
  }
}
function position(p: PositionView, i: number) {
  const c = parseContractId(p.contract), mult = instrument(c.symbol).multiplier
  const entry = n(p.avgCost), bid = n(p.bid), ask = n(p.ask)
  return {
    position_id: `pos_${conId(p.contract)}`, trade_id: (tradeIds.set(ref(p.tradeRef), p.tradeId), ref(p.tradeRef)), broker_position_key: String(conId(p.contract)), con_id: String(conId(p.contract)), underlying: c.symbol,
    contract_symbol: localSymbol(p.contract), asset_type: 'OPTION', option_right: c.right, strike: c.strike / 1e6, expiry: c.expiry, multiplier: mult,
    raw_broker_quantity: p.qty, quantity: p.qty, quantity_abs: p.qty, side: 'LONG', entry_price: entry, mark_price: bid, bid, ask, mid: +((bid + ask) / 2).toFixed(2),
    unrealized_pnl_dollars: n(p.pnl), unrealized_pnl_percent: +p.pnlPct.toFixed(2), exit_action: 'SELL', can_limit_exit: true, can_market_exit: true,
    target_price: n(p.protection.targetPx), target_percent: p.protection.targetPx ? (n(p.protection.targetPx) - entry) / entry : 0, stop_price: p.shield ? n(p.shield.hardStopPx) : null,
    target_enabled: Boolean(p.protection.targetPx), stop_enabled: Boolean(p.shield), stop_stage: 0, exit_order_price: n(p.protection.targetPx),
    has_working_exit_order: p.protection.working > 0, working_exit_order_ids: [], working_sell_qty: p.protection.working, uncovered_qty: Math.max(0, p.protection.required - p.protection.working),
    status: 'OPEN', data_source: 'mock', as_of: iso(), invariants_passed: true, session_trade_num: i + 1, management_policy: p.policy, broker: p.venue,
  }
}
function positionRaw(p: PositionView, i: number) {
  const c = parseContractId(p.contract), mult = instrument(c.symbol).multiplier
  const entry = n(p.avgCost), bid = n(p.bid)
  return {
    symbol: c.symbol, local_symbol: localSymbol(p.contract), right: c.right, strike: c.strike / 1e6, expiry: c.expiry, trading_class: c.symbol === 'SPX' ? 'SPXW' : c.symbol, sec_type: 'OPT',
    con_id: conId(p.contract), raw_broker_quantity: p.qty, quantity: p.qty, quantity_abs: p.qty, direction: 'LONG', side: 'LONG', policy_violation: null, status: 'OPEN', close_action: 'SELL',
    avg_cost: entry * mult, entry_per_contract: entry, multiplier: mult, bid, ask: n(p.ask), last: bid, current_price: bid, pnl_per_contract: +(bid - entry).toFixed(2),
    pnl_pct: +p.pnlPct.toFixed(2), pnl_total: n(p.pnl), market_value: bid * p.qty * mult, unrealized_pnl: n(p.pnl), target_price: n(p.protection.targetPx), target_percent: 0.25, profit_pct: 0.25,
    target_missing_reason: '', exit_order_price: n(p.protection.targetPx), exit_order_deviation_reason: p.protection.working ? '' : 'MISSING_EXIT_ORDER', target_order_id: 0,
    has_working_exit_order: p.protection.working > 0, total_filled: p.qty, profit_locked: 0, buy_order_qty: 0, trade_id: ref(p.tradeRef), strategy_name: p.strategy, fill_time: real(p.openedTs) / 1000,
    updated_at: iso(), quote_ts: Date.now() / 1000, mid: bid, spread: +(n(p.ask) - bid).toFixed(2), price_source: 'bid', delta: null, quote_age_sec: p.quoteAgeMs / 1000, underlying_price: null,
    pnl_basis: 'bid', unrealized_pnl_bid: n(p.pnl), session_trade_num: i + 1, broker: p.venue,
  }
}
const system = () => { const m = engine.modeView(); return { running: true, pid: 4242, broker_connected: engine.venueState.ibkr === 'READY', shutdown: false, environment: m.environment, dry_run: m.dryRun[m.environment], controls: { start: false, stop: false, restart: false } } }

export function ordersStatus() {
  const orders = engine.ordersView(), pos = engine.positionsView().filter((p) => p.book !== 'DRY')
  const fills = engine.journal.records.filter((r) => r.type === 'ExecutionConfirmed').slice(-20).reverse()
  return envelope({
    open_orders: orders.map(openOrder), positions: pos.map(position), positions_raw: pos.map(positionRaw),
    recent_fills: fills.map((r) => ({ symbol: String(r.payload.contract ?? '').split(':')[0], side: r.payload.side === 'BUY' ? 'BOT' : 'SLD', qty: r.payload.qty, fill_price: Number(r.payload.px) / 1e6, exec_id: String(r.payload.exec), order_id: 0, order_ref: String(r.correlation ?? ''), account: 'DU1234567', time: iso(r.ts), ts: iso(r.ts), con_id: 0, conId: 0, cumulative_filled: r.payload.qty, cumulative_remaining: 0, commission: null, multiplier: '100' })),
    open_order_count: orders.length, position_count: pos.length, recent_events: [], event_sequence: engine.journal.records.length, stream_sequence: engine.journal.records.length,
    invariant_failures: [], all_invariants_passed: true, system: system(),
  })
}

export function brokerStatus() {
  return {
    brokers: engine.venuesView().map((v) => ({ name: v.venue, connected: v.state === 'READY', simulated: true, buying_power: n(v.accounts[0]?.buyingPower), net_liquidation: n(v.accounts[0]?.netLiq), currency: 'USD', account_id: v.accounts[0]?.account ?? '', environment: 'paper', state: v.state === 'READY' ? 'connected' : v.state === 'NOT_LINKED' ? 'not_configured' : 'disconnected', detail: v.state === 'NOT_LINKED' ? 'Not linked' : '' })),
    config: { data_broker: 'tastytrade', execution_broker: 'ibkr', same_broker: false, environment: 'paper' },
  }
}
export function allPositions() {
  return { positions: engine.positionsView().map((p, i) => { const c = parseContractId(p.contract); return { broker: p.venue, trade_id: ref(p.tradeRef), session_trade_num: i + 1, symbol: c.symbol, strike: c.strike / 1e6, right: c.right, expiry: c.expiry, quantity: p.qty, avg_cost: n(p.avgCost), market_price: n(p.bid), unrealized_pnl: n(p.pnl), currency: 'USD', account_id: p.account, con_id: conId(p.contract) } }), brokers: ['ibkr', 'tastytrade', 'sim'] }
}
export function allOrders() {
  return { orders: engine.ordersView().map((o) => { const c = o.contract ? parseContractId(o.contract) : null; return { broker: o.venue, order_id: String(orderNum(o.orderId)), symbol: c?.symbol ?? '', strike: c ? c.strike / 1e6 : 0, right: c?.right ?? '', expiry: c?.expiry ?? '', side: o.side, quantity: o.qty, price: n(o.limitPx), status: o.state, filled_qty: o.filledQty } }), brokers: ['ibkr', 'tastytrade', 'sim'] }
}
export function safety() { const m = engine.modeView(); return { kill_switch: m.killSwitch, broker_connected: engine.venueState.ibkr === 'READY', dry_run: m.dryRun[m.environment], ready: m.platform === 'READY', environment: m.environment } }

// ── trades and receipts ───────────────────────────────────────────────────
const latest = (rs: ReceiptView[]) => { const m = new Map<string, ReceiptView>(); for (const r of rs) if (!m.has(r.receiptId) || m.get(r.receiptId)!.revision < r.revision) m.set(r.receiptId, r); return [...m.values()].sort((a, b) => b.lastExitTs - a.lastExitTs) }
export const singleReceipts = () => latest(engine.receiptsView('SINGLE'))
export function trades() {
  const closed = singleReceipts().map((r) => {
    const parts = r.contract.split(' '), strike = Number(parts[1]?.slice(0, -1)), right = parts[1]?.slice(-1) === 'C' ? 'call' : 'put'
    return { trade_id: ref(r.tradeRef), source: r.strategy === 'manual' ? 'manual_ui' : 'automation', direction: r.direction === 'CALL' ? 'bullish' : 'bearish', underlying_symbol: parts[0], strategy_name: r.strategy, scanner_name: r.strategy, environment: r.book === 'DRY' ? 'dry_run' : 'paper', session_date: iso(r.lastExitTs).slice(0, 10), current_stage: 'closed', created_at: iso(r.firstEntryTs), updated_at: iso(r.lastExitTs), contract_symbol: r.contract, strike, right, quantity: r.qty, entry_price: n(r.entryVwap), exit_price: n(r.exitVwap), realized_pnl: n(r.net), is_terminal: true, is_active_position: false, signal_to_fill_ms: 38 }
  })
  const open = engine.positionsView().map((p) => { const c = parseContractId(p.contract); return { trade_id: ref(p.tradeRef), source: p.origin === 'MANUAL' ? 'manual_ui' : 'automation', direction: c.right === 'C' ? 'bullish' : 'bearish', underlying_symbol: c.symbol, strategy_name: p.strategy, scanner_name: p.strategy, environment: 'paper', session_date: iso().slice(0, 10), current_stage: 'buy_filled', created_at: iso(p.openedTs), updated_at: iso(), contract_symbol: localSymbol(p.contract), strike: c.strike / 1e6, right: c.right === 'C' ? 'call' : 'put', quantity: p.qty, entry_price: n(p.avgCost), exit_price: 0, realized_pnl: 0, is_terminal: false, is_active_position: true, signal_to_fill_ms: 38 } })
  const all = [...open, ...closed]
  return { trades: all, total: all.length, offset: 0, limit: 100, filters_applied: { environment: 'paper' } }
}
export function tradeCenter() {
  return { status: 'live', generated_at: iso(), data_source: 'mock', data: { candidates: [], story: null, resolver: null, active_trades: engine.positionsView().map((p, i) => { const c = parseContractId(p.contract); return { trade_id: ref(p.tradeRef), session_trade_num: i + 1, candidate_ref: null, underlying_symbol: c.symbol, direction: c.right === 'C' ? 'bullish' : 'bearish', entry_price: n(p.avgCost), current_price: n(p.bid), unrealized_pnl: n(p.pnl), unrealized_pnl_pct: p.pnlPct, stop_price: p.shield ? n(p.shield.hardStopPx) : null, target_price: n(p.protection.targetPx), risk_remaining_dollars: null, risk_remaining_pct: null, elapsed_seconds: Math.round((engine.market.now - p.openedTs) / 1000), next_event: p.protection.working ? 'Target sell active' : 'Protection pending', current_stage: 'buy_filled', environment: 'paper', strategy_name: p.strategy, option_symbol: localSymbol(p.contract), stop_available: Boolean(p.shield), target_available: true } }) } }
}

// ── spreads ───────────────────────────────────────────────────────────────
export function spreadPositions() {
  const ps = engine.spreadsView().filter((s) => s.state === 'OPEN' || s.state === 'EXITING')
  return { positions: ps.map(spreadRow), count: ps.length }
}
export function spreadWorking() {
  const ps = engine.spreadsView().filter((s) => s.working)
  return { orders: ps.map((s) => ({ ...spreadRow(s), order_id: s.working!.orderId, order_status: s.working!.state, limit_price: n(s.working!.net) })), count: ps.length }
}
function spreadRow(s: SpreadView) {
  const sym = s.legs[0]!.contract.split(':')[0]!, mult = instrument(sym).multiplier
  return {
    trade_id: s.tradeId, strategy_type: s.structure === 'IRON_CONDOR' ? 'iron_condor' : s.structure === 'STRADDLE' ? 'straddle' : s.structure === 'STRANGLE' ? 'strangle' : 'credit_spread', symbol: sym, direction: s.structure === 'IRON_CONDOR' ? 'BOTH' : s.legs[0]!.contract.endsWith('P') ? 'PUT' : 'CALL', environment: 'paper', status: s.state === 'OPEN' ? 'filled' : s.state === 'EXITING' ? 'closing' : s.state === 'ENTRY_WORKING' ? 'pending_fill' : s.state.toLowerCase(), current_value: n(s.netNow), pnl_dollars: n(s.pnl), pnl_percent: s.pctOfMax, shield_warnings: [], execution_type: 'manual', execution_broker: s.venue,
    legs_json: JSON.stringify(s.legs.map((l) => ({ strike: parseContractId(l.contract).strike / 1e6, right: parseContractId(l.contract).right, action: l.side, con_id: conId(l.contract) }))),
    legs: s.legs.map((l) => ({ strike: parseContractId(l.contract).strike / 1e6, right: parseContractId(l.contract).right, action: l.side, quantity: l.qty, fill_price: n(l.fillPx), bid: n(l.bid), ask: n(l.ask), pnl: n(l.pnl) })),
    net_price: n(s.netEntry), current_price: n(s.netNow), unrealized_pnl: n(s.pnl), max_loss: n(s.maxLoss), max_profit: n(s.netEntry) * s.qty * mult, quantity: s.qty, multiplier: mult,
    take_profit_pct: s.exits.takeProfitPct, stop_loss_pct: s.exits.stopLossPct, created_at: iso(s.openedTs), open_fill_time: iso(s.openedTs), open_fill_price: -n(s.netEntry), management_policy: 'SYSTEM_MANAGED', strategy_name: 'manual_spread', wealth_plan: s.wealthPlan,
  }
}
export function spreadHistory() {
  const rs = latest(engine.receiptsView('SPREAD'))
  return { trades: rs.map((r) => ({ trade_id: r.tradeRef, strategy_type: r.contract.toLowerCase().replace(/ /g, '_'), symbol: r.contract.split(' ').pop(), direction: 'PUT', environment: 'paper', status: 'closed', execution_broker: r.venue, legs_json: '[]', net_price: n(r.entryVwap), max_loss: 0, max_profit: 0, width_strikes: null, quantity: r.qty, multiplier: 100, open_order_id: '', open_fill_time: iso(r.firstEntryTs), open_fill_price: -n(r.entryVwap), close_order_id: '', close_fill_time: iso(r.lastExitTs), close_price: n(r.exitVwap), realized_pnl: n(r.net), exit_reason: r.exitReason.toLowerCase(), take_profit_pct: 50, stop_loss_pct: 100, template_id: null, delta_target: null, delta_actual: null, vix_at_entry: null, underlying_at_entry: null, underlying_at_close: null, created_at: iso(r.firstEntryTs), updated_at: iso(r.lastExitTs), reconciled: 1, reconcile_note: null, strategy_name: r.strategy, close_order_price: n(r.exitVwap), execution_type: 'combo', scanner_signal_id: '', management_policy: 'SYSTEM_MANAGED', wealth_plan: r.wealthPlan })), count: rs.length }
}

// ── wealth ────────────────────────────────────────────────────────────────
export function wealthFull(model?: string | null) {
  const v = engine.wealth.view(model ?? engine.wealth.active)
  const row = v.ladder[v.week - 1]!
  const pnl = v.journal.filter((j) => j.kind === 'TRADE_PNL')
  const rows = v.ladder.map((r) => ({ week: r.week, start_capital: r.start, trade_start: r.tradeStart, t1: r.t1, t2: r.t2, t3: r.t3, held_pct: parseFloat(r.heldPct) / 100 || 0, held_amt: r.heldAmt, profit: r.profit, end_week: r.endWeek, withdraw_pct: 0.74, withdraw_amt: r.withdraw, roll: r.roll, cum_withdraw: r.cumWithdraw, total: r.total, phase: r.phase, trade_cap: r.tradeStart, notes: r.notes }))
  const sizing = Number(v.sizing)
  return {
    status: 'live', reason: null, freshness_sec: 0.4, stale_after_sec: 30, offline_after_sec: 120, timestamp: iso(), mode: 'paper', source: 'mock', degraded_reason: null,
    data: {
      source: 'mock', system: system(),
      wealth: { generated_at: iso(), seq: engine.journal.records.length, model_name: v.plan, current_week: v.week, current_capital: sizing, trade_cap: sizing, phase: row.phase, trades_this_week: new Set(pnl.map((j) => j.ref)).size, week_realized_pnl: pnl.reduce((s, j) => s + Number(j.amount), 0), week_target: row.profit, trade_start: row.tradeStart, t1: row.t1, t2: row.t2, t3: row.t3, start_capital: row.start, held_amt: row.heldAmt, cum_withdraw: v.week > 1 ? v.ladder[v.week - 2]!.cumWithdraw : 0, total: row.total, progress_pct: ((sizing - row.tradeStart) / (row.t3 - row.tradeStart)) * 100, status: 'active', sizing_credit: Number(v.credit) },
      plan: { model_name: v.plan, row_count: rows.length, current_row: rows[v.week - 1], rows },
    },
  }
}
export function wealthModels() {
  return { active_model: engine.wealth.active, models: Object.keys(engine.wealth.ladders).map((p) => ({ name: p, starting_capital: engine.wealth.ladders[p]![0]!.start, profit_model_pct: 0.86, is_active: p === engine.wealth.active })) }
}

// ── analytics (Review page) ───────────────────────────────────────────────
type Range = 'today' | '7d' | '30d' | 'all'
const exitType = (reason: string) => {
  const r = reason.toUpperCase()
  if (r.includes('TARGET') || r.includes('PROFIT')) return 'Target'
  if (r.includes('STOP')) return 'Stop Loss'
  if (r.includes('OWNER') || r.includes('MANUAL') || r.includes('FLATTEN')) return 'Manual Exit'
  if (r.includes('EOD')) return 'EOD'
  return 'Other'
}
const etHour = (ms: number) => Number(new Intl.DateTimeFormat('en-US', { hour: 'numeric', hour12: false, timeZone: 'America/New_York' }).format(ms)) % 24
function bucketRows(rows: { key: string; pnl: number }[], order: string[]) {
  return order.map((bucket) => {
    const rs = rows.filter((r) => r.key === bucket)
    const wins = rs.filter((r) => r.pnl > 0).length
    return { bucket, trades: rs.length, wins, win_rate: rs.length ? +((wins / rs.length) * 100).toFixed(1) : 0, avg_pnl: rs.length ? +(rs.reduce((s, r) => s + r.pnl, 0) / rs.length).toFixed(2) : 0, sufficient: rs.length >= 5 }
  }).filter((b) => b.trades > 0)
}
const vixBucket = (v: number | null) => (v === null ? null : v < 15 ? 'VIX < 15' : v < 20 ? 'VIX 15–20' : v < 25 ? 'VIX 20–25' : 'VIX 25+')

/** /api/views/review: real-money single-leg receipts, grouped for the Analytics page. */
export function review(range: Range) {
  const day = 86_400_000, span = range === 'today' ? day : range === '7d' ? 7 * day : range === '30d' ? 30 * day : Infinity
  const rs = singleReceipts().filter((r) => r.book !== 'DRY' && Date.now() - real(r.lastExitTs) <= span)
  const trade_learning = rs.map((r) => {
    const parts = r.contract.split(' '), pnl = n(r.net)
    return {
      trade_id: ref(r.tradeRef), session_trade_num: r.seq, strategy_name: r.strategy, direction: r.direction, underlying_symbol: parts[0], contract: r.contract, contracts: r.qty,
      entry_price: n(r.entryVwap), exit_price: n(r.exitVwap), realized_pnl: pnl, realized_pnl_pct: +r.returnPct.toFixed(2), close_reason: r.exitReason.toLowerCase(), exit_type: exitType(r.exitReason),
      hold_seconds: r.holdS, entry_time: iso(r.firstEntryTs), environment: 'paper', vix_at_entry: r.vixAtEntry, hour_et: etHour(real(r.firstEntryTs)), broker: r.venue,
    }
  })
  const byStrat = new Map<string, typeof trade_learning>()
  for (const t of trade_learning) byStrat.set(t.strategy_name, [...(byStrat.get(t.strategy_name) ?? []), t])
  const strategy_performance = [...byStrat.entries()].map(([strategy_name, ts]) => {
    const w = ts.filter((t) => t.realized_pnl > 0), l = ts.filter((t) => t.realized_pnl < 0)
    const gw = w.reduce((s, t) => s + t.realized_pnl, 0), gl = Math.abs(l.reduce((s, t) => s + t.realized_pnl, 0)), total = gw - gl
    return { strategy_name, closed_trades: ts.length, wins: w.length, losses: l.length, win_rate: +((w.length / ts.length) * 100).toFixed(1), avg_pnl: +(total / ts.length).toFixed(2), avg_winner: w.length ? +(gw / w.length).toFixed(2) : 0, avg_loser: l.length ? +(-gl / l.length).toFixed(2) : 0, profit_factor: gl > 0 ? +(gw / gl).toFixed(2) : null, total_realized_pnl: +total.toFixed(2), sufficient_sample: ts.length >= 5 }
  }).sort((a, b) => b.total_realized_pnl - a.total_realized_pnl)

  const w = wealthFull().data, wl = w.wealth, plan = w.plan.rows
  const seed = plan[0]?.start_capital ?? wl.start_capital
  const realized = trade_learning.reduce((s, t) => s + t.realized_pnl, 0)
  let run = 0, peak = 0, dd = 0
  for (const t of [...trade_learning].reverse()) { run += t.realized_pnl; peak = Math.max(peak, run); dd = Math.min(dd, run - peak) }
  const book = wl.current_capital - wl.sizing_credit
  const wealth_context = {
    seed, net_liq: book, week: wl.current_week, phase: wl.phase, trade_start: wl.trade_start, week_target: wl.week_target, t1: wl.t1, t2: wl.t2, t3: wl.t3,
    goal_capital: wl.t3, goal_pct: wl.t3 > seed ? Math.max(0, Math.min(100, ((book - seed) / (wl.t3 - seed)) * 100)) : 0, withdrawn: wl.cum_withdraw, realized_total: realized, week_realized: wl.week_realized_pnl,
    capital_efficiency: seed ? ((book - seed) / seed) * 100 : 0, drawdown_from_peak: dd, equity_peak: seed + peak, week_progress_pct: wl.week_target ? (wl.week_realized_pnl / wl.week_target) * 100 : 0, reconcile_drift: 0,
  }
  const hours = trade_learning.map((t) => ({ key: `${String(t.hour_et).padStart(2, '0')}:00`, pnl: t.realized_pnl }))
  const vix = trade_learning.map((t) => ({ key: vixBucket(t.vix_at_entry) ?? '', pnl: t.realized_pnl }))
  const by_hour = bucketRows(hours, [...new Set(hours.map((h) => h.key))].sort())
  const by_vix = bucketRows(vix, ['VIX < 15', 'VIX 15–20', 'VIX 20–25', 'VIX 25+'])
  return {
    status: 'live', generated_at: iso(), data_source: 'mock',
    data: { account: { wealth_model: wl.model_name, wealth_seed: seed, wealth_week: wl.current_week, wealth_phase: wl.phase }, wealth_context, strategy_performance, trade_learning, attribution_breakdown: { by_vix, by_hour, has_data: trade_learning.length > 0, trades_with_attribution: trade_learning.length } },
  }
}
