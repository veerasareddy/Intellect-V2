// Signal pipeline (12-signals-oss-vog). Pure evaluation functions (REQ-A-006): OSS Layer 2
// trigger, VOG and the sizer read snapshots and return values; the engine turns an APPROVED
// decision into an EntryIntent for the AccountAuthority.
import { parseContractId, type ContractId } from './contract/contractId'
import type { Book, DecisionView, GateResult, VogOutcome } from './contract/live'
import { MICRO, pxToNumber, type Money, type Px } from './contract/money'
import { roundToTick } from './contract/tick'
import { instrument } from './fixtures/instruments'
import type { ConfigAuthority } from './config'
import { ema, heikinAshi, last, moxy, moxyState, sma, type Bar } from './indicators'
import { SESSION_OPEN } from './market'

export interface VogConfig {
  minBars: number; maxLastBarAgeMin: number; freshBars: number; moxyMom: boolean; moxyAccel: boolean; moxyZero: boolean
  ema821: boolean; ema2150: boolean; softFan: boolean; haLookback: number; sma18: boolean; sma18Above: boolean
  sma18SlopeUp: boolean; overextensionPct: number; downtrendBlock: boolean; bypass: boolean; enabled: boolean
}

export interface VogCheck { id: string; label: string; status: 'PASS' | 'FAIL' | 'SKIP'; detail: string }
export interface VogDecision {
  outcome: VogOutcome; reasons: string[]; bars: number; checks: VogCheck[]
  values: { ema8: number; ema21: number; ema50: number; sma18: number; mom: number; hist: number; momBull: boolean | null; accelUp: boolean | null; aboveZero: boolean | null; ha: string }
}

export function vogConfig(cfg: ConfigAuthority, lane: string): VogConfig {
  const k = (f: string) => `lane.${lane}.vog.${f}`
  return {
    enabled: cfg.bool(k('enabled')), bypass: cfg.bool(k('bypass')), minBars: cfg.num(k('min_bars')),
    maxLastBarAgeMin: cfg.num(k('max_last_bar_age_min')), freshBars: cfg.num(k('fresh_bars')),
    moxyMom: cfg.bool(k('moxy_mom')), moxyAccel: cfg.bool(k('moxy_accel')), moxyZero: cfg.bool(k('moxy_zero')),
    ema821: cfg.bool(k('ema_8_21')), ema2150: cfg.bool(k('ema_21_50')), softFan: cfg.bool(k('soft_fan')),
    haLookback: cfg.num(k('ha_lookback')), sma18: cfg.bool(k('sma18_enabled')), sma18Above: cfg.bool(k('sma18_above')),
    sma18SlopeUp: cfg.bool(k('sma18_slope_up')), overextensionPct: cfg.num(k('overextension_pct')), downtrendBlock: cfg.bool(k('downtrend_block')),
  }
}

/** VOG on the selected strike's own bars (REQ-SIG-007). INSUFFICIENT_DATA always rejects (REQ-SIG-008). */
/** The nth value from the end of a series (1 is the last), or NaN when the series is shorter. */
const fromEnd = (xs: readonly number[], n: number): number => xs[xs.length - n] ?? Number.NaN
export function evaluateVog(bars: Bar[], c: VogConfig, nowMs: number): VogDecision {
  const empty = { ema8: NaN, ema21: NaN, ema50: NaN, sma18: NaN, mom: NaN, hist: NaN, momBull: null, accelUp: null, aboveZero: null, ha: '—' }
  if (c.bypass) return { outcome: 'BYPASSED', reasons: ['bypass_configured'], bars: bars.length, checks: [], values: empty }
  if (bars.length < c.minBars) return { outcome: 'INSUFFICIENT_DATA', reasons: [`bars:${bars.length}/${c.minBars}_required`], bars: bars.length, checks: [], values: empty }
  const lastBar = bars[bars.length - 1]!
  const ageMin = (nowMs - lastBar.t) / 60_000
  if (ageMin > c.maxLastBarAgeMin + 2) return { outcome: 'INSUFFICIENT_DATA', reasons: [`last_bar_age:${ageMin.toFixed(1)}m>${c.maxLastBarAgeMin}m`], bars: bars.length, checks: [], values: empty }
  const fresh = bars.filter((b) => b.t >= SESSION_OPEN).length
  if (fresh < c.freshBars) return { outcome: 'INSUFFICIENT_DATA', reasons: [`fresh_bars:${fresh}/${c.freshBars}`], bars: bars.length, checks: [], values: empty }
  const closes = bars.map((b) => b.c)
  const e8 = last(ema(closes, 8)), e21 = last(ema(closes, 21)), e50 = last(ema(closes, 50))
  const e21s = ema(closes, 21), e50s = ema(closes, 50)
  const s18s = sma(closes, 18), s18 = last(s18s)
  const mx = moxyState(moxy(bars))
  const ha = heikinAshi(bars).slice(-c.haLookback)
  const haBull = ha.filter((b) => b.c > b.o).length
  const failures: string[] = []
  const checks: VogCheck[] = []
  /** One condition: SKIP when the lane does not use it, otherwise PASS or FAIL with its failure code when it fails. */
  const test = (id: string, label: string, enabled: boolean, outcome: { ok: boolean; detail: string; failure: string }): void => {
    const { ok, detail, failure } = outcome
    if (!enabled) { checks.push({ id, label, status: 'SKIP', detail: 'not enabled for this lane' }); return }
    checks.push({ id, label, status: ok ? 'PASS' : 'FAIL', detail })
    if (!ok) failures.push(failure)
  }
  const px = lastBar.c
  test('moxy_available', 'Moxy data available', true, { ok: mx !== null, detail: mx ? 'computed from completed bars' : 'not enough bars', failure: 'moxy_unavailable' })
  test('moxy_mom', 'Moxy MOM = BULL', c.moxyMom && mx !== null, { ok: mx?.momBull === true, detail: mx ? `mom ${mx.mom.toFixed(3)}` : 'unavailable', failure: 'moxy_mom_not_bull' })
  test('moxy_accel', 'Moxy accelerating up', c.moxyAccel && mx !== null, { ok: mx?.accelUp === true, detail: mx ? `hist ${mx.hist.toFixed(3)}` : 'unavailable', failure: 'moxy_accel_not_up' })
  test('moxy_zero', 'Moxy above zero', c.moxyZero && mx !== null, { ok: mx?.aboveZero === true, detail: mx ? `mom ${mx.mom.toFixed(3)}` : 'unavailable', failure: 'moxy_not_above_zero' })
  test('ema_8_21', 'EMA 8 > EMA 21', c.ema821, { ok: e8 > e21, detail: `${e8.toFixed(3)} vs ${e21.toFixed(3)}`, failure: 'ema_8_vs_21_failed' })
  const s21 = fromEnd(e21s, 1) - fromEnd(e21s, 2), s50 = fromEnd(e50s, 1) - fromEnd(e50s, 2)
  const fanOk = e21 > e50 || (c.softFan && s21 > 0 && s21 > s50)
  test('ema_21_50', 'EMA 21 > EMA 50', c.ema2150, { ok: fanOk, detail: `${e21.toFixed(3)} vs ${e50.toFixed(3)}${c.softFan && e21 <= e50 && fanOk ? ' (soft fan)' : ''}`, failure: `ema_21_vs_50_failed:gap=${(e21 - e50).toFixed(3)}` })
  test('ha', 'Heikin-Ashi bars bullish', c.haLookback > 0, { ok: haBull >= c.haLookback, detail: `${haBull} of ${c.haLookback} bullish`, failure: `ha_${c.haLookback - haBull}_of_${c.haLookback}_bars_not_bullish` })
  const smaOn = c.sma18 && Number.isFinite(s18)
  test('sma18', c.sma18Above ? 'Price > SMA 18' : 'Price < SMA 18', smaOn, { ok: c.sma18Above ? px > s18 : px < s18, detail: `${px.toFixed(3)} vs ${s18.toFixed(3)}`, failure: c.sma18Above ? 'price_below_sma18' : 'price_above_sma18' })
  test('sma18_slope', 'SMA 18 rising', smaOn && c.sma18SlopeUp, { ok: s18 > fromEnd(s18s, 4), detail: `${s18.toFixed(3)} vs ${fromEnd(s18s, 4).toFixed(3)}`, failure: 'sma18_slope_not_rising' })
  test('overextension', 'Not overextended', c.overextensionPct > 0 && Number.isFinite(s18), { ok: px <= s18 * (1 + c.overextensionPct), detail: `${px.toFixed(3)} vs ${(s18 * (1 + c.overextensionPct)).toFixed(3)}`, failure: 'overextended' })
  test('downtrend', 'No downtrend', c.downtrendBlock && mx !== null, { ok: !(e50 > e21 && e21 > e8 && mx !== null && mx.mom < 0), detail: `EMA 8 ${e8.toFixed(3)}, 21 ${e21.toFixed(3)}, 50 ${e50.toFixed(3)}`, failure: 'downtrend_block' })
  const values = { ema8: e8, ema21: e21, ema50: e50, sma18: s18, mom: mx?.mom ?? NaN, hist: mx?.hist ?? NaN, momBull: mx?.momBull ?? null, accelUp: mx?.accelUp ?? null, aboveZero: mx?.aboveZero ?? null, ha: `${haBull}/${c.haLookback} bull` }
  return { outcome: failures.length ? 'NO_GO' : 'GO', reasons: failures.length ? failures : ['all_checks_passed'], bars: bars.length, checks, values }
}

/** OSS Layer 2 ema_cross on completed bars (bar-close variant). */
export function emaCross(bars: Bar[], fast: number, slow: number, above = true): boolean {
  if (bars.length < slow + 2) return false
  const closes = bars.map((b) => b.c)
  const f = ema(closes, fast), s = ema(closes, slow)
  const n = closes.length
  return above ? f[n - 2]! <= s[n - 2]! && f[n - 1]! > s[n - 1]! : f[n - 2]! >= s[n - 2]! && f[n - 1]! < s[n - 1]!
}

export interface SizeInput { levelCapital: number; allocation: number; price: Px; multiplier: number; mode: string; cap: number }
export interface SizeResult {
  /** Contracts to order. */
  qty: number
  /** Contracts that fit in the budget before rounding, for display only. */
  raw: number
  /** Whole contracts that fit without going over budget. */
  floorQty: number
  /** Level capital × allocation, in micro-units. */
  budget: Money
  /** One contract: price × multiplier, in micro-units. */
  onePx: Money
  /** qty × one contract. */
  cost: Money
  /** Budget minus cost: positive is unspent, negative is spent above the budget (rounding UP). */
  leftOver: Money
  /** Contracts before the cap was applied. */
  uncapped: number
  capped: boolean
}
/**
 * Sizer (12 §7, REQ-SIG-011): level capital × allocation ÷ (live price × multiplier), rounded, then capped.
 * Exact: every amount is an integer of micro-units (REQ-A-016), so 1,100 ÷ (0.55 × 100) is exactly 20 and
 * never 19.999… as a floating-point division can give.
 */
export function size(input: SizeInput): SizeResult {
  const { levelCapital, allocation, price, multiplier, mode, cap } = input
  const budget = Math.round(levelCapital * allocation * MICRO)
  const onePx = price * multiplier
  const floorQty = onePx > 0 ? Math.floor(budget / onePx) : 0
  const remainder = budget - floorQty * onePx
  const rounded = mode === 'DOWN' ? floorQty : mode === 'NEAREST' ? floorQty + (remainder * 2 >= onePx ? 1 : 0) : floorQty + (remainder > 0 ? 1 : 0)
  const capped = cap > 0 && rounded > cap
  const qty = capped ? cap : rounded
  return { qty, raw: onePx > 0 ? budget / onePx : 0, floorQty, budget, onePx, cost: qty * onePx, leftOver: budget - qty * onePx, uncapped: rounded, capped }
}

export interface SignalIn { scanner: string; lane: string; contract: ContractId; direction: 'CALL' | 'PUT'; trigger: string; price: Px; ts: number }

export interface DecisionCtx {
  cfg: ConfigAuthority; nowMs: number; bars: Bar[]; book: Book; levelCapital: number
  cooling: (key: string) => number // seconds remaining
  entriesBlocked: string | null; venueReady: boolean; windowOpen: boolean
}

/** Evaluate the 8 gates in order (REQ-SIG-006). */
export function decide(sig: SignalIn, ctx: DecisionCtx, id: string): { view: DecisionView; qty: number; limit: Px; vog: VogDecision | null } {
  const t0 = performance.now()
  const gates: GateResult[] = []
  const trace: Record<string, number> = {}
  let reason: string | null = null
  let vog: VogDecision | null = null
  let qty = 0
  const sym = parseContractId(sig.contract).symbol
  const inst = instrument(sym)
  const limit = roundToTick(inst, sig.price, 'down')
  const add = (gate: string, result: GateResult['result'], values: Record<string, unknown>, code?: string) => {
    gates.push({ gate, result, values })
    trace[gate] = Math.round((performance.now() - t0) * 1000)
    if (result === 'FAIL' && !reason) reason = code ?? gate.toUpperCase()
  }
  add('session_window', ctx.windowOpen ? 'PASS' : 'FAIL', { window: '09:35–15:30' }, 'TRADE_WINDOW_CLOSED')
  if (!reason) {
    const cd = ctx.cooling(`${sig.lane}|${sig.scanner}|${sym}|${sig.direction}`)
    add('signal_cooling', cd > 0 ? 'FAIL' : 'PASS', { remaining_s: cd }, 'SIGNAL_COOLING')
  }
  if (!reason) add('strategy_rules', 'PASS', { veera_rules: 'none enabled' })
  if (!reason) add('strike_selection', 'PASS', { contract: sig.contract, source: 'pre-selected by OSS' })
  if (!reason) {
    const vc = vogConfig(ctx.cfg, sig.lane)
    if (!vc.enabled) add('vog', 'SKIP', { reason: 'vog disabled for lane' })
    else {
      vog = evaluateVog(ctx.bars, vc, ctx.nowMs)
      const ok = vog.outcome === 'GO' || vog.outcome === 'BYPASSED'
      add('vog', ok ? 'PASS' : 'FAIL', { outcome: vog.outcome, reasons: vog.reasons, bars: vog.bars }, vog.outcome === 'NO_GO' ? 'VOG_NO_GO' : 'VOG_INSUFFICIENT_DATA')
    }
  }
  if (!reason) {
    const allocation = ctx.cfg.num('wealth.allocation_pct'), mode = String(ctx.cfg.get('wealth.rounding_mode')), cap = ctx.cfg.num('wealth.max_contracts_cap')
    const s = size({ levelCapital: ctx.levelCapital, allocation, price: limit, multiplier: inst.multiplier, mode, cap })
    qty = s.qty
    add('sizing', qty >= 1 ? 'PASS' : 'FAIL', {
      capital: ctx.levelCapital, allocation, budget: s.budget / MICRO, price: pxToNumber(limit), multiplier: inst.multiplier, one_contract: s.onePx / MICRO,
      raw: Number(s.raw.toFixed(2)), floor_qty: s.floorQty, rounding: mode, cap, capped: s.capped, uncapped_qty: s.uncapped, qty, cost: s.cost / MICRO, left_over: s.leftOver / MICRO,
    }, 'UNAFFORDABLE_PREMIUM')
  }
  if (!reason) {
    const maxQty = ctx.cfg.num('risk.max_qty_per_contract')
    add('risk_rails', qty <= maxQty ? 'PASS' : 'FAIL', { qty, max_qty: maxQty }, 'RISK_MAX_QTY')
  }
  if (!reason) {
    const blocked = ctx.entriesBlocked ?? (ctx.venueReady ? null : 'VENUE_NOT_READY')
    add('mode', blocked ? 'FAIL' : 'PASS', { book: ctx.book, blocked }, blocked ?? undefined)
  }
  const view: DecisionView = {
    decisionId: id, ts: ctx.nowMs, source: sig.scanner, lane: sig.lane, contract: sig.contract, direction: sig.direction,
    outcome: reason ? 'SUPPRESSED' : 'APPROVED', reasonCode: reason, vog: vog?.outcome ?? null, vogReasons: vog?.reasons ?? [],
    indicators: vog ? { ...vog.values, bars: vog.bars } : {}, gates, book: ctx.book, tradeId: null, traceUs: trace, snapshot: null, vogChecks: vog?.checks ?? [],
  }
  return { view, qty, limit, vog }
}
