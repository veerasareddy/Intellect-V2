// Signal pipeline (12-signals-oss-vog). Pure evaluation functions (REQ-A-006): OSS Layer 2
// trigger, VOG and the sizer read snapshots and return values; the engine turns an APPROVED
// decision into an EntryIntent for the AccountAuthority.
import { parseContractId, type ContractId } from '../../contract/contractId'
import type { Book, DecisionView, GateResult, VogOutcome } from '../../contract/live'
import { pxToNumber, type Px } from '../../contract/money'
import { roundToTick } from '../../contract/tick'
import { instrument } from '../fixtures/instruments'
import type { ConfigAuthority } from './config'
import { ema, heikinAshi, last, moxy, moxyState, sma, type Bar } from './indicators'
import { SESSION_OPEN } from './market'

export interface VogConfig {
  minBars: number; maxLastBarAgeMin: number; freshBars: number; moxyMom: boolean; moxyAccel: boolean; moxyZero: boolean
  ema821: boolean; ema2150: boolean; softFan: boolean; haLookback: number; sma18: boolean; sma18Above: boolean
  sma18SlopeUp: boolean; overextensionPct: number; downtrendBlock: boolean; bypass: boolean; enabled: boolean
}

export interface VogDecision {
  outcome: VogOutcome; reasons: string[]; bars: number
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
export function evaluateVog(bars: Bar[], c: VogConfig, nowMs: number): VogDecision {
  const empty = { ema8: NaN, ema21: NaN, ema50: NaN, sma18: NaN, mom: NaN, hist: NaN, momBull: null, accelUp: null, aboveZero: null, ha: '—' }
  if (c.bypass) return { outcome: 'BYPASSED', reasons: ['bypass_configured'], bars: bars.length, values: empty }
  if (bars.length < c.minBars) return { outcome: 'INSUFFICIENT_DATA', reasons: [`bars:${bars.length}/${c.minBars}_required`], bars: bars.length, values: empty }
  const lastBar = bars[bars.length - 1]!
  const ageMin = (nowMs - lastBar.t) / 60_000
  if (ageMin > c.maxLastBarAgeMin + 2) return { outcome: 'INSUFFICIENT_DATA', reasons: [`last_bar_age:${ageMin.toFixed(1)}m>${c.maxLastBarAgeMin}m`], bars: bars.length, values: empty }
  const fresh = bars.filter((b) => b.t >= SESSION_OPEN).length
  if (fresh < c.freshBars) return { outcome: 'INSUFFICIENT_DATA', reasons: [`fresh_bars:${fresh}/${c.freshBars}`], bars: bars.length, values: empty }
  const closes = bars.map((b) => b.c)
  const e8 = last(ema(closes, 8)), e21 = last(ema(closes, 21)), e50 = last(ema(closes, 50))
  const e21s = ema(closes, 21), e50s = ema(closes, 50)
  const s18s = sma(closes, 18), s18 = last(s18s)
  const mx = moxyState(moxy(bars))
  const ha = heikinAshi(bars).slice(-c.haLookback)
  const haBull = ha.filter((b) => b.c > b.o).length
  const failures: string[] = []
  if (!mx) failures.push('moxy_unavailable')
  else {
    if (c.moxyMom && !mx.momBull) failures.push('moxy_mom_not_bull')
    if (c.moxyAccel && !mx.accelUp) failures.push('moxy_accel_not_up')
    if (c.moxyZero && !mx.aboveZero) failures.push('moxy_not_above_zero')
  }
  if (c.ema821 && !(e8 > e21)) failures.push('ema_8_vs_21_failed')
  if (c.ema2150 && !(e21 > e50)) {
    const s21 = e21s[e21s.length - 1]! - e21s[e21s.length - 2]!, s50 = e50s[e50s.length - 1]! - e50s[e50s.length - 2]!
    if (!(c.softFan && s21 > 0 && s21 > s50)) failures.push(`ema_21_vs_50_failed:gap=${(e21 - e50).toFixed(3)}`)
  }
  if (c.haLookback > 0 && haBull < c.haLookback) failures.push(`ha_${c.haLookback - haBull}_of_${c.haLookback}_bars_not_bullish`)
  const px = lastBar.c
  if (c.sma18 && Number.isFinite(s18)) {
    if (c.sma18Above && px <= s18) failures.push('price_below_sma18')
    if (!c.sma18Above && px >= s18) failures.push('price_above_sma18')
    if (c.sma18SlopeUp && !(s18 > s18s[s18s.length - 4]!)) failures.push('sma18_slope_not_rising')
  }
  if (c.overextensionPct > 0 && Number.isFinite(s18) && px > s18 * (1 + c.overextensionPct)) failures.push('overextended')
  if (c.downtrendBlock && e50 > e21 && e21 > e8 && mx && mx.mom < 0) failures.push('downtrend_block')
  const values = { ema8: e8, ema21: e21, ema50: e50, sma18: s18, mom: mx?.mom ?? NaN, hist: mx?.hist ?? NaN, momBull: mx?.momBull ?? null, accelUp: mx?.accelUp ?? null, aboveZero: mx?.aboveZero ?? null, ha: `${haBull}/${c.haLookback} bull` }
  return { outcome: failures.length ? 'NO_GO' : 'GO', reasons: failures.length ? failures : ['all_checks_passed'], bars: bars.length, values }
}

/** OSS Layer 2 ema_cross on completed bars (bar-close variant). */
export function emaCross(bars: Bar[], fast: number, slow: number, above = true): boolean {
  if (bars.length < slow + 2) return false
  const closes = bars.map((b) => b.c)
  const f = ema(closes, fast), s = ema(closes, slow)
  const n = closes.length
  return above ? f[n - 2]! <= s[n - 2]! && f[n - 1]! > s[n - 1]! : f[n - 2]! >= s[n - 2]! && f[n - 1]! < s[n - 1]!
}

/** Sizer (12 §7): plan level capital × allocation ÷ (live price × multiplier). */
export function size(levelCapital: number, allocation: number, price: Px, multiplier: number, mode: string, cap: number) {
  const raw = (levelCapital * allocation) / (pxToNumber(price) * multiplier)
  let q = mode === 'DOWN' ? Math.floor(raw) : mode === 'NEAREST' ? Math.round(raw) : Math.ceil(raw)
  if (cap > 0) q = Math.min(q, cap)
  return { qty: q, raw, maxAffordable: (levelCapital * allocation) / multiplier }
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
    const s = size(ctx.levelCapital, ctx.cfg.num('wealth.allocation_pct'), limit, inst.multiplier, String(ctx.cfg.get('wealth.rounding_mode')), ctx.cfg.num('wealth.max_contracts_cap'))
    qty = s.qty
    add('sizing', qty >= 1 ? 'PASS' : 'FAIL', { capital: ctx.levelCapital, price: pxToNumber(limit), qty, raw: Number(s.raw.toFixed(2)) }, 'UNAFFORDABLE_PREMIUM')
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
    indicators: vog ? { ...vog.values, bars: vog.bars } : {}, gates, book: ctx.book, tradeId: null, traceUs: trace,
  }
  return { view, qty, limit, vog }
}
