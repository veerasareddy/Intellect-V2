// Mock MarketHub (REQ-A-003): the only writer of quotes, chains, bars and feed quality in the
// mock. Deterministic given the seed (REQ-MOCK-003). Option prices are Black–Scholes on a
// synthetic underlying path, rounded onto the registry tick grid.
import { contractFor, parseContractId, type ContractId, type Right } from './contract/contractId'
import type { Instrument } from './contract/instrument'
import { fmtPx, toPx, type Px } from './contract/money'
import { roundToTick, tickFor } from './contract/tick'
import { TRADEABLE, INSTRUMENTS } from './fixtures/instruments'
import { BarBuilder, TIMEFRAMES, simVolumePerSecond, type Tf } from './bars'
import { blackScholes } from './bs'
import type { Bar } from './indicators'
import { Rng, hash32 } from './rng'

export const EXPIRY = '20261112'
const DAY_MS = 86_400_000
/** Thursday 2026-11-12, 09:30 ET = 14:30 UTC (EST). */
export const SESSION_OPEN = Date.UTC(2026, 10, 12, 14, 30)
export const SESSION_CLOSE = Date.UTC(2026, 10, 12, 21, 0)
/** Where the retention window of five sessions begins: the open of the oldest session kept (REQ-MD-007). */
export const RETENTION_START = Date.UTC(2026, 10, 6, 14, 30)
const PRIOR_SESSIONS = [Date.UTC(2026, 10, 6, 14, 30), Date.UTC(2026, 10, 9, 14, 30), Date.UTC(2026, 10, 10, 14, 30), Date.UTC(2026, 10, 11, 14, 30)]

/** The open of each of the five sessions the simulator holds history for, oldest first; the last is today (REQ-MD-007). A session runs 390 minutes. */
export const SESSION_OPENS: readonly number[] = [...PRIOR_SESSIONS, SESSION_OPEN]
export const SESSION_MINUTES = 390
interface Spec { start: number; vol: number; uTick: number; strikes: number }
const SPEC: Record<string, Spec> = {
  SPX: { start: 5912.4, vol: 0.14, uTick: 0.01, strikes: 20 },
  SPY: { start: 589.85, vol: 0.14, uTick: 0.01, strikes: 20 },
  ES: { start: 5931.25, vol: 0.14, uTick: 0.25, strikes: 20 },
  NQ: { start: 20812.5, vol: 0.18, uTick: 0.25, strikes: 20 },
  QQQ: { start: 507.62, vol: 0.18, uTick: 0.01, strikes: 20 },
  IWM: { start: 227.94, vol: 0.2, uTick: 0.01, strikes: 20 },
  VIX: { start: 14.82, vol: 0.9, uTick: 0.01, strikes: 0 },
}

export interface OptState {
  contract: ContractId; symbol: string; strike: number; right: Right
  bid: Px; ask: Px; mid: Px; delta: number; gamma: number; theta: number; iv: number
  lastChange: number; quiet: number; skip: number
  bars: Record<Tf, BarBuilder>; historyBars: number
  /** When the exchange listed the strike: the start of the retention window, or later for a strike listed late. */
  listedAt: number
}

export interface UnderlyingState {
  inst: Instrument; px: number; open: number; prevClose: number; lastTs: number; quality: 'LIVE' | 'STALE' | 'DOWN' | 'WARMING' | 'RECOVERING'
  drift: number; spark: number[]; strikes: number[]; atm: number; opts: Map<ContractId, OptState>
  minuteHist: { t: number; px: number }[]; ubars: Record<string, BarBuilder>; frozen: boolean
  glide: { from: number; to: number; t0: number; t1: number } | null
}

export class MarketSim {
  readonly u = new Map<string, UnderlyingState>()
  private rng: Rng
  now: number

  constructor(readonly seed: number, startMs: number, private trend: Record<string, number> = {}) {
    this.rng = new Rng(seed)
    this.now = startMs
    for (const sym of Object.keys(SPEC)) this.initUnderlying(sym)
  }

  private initUnderlying(sym: string) {
    const spec = SPEC[sym]!, inst = INSTRUMENTS[sym]!
    const r = new Rng(hash32(`${this.seed}:${sym}:path`))
    // Minute path over 4 prior RTH sessions and today's open → now; scaled to end at start px.
    const ts: number[] = []
    for (const s of PRIOR_SESSIONS) for (let m = 0; m < 390; m++) ts.push(s + m * 60_000)
    for (let t = SESSION_OPEN; t <= this.now; t += 60_000) ts.push(t)
    const sig = spec.vol / Math.sqrt(252 * 390)
    const todayTrend = this.trend[sym] ?? 0
    const raw: number[] = [1]
    for (let i = 1; i < ts.length; i++) {
      const today = ts[i]! >= SESSION_OPEN
      const minsToNow = (this.now - ts[i]!) / 60_000
      const push = today && minsToNow < 60 ? todayTrend * sig : 0
      raw.push(raw[i - 1]! * Math.exp(sig * r.normal() + push))
    }
    const k = spec.start / raw[raw.length - 1]!
    const hist = ts.map((t, i) => ({ t, px: raw[i]! * k }))
    const todayOpen = hist.find((h) => h.t === SESSION_OPEN)?.px ?? spec.start
    const prevClose = hist.filter((h) => h.t < SESSION_OPEN).pop()?.px ?? spec.start
    const ubars: Record<string, BarBuilder> = {}
    for (const [name, secs] of [['1m', 60], ['2m', 120], ['5m', 300], ['10m', 600], ['15m', 900]] as const) {
      const b = new BarBuilder(secs, 3000)
      b.seed(bucket(hist, secs, 'vendor_hist'))
      ubars[name] = b
    }
    const step = Number(fmtPx(inst.strikeStep, 6))
    const atm = Math.round(spec.start / step) * step
    const strikes = spec.strikes ? Array.from({ length: spec.strikes * 2 + 1 }, (_, i) => atm + (i - spec.strikes) * step) : []
    const st: UnderlyingState = {
      inst, px: spec.start, open: todayOpen, prevClose, lastTs: this.now, quality: 'LIVE', drift: 0,
      spark: hist.slice(-60).map((h) => h.px), strikes, atm, opts: new Map(), minuteHist: hist, ubars, frozen: false, glide: null,
    }
    this.u.set(sym, st)
    if (inst.tradeable) for (const k2 of strikes) for (const right of ['C', 'P'] as const) this.initOption(st, k2, right)
  }

  private initOption(st: UnderlyingState, strike: number, right: Right) {
    const contract = contractFor(st.inst, EXPIRY, toPx(strike), right)
    const spec = SPEC[st.inst.symbol]!
    const bars = { '2m': new BarBuilder(120), '5m': new BarBuilder(300), '15m': new BarBuilder(900) } as Record<Tf, BarBuilder>
    const offset = Math.round(Math.abs(strike - st.atm) / Number(fmtPx(st.inst.strikeStep, 6)))
    // Far strikes were "listed late": only ~142 2m bars of history (VOG INSUFFICIENT_DATA case).
    const source = offset > 14 ? st.minuteHist.slice(-284) : st.minuteHist
    const hist = source.map((h) => ({ t: h.t, px: this.optPrice(st.inst, h.px, strike, right, h.t, spec.vol) }))
    for (const tf of Object.keys(bars) as Tf[]) bars[tf].seed(bucket(hist, TIMEFRAMES[tf], 'vendor_hist'))
    const o: OptState = {
      contract, symbol: st.inst.symbol, strike, right, bid: 0, ask: 0, mid: 0, delta: 0, gamma: 0, theta: 0, iv: spec.vol,
      lastChange: this.now, quiet: hash32(contract) % 5 === 0 ? 4 : 1, skip: 0, bars, historyBars: bars['2m'].bars.length, listedAt: offset > 14 ? (source[0]?.t ?? RETENTION_START) : RETENTION_START,
    }
    st.opts.set(contract, o)
    this.priceOption(st, o)
  }

  private skewVol(inst: Instrument, spot: number, strike: number, base: number) {
    const m = (strike - spot) / spot
    return Math.max(0.05, base * (1 - 2.2 * m + 9 * m * m)) * (inst.type === 'future' ? 1.02 : 1)
  }

  private optPrice(inst: Instrument, spot: number, strike: number, right: Right, t: number, vol: number): number {
    const expiryMs = SESSION_CLOSE // 0DTE expiry 16:00 ET today
    let years = (expiryMs - t) / (365 * DAY_MS)
    if (years <= 0) years = 1 / (365 * 24 * 60)
    return blackScholes(spot, strike, years, this.skewVol(inst, spot, strike, vol), right).price
  }

  private priceOption(st: UnderlyingState, o: OptState) {
    const spec = SPEC[st.inst.symbol]!
    const vol = this.skewVol(st.inst, st.px, o.strike, spec.vol)
    const years = Math.max((SESSION_CLOSE - this.now) / (365 * DAY_MS), 1 / (365 * 24 * 60))
    const g = blackScholes(st.px, o.strike, years, vol, o.right)
    const tick = tickFor(st.inst, toPx(Math.max(g.price, 0.05)))
    const mid = Math.max(toPx(g.price), tick)
    const half = Math.max(tick, roundToTick(st.inst, Math.round(mid * 0.012), 'up'))
    const bid = Math.max(roundToTick(st.inst, mid - half, 'down'), 0)
    const ask = roundToTick(st.inst, mid + half, 'up')
    o.lastChange = this.now // the feed updated this option now, whether or not its price moved: a quote that is quiet is not a stale one
    o.bid = bid; o.ask = ask; o.mid = Math.round((bid + ask) / 2)
    o.delta = g.delta; o.gamma = g.gamma; o.theta = g.theta; o.iv = vol
  }

  setDrift(sym: string, d: number) { const s = this.u.get(sym); if (s) s.drift = d }
  /** Scenario control: move the underlying linearly to `to` over `ms`, then hold with no noise. */
  glide(sym: string, to: number, ms: number) {
    const s = this.u.get(sym)
    if (s) s.glide = { from: s.px, to, t0: this.now, t1: this.now + Math.max(ms, 1) }
  }
  /** Underlying move needed for `contract` to change by `pct` (first-order, delta and gamma). */
  moveForOption(contract: ContractId, pct: number): number {
    const o = this.quote(contract)!
    const x = Math.abs(pct * (o.mid / 1e6)) / Math.max(Math.abs(o.delta), 0.05) // linear in delta
    return ((o.right === 'C') === (pct > 0) ? 1 : -1) * x
  }
  freeze(sym: string, frozen: boolean) { const s = this.u.get(sym); if (s) s.frozen = frozen }

  /** How long without an update before a feed is called stale or down; the engine sets both from the configuration before every step. */
  staleAfterMs = 15_000
  downAfterMs = 60_000
  /** Advance simulated time by dtMs and update every instrument. */
  step(dtMs: number) {
    this.now += dtMs
    for (const st of this.u.values()) {
      if (st.frozen) {
        const age = this.now - st.lastTs
        st.quality = age > this.downAfterMs ? 'DOWN' : age > this.staleAfterMs ? 'STALE' : st.quality
        continue
      }
      if (st.quality !== 'LIVE') st.quality = st.quality === 'STALE' || st.quality === 'DOWN' ? 'RECOVERING' : 'LIVE'
      else st.quality = 'LIVE'
      const spec = SPEC[st.inst.symbol]!
      const sig = spec.vol * Math.sqrt(dtMs / (252 * 6.5 * 3_600_000))
      const noise = this.rng.normal() // always drawn so the sequence stays deterministic
      if (st.glide) {
        const g = st.glide
        const f = Math.min(1, (this.now - g.t0) / (g.t1 - g.t0))
        st.px = g.from + (g.to - g.from) * f
      } else st.px = Math.max(st.px * Math.exp(sig * noise + (st.drift * 1e-4 * dtMs) / 60_000), spec.uTick) // drift in bps per minute
      st.px = Math.round(st.px / spec.uTick) * spec.uTick
      st.lastTs = this.now
      for (const b of Object.values(st.ubars)) b.mark(st.px, this.now, 'live')
      if (this.now - (st.minuteHist[st.minuteHist.length - 1]?.t ?? 0) >= 60_000) {
        st.minuteHist.push({ t: this.now, px: st.px })
        st.spark.push(st.px); if (st.spark.length > 60) st.spark.shift()
      }
      const step = Number(fmtPx(st.inst.strikeStep, 6))
      st.atm = Math.round(st.px / step) * step
      for (const o of st.opts.values()) {
        o.skip = (o.skip + 1) % o.quiet
        if (o.skip !== 0 && dtMs < 1000) continue // quiet strikes update less often at live speed
        this.priceOption(st, o)
        for (const tf of Object.keys(o.bars) as Tf[]) o.bars[tf].mark(o.mid / 1e6, this.now, 'live')
      }
    }
  }

  /** The underlying's price at the last minute mark at or before `t`, or nothing before the history starts. */
  priceAt(sym: string, t: number): number | undefined {
    const h = this.u.get(sym)?.minuteHist ?? []
    let lo = 0, hi = h.length - 1, found = -1
    while (lo <= hi) { const mid = (lo + hi) >> 1; if ((h[mid]?.t ?? Infinity) <= t) { found = mid; lo = mid + 1 } else hi = mid - 1 }
    return h[found]?.px
  }
  /** The delta (absolute) a contract had at time `t`: Black–Scholes at the underlying's price then, with the skew its history was priced with. For a replay, not for trading. */
  deltaAt(o: OptState, t: number): number {
    const st = this.u.get(o.symbol), spot = this.priceAt(o.symbol, t)
    if (st === undefined || spot === undefined) return Number.NaN
    const years = Math.max((SESSION_CLOSE - t) / (365 * DAY_MS), 1 / (365 * 24 * 60))
    return Math.abs(blackScholes(spot, o.strike, years, this.skewVol(st.inst, spot, o.strike, SPEC[o.symbol]?.vol ?? 0.14), o.right).delta)
  }
  quote(contract: ContractId): OptState | undefined {
    return this.u.get(parseContractId(contract).symbol)?.opts.get(contract)
  }
  underlying(sym: string) { return this.u.get(sym) }
  optionBars(contract: ContractId, tf: Tf): Bar[] { return this.quote(contract)?.bars[tf].bars ?? [] }
  tradeable() { return TRADEABLE.map((i) => this.u.get(i.symbol)!) }
}

/** Bucket minute marks into bars of `secs`, directly from marks (REQ-MD-005). */
export function bucket(marks: { t: number; px: number }[], secs: number, origin: Bar['origin']): Bar[] {
  const out: Bar[] = []
  let cur: Bar | null = null
  for (const m of marks) {
    const t = Math.floor(m.t / 1000 / secs) * secs * 1000
    const traded = simVolumePerSecond(m.t) * 60
    if (!cur || t > cur.t) { if (cur) out.push(cur); cur = { t, o: m.px, h: m.px, l: m.px, c: m.px, origin, v: traded } }
    else { cur.h = Math.max(cur.h, m.px); cur.l = Math.min(cur.l, m.px); cur.c = m.px; cur.v = (cur.v ?? 0) + traded }
  }
  if (cur) out.push(cur)
  return out
}
