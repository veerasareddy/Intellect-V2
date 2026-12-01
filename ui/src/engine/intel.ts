// Options Intelligence (REQ-MD-010, REQ-UI-055, D-36): what the option chain of one instrument says right now, worked out by the engine so the page only shows it.
// ATM implied and realised volatility, the expected move (spot × ATM IV × √(time left in the session), centred on the spot, 11 §6), the put/call premium ratio, the gamma exposure and its walls, the strike zones and the Moxy aggregate over
// Δ10–70. Open interest and traded volume are made up here, repeatably (the simulated feed has neither); the real engine reads them from the data provider.
// Each card says what it leans, by one rule written in 11 §7, and the signal at the top is the vote of the four that can lean. Nothing is a trading order.
import { blackScholes } from './bs'
import { hash32 } from './rng'
import { moxy, type Bar } from './indicators'
import { historyOfOption, rulesFor, type HistoryRules } from './optionHistory'
import { EXPIRY, SESSION_CLOSE, SESSION_OPEN, type MarketSim, type OptState, type UnderlyingState } from './market'
export type Lean = 'BULL' | 'BEAR' | 'NEUTRAL'
const MICRO = 1_000_000
const px = (v: number): number => Math.round(v * MICRO)
const BAND: readonly [number, number] = [0.1, 0.7]
const SERIES_BARS = 120
const MIN_OPTIONS = 4
/** A newest bar older than this is not current (`lane.*.vog.max_last_bar_age_min`, default 10). */
const MAX_AGE_MIN = 10
/** Open interest the simulated chain carries: thick near the money and at round strikes, calls a little thicker above spot and puts below it. Repeatable per strike. */
export function openInterest(symbol: string, strike: number, right: 'C' | 'P', spot: number): number {
  const m = (strike - spot) / spot
  const body = Math.exp(-((m / 0.012) ** 2) / 2)
  const side = right === 'C' ? (m >= 0 ? 1.25 : 0.7) : (m <= 0 ? 1.25 : 0.7)
  const wobble = 0.6 + (hash32(`oi:${symbol}:${String(strike)}:${right}`) % 80) / 100
  return Math.round(4000 * body * side * wobble) + 20
}
/** Contracts traded so far today, from the open interest and how far into the session it is. */
const tradedToday = (symbol: string, strike: number, right: 'C' | 'P', spot: number, now: number): number => {
  const done = Math.min(1, Math.max(0.02, (now - SESSION_OPEN) / (SESSION_CLOSE - SESSION_OPEN)))
  return Math.round(openInterest(symbol, strike, right, spot) * (0.15 + (hash32(`vol:${symbol}:${String(strike)}:${right}`) % 50) / 100) * done)
}
interface Row { readonly strike: number; readonly call: OptState; readonly put: OptState }
function rowsOf(u: UnderlyingState): Row[] {
  const out: Row[] = []
  for (const strike of u.strikes) {
    const call = [...u.opts.values()].find((o) => o.strike === strike && o.right === 'C')
    const put = [...u.opts.values()].find((o) => o.strike === strike && o.right === 'P')
    if (call && put) out.push({ strike, call, put })
  }
  return out
}
const mean = (xs: readonly number[]): number => xs.reduce((a, b) => a + b, 0) / xs.length
function realised(u: UnderlyingState): { value: number; days: number } | null {
  const h = u.minuteHist
  if (h.length < 120) return null
  const r = h.slice(1).map((p, i) => Math.log(p.px / (h[i]?.px ?? p.px))).filter((x) => Number.isFinite(x))
  const mu = mean(r)
  const sd = Math.sqrt(mean(r.map((x) => (x - mu) ** 2)))
  return { value: sd * Math.sqrt(252 * 390), days: new Set(h.map((p) => Math.floor(p.t / 86_400_000))).size }
}
const tag = (iv: number, hv: number): string => (iv < hv * 0.9 ? 'SUPPRESSED' : iv > hv * 1.1 ? 'ELEVATED' : 'NORMAL')
const IV_WORDS: readonly (readonly [number, string, string, string, Lean])[] = [
  [0.75, 'Options are extremely cheap', 'Premium is far below what the underlying has been moving. Buying is very favourably priced.', 'Best conditions for debit entries. Credit spread edge is at its smallest.', 'BULL'],
  [0.95, 'Options are cheap', 'Premium is below what the underlying has been moving. Buying is favourably priced.', 'Good conditions for debit entries. Credit spread edge is small.', 'BULL'],
  [1.05, 'Options are fairly priced', 'Premium matches what the underlying has been moving.', 'No pricing edge for buyers or sellers.', 'NEUTRAL'],
  [1.25, 'Options are rich', 'Premium is above what the underlying has been moving. Buying costs more than the moves have paid.', 'Debit entries need a bigger move. Credit spreads gain edge.', 'BEAR'],
  [Infinity, 'Options are extremely rich', 'Premium is far above what the underlying has been moving.', 'Debit entries are expensive. Credit spreads have their best edge.', 'BEAR'],
]
/** How rich or cheap the options are against what the underlying has been moving: the rating, in words, for an IV over RV ratio. */
function rating(ratio: number | null) {
  const w = ratio === null ? undefined : IV_WORDS.find((x) => ratio < x[0])
  return { headline: w?.[1] ?? 'Not enough history to rate the price of options', detail: w?.[2] ?? 'Realised volatility needs about two hours of minute bars.', action: w?.[3] ?? null, lean: w?.[4] ?? null }
}
/** The option whose delta is nearest 0.50 in size: the Δ50 call or put that ATM IV is taken from (11 §6). */
const nearestHalf = (opts: readonly OptState[]): OptState | null => opts.reduce<OptState | null>((b, o) => (b === null || Math.abs(Math.abs(o.delta) - 0.5) < Math.abs(Math.abs(b.delta) - 0.5) ? o : b), null)
const atmIv = (rows: readonly Row[], atm: Row): number => {
  const c = nearestHalf(rows.map((r) => r.call))
  const p = nearestHalf(rows.map((r) => r.put))
  return c !== null && p !== null ? (c.iv + p.iv) / 2 : (atm.call.iv + atm.put.iv) / 2
}
function ivCard(u: UnderlyingState, rows: readonly Row[], atm: Row, now: number) {
  const hv = realised(u)
  const years = Math.max((SESSION_CLOSE - now) / (365 * 86_400_000), 1 / (365 * 24 * 60))
  const iv = atmIv(rows, atm)
  const ratio = hv === null ? null : iv / hv.value
  const side = (v: number): string | null => (hv === null ? null : tag(v, hv.value))
  return {
    call_iv: atm.call.iv, put_iv: atm.put.iv, call_tag: side(atm.call.iv), put_tag: side(atm.put.iv), atm_iv: iv, hv, iv_rv: ratio, spread: atm.call.ask - atm.call.bid,
    gamma: atm.call.gamma, theta: atm.call.theta * u.inst.multiplier, vega: blackScholes(u.px, atm.strike, years, atm.call.iv, 'C').vega * u.inst.multiplier,
    iv_rank: null, iv_rank_note: 'IV rank needs 20 days of option history to rank against. The simulator holds 5.', ...rating(ratio),
  }
}
const SESSION_MIN = (SESSION_CLOSE - SESSION_OPEN) / 60_000
/** One standard deviation of the time left in the session: spot × ATM IV × √(time left ÷ a year) (11 §6). With `minutes` the whole session, it is the expected move of a full day. */
const movePx = (spot: number, iv: number, minutes: number): number => Math.round(px(spot) * iv * Math.sqrt(Math.max(minutes, 1) / (365 * 1440)))
function moveCard(u: UnderlyingState, iv: number, now: number) {
  const em = movePx(u.px, iv, (SESSION_CLOSE - now) / 60_000)
  const here = px(u.px)
  const prior = px(u.prevClose)
  const low = here - em
  const high = here + em
  const z = (here - prior) / movePx(u.px, iv, SESSION_MIN)
  const lean: Lean = z > 0.5 ? 'BULL' : z < -0.5 ? 'BEAR' : 'NEUTRAL'
  return {
    amount: em, pct: em / here, low, high, spot: here, prior_close: prior, prior_position: prior >= low && prior <= high ? (prior - low) / (high - low) : null, lean,
    headline: lean === 'NEUTRAL' ? 'Spot is near the prior close' : lean === 'BULL' ? 'Spot is well above the prior close' : 'Spot is well below the prior close',
    detail: lean === 'NEUTRAL' ? 'No structural bias. Equal expected-move risk both sides.' : `Price is ${Math.abs(z).toFixed(1)} full-day expected moves ${lean === 'BULL' ? 'above' : 'below'} the prior close.`,
  }
}
function flowCard(u: UnderlyingState, rows: readonly Row[], now: number) {
  const mult = u.inst.multiplier
  const inBand = (o: OptState): boolean => Math.abs(o.delta) >= BAND[0] && Math.abs(o.delta) <= BAND[1]
  const prem = (side: 'call' | 'put'): number => rows.reduce((s, r) => s + (inBand(r[side]) ? tradedToday(u.inst.symbol, r.strike, r[side].right, u.px, now) * (r[side].mid / MICRO) * mult : 0), 0)
  const calls = prem('call')
  const puts = prem('put')
  const ratio = calls > 0 ? puts / calls : null
  const lean: Lean = ratio === null ? 'NEUTRAL' : ratio < 0.8 ? 'BULL' : ratio > 1.25 ? 'BEAR' : 'NEUTRAL'
  return {
    ratio, call_premium: px(calls), put_premium: px(puts), call_pct: calls + puts > 0 ? calls / (calls + puts) : null, lean,
    headline: lean === 'BULL' ? 'Call-heavy flow' : lean === 'BEAR' ? 'Put-heavy flow' : 'Balanced flow',
    detail: lean === 'BULL' ? 'More premium is trading in calls than in puts.' : lean === 'BEAR' ? 'More premium is trading in puts than in calls.' : 'Put and call premium flows are roughly equal.',
  }
}
interface Gex { readonly strike: number; readonly call: number; readonly put: number; readonly gamma: number }
function gammaCard(u: UnderlyingState, rows: readonly Row[]) {
  const mult = u.inst.multiplier
  const per = (o: OptState): number => o.gamma * openInterest(u.inst.symbol, o.strike, o.right, u.px) * mult * u.px * u.px * 0.01
  const table: Gex[] = rows.map((r) => ({ strike: r.strike, call: per(r.call), put: per(r.put), gamma: r.call.gamma }))
  const net = table.reduce((s, g) => s + g.call - g.put, 0) / 1_000_000
  const above = table.filter((g) => g.strike >= u.px).sort((a, b) => b.call - a.call)
  const below = table.filter((g) => g.strike <= u.px).sort((a, b) => b.put - a.put)
  const top = [...table].sort((a, b) => b.call - a.call).slice(0, 5)
  const biggest = top[0]?.call ?? 1
  return {
    net_gex_m: net, regime: net < 0 ? 'SHORT' : 'LONG', call_wall: above[0] ? px(above[0].strike) : null, put_wall: below[0] ? px(below[0].strike) : null,
    top_calls: top.map((g) => ({ strike: px(g.strike), share: g.call / biggest })),
    resistance: above.slice(0, 3).map((g) => ({ strike: px(g.strike), gamma: g.gamma })), support: below.slice(0, 3).map((g) => ({ strike: px(g.strike), gamma: g.gamma })),
    headline: net < 0 ? 'Short gamma regime' : 'Long gamma regime',
    detail: net < 0 ? 'Dealers are short gamma. Moves tend to accelerate, so trending conditions.' : 'Dealers are long gamma. Moves tend to be damped, so the price tends to stay pinned.',
  }
}
function maxPain(u: UnderlyingState, rows: readonly Row[]): number | null {
  const oi = (r: Row, side: 'call' | 'put'): number => openInterest(u.inst.symbol, r.strike, r[side].right, u.px)
  let best: { strike: number; pay: number } | null = null
  for (const k of rows) {
    const pay = rows.reduce((s, r) => s + oi(r, 'call') * Math.max(0, k.strike - r.strike) + oi(r, 'put') * Math.max(0, r.strike - k.strike), 0)
    if (best === null || pay < best.pay) best = { strike: k.strike, pay }
  }
  return best === null ? null : px(best.strike)
}
function zonesCard(u: UnderlyingState, gamma: ReturnType<typeof gammaCard>, atm: Row, rows: readonly Row[], em: number) {
  const pain = maxPain(u, rows)
  const gap = pain === null ? 0 : px(u.px) - pain
  const lean: Lean = pain === null ? 'NEUTRAL' : gap > 0.25 * em ? 'BEAR' : gap < -0.25 * em ? 'BULL' : 'NEUTRAL'
  return { max_pain: pain, atm_gamma: atm.call.gamma, resistance: gamma.resistance, support: gamma.support, spot: px(u.px), lean, detail: lean === 'BEAR' ? 'Spot is above max pain, where the open interest pulls it back.' : lean === 'BULL' ? 'Spot is below max pain, where the open interest pulls it up.' : 'Spot is near max pain.' }
}
interface Side { readonly excluded: number; readonly points: readonly { t: string; mom: number; signal: number; hist: number }[]; readonly mom: 'BULL' | 'BEAR'; readonly accel: 'UP' | 'DOWN'; readonly zero: 'ABOVE' | 'BELOW'; readonly strikes: number; readonly chip: 'BULL' | 'BEAR'; readonly headline: string; readonly detail: string }
const SIDE_TEXT: Readonly<Record<'call' | 'put', Readonly<Record<string, readonly [string, string]>>>> = {
  call: { 'BULL/UP': ['Call options are gaining momentum across the strikes.', 'Aligns with CALL entries.'], 'BULL/DOWN': ['Call momentum is positive but fading.', 'Wait for acceleration before adding calls.'], 'BEAR/UP': ['Call momentum is negative but recovering.', 'Not yet a CALL entry.'], 'BEAR/DOWN': ['Call options are losing momentum across the strikes.', 'Calls are being sold. Avoid new CALL entries.'] },
  put: { 'BULL/UP': ['Put options are gaining momentum across the strikes.', 'Aligns with PUT entries.'], 'BULL/DOWN': ['Put momentum is positive but fading.', 'Wait for acceleration before adding puts.'], 'BEAR/UP': ['Put momentum is negative but recovering.', 'Not yet a PUT entry.'], 'BEAR/DOWN': ['Put momentum is fading. Put selling pressure is increasing.', 'Protection demand is fading.'] },
}
/** The bars of the chosen strikes added together, bar by bar, over the bar times every one of them has: the premium-weighted sum of 11 §6, which is one chart of the whole side. */
function summed(wanted: readonly OptState[]): Bar[] {
  const lists = wanted.map((o) => new Map(o.bars['2m'].bars.map((b) => [b.t, b])))
  const times = [...(lists[0]?.keys() ?? [])].filter((t) => lists.every((m) => m.has(t))).sort((a, b) => a - b)
  return times.map((t) => {
    const at = lists.map((m) => m.get(t)).filter((b): b is Bar => b !== undefined)
    return { t, o: at.reduce((x, b) => x + b.o, 0), h: at.reduce((x, b) => x + b.h, 0), l: at.reduce((x, b) => x + b.l, 0), c: at.reduce((x, b) => x + b.c, 0), origin: 'vendor_hist' }
  })
}
function sideOf(opts: readonly OptState[], kind: 'call' | 'put', now: number, rules: HistoryRules): Side | null {
  const inBand = opts.filter((o) => Math.abs(o.delta) >= BAND[0] && Math.abs(o.delta) <= BAND[1])
  const wanted = inBand.filter((o) => historyOfOption(o, now, rules).state === 'COMPLETE')
  if (wanted.length < MIN_OPTIONS) return null
  const bars = summed(wanted)
  const pts = moxy(bars)
  const series = pts.flatMap((p, i) => { const t = bars[i]?.t; return t !== undefined && t >= SESSION_OPEN && Number.isFinite(p.mom) && Number.isFinite(p.signal) ? [{ t: new Date(t).toISOString(), mom: p.mom, signal: p.signal, hist: p.hist }] : [] }).slice(-SERIES_BARS)
  const last = series[series.length - 1]
  const before = series[series.length - 2]
  if (last === undefined || before === undefined) return null
  const mom = last.mom > last.signal ? 'BULL' : 'BEAR'
  const accel = last.hist > before.hist ? 'UP' : 'DOWN'
  const [headline, detail] = SIDE_TEXT[kind][`${mom}/${accel}`] ?? ['', '']
  return { points: series, mom, accel, zero: last.mom > 0 ? 'ABOVE' : 'BELOW', strikes: wanted.length, excluded: inBand.length - wanted.length, chip: mom, headline, detail }
}
const CASES: Readonly<Record<string, readonly [string, Lean]>> = {
  'BULL/BEAR': ['Calls up, puts down: buying pressure on the upside.', 'BULL'], 'BEAR/BULL': ['Calls down, puts up: buying pressure on the downside.', 'BEAR'],
  'BULL/BULL': ['Both sides are bid: expect a larger move, direction not decided.', 'NEUTRAL'], 'BEAR/BEAR': ['Both sides are being sold: premium is decaying, a quiet market.', 'NEUTRAL'],
}
function moxyCard(calls: readonly OptState[], puts: readonly OptState[], now: number, rules: HistoryRules) {
  const c = sideOf(calls, 'call', now, rules)
  const p = sideOf(puts, 'put', now, rules)
  if (c === null || p === null) return null
  const [pressure, lean] = CASES[`${c.mom}/${p.mom}`] ?? ['', 'NEUTRAL']
  return { calls: c, puts: p, pressure, lean }
}
const SIGNAL_TEXT: Readonly<Record<Lean, string>> = { BULL: 'Most indicators lean up', BEAR: 'Most indicators lean down', NEUTRAL: 'Mixed or balanced signals' }
/** The four indicators that can lean, voting: two more up than down is BULL, two more down than up is BEAR, anything else NEUTRAL. With fewer than three it says it cannot tell. */
function signalOf(leans: readonly (Lean | null)[]) {
  const known = leans.filter((l): l is Lean => l !== null)
  const up = known.filter((l) => l === 'BULL').length
  const down = known.filter((l) => l === 'BEAR').length
  const verdict: Lean = known.length < 3 ? 'NEUTRAL' : up - down >= 2 ? 'BULL' : down - up >= 2 ? 'BEAR' : 'NEUTRAL'
  return { verdict, text: known.length < 3 ? 'Not enough indicators to say' : SIGNAL_TEXT[verdict], used: known.length, of: leans.length, up, down, flat: known.length - up - down }
}
/** The instruments that can be switched to, and the minimum bars a strike needs before the Moxy aggregate reads it (the VOG minimum, REQ-MD-018). */
export interface IntelOptions { readonly instruments: readonly string[]; readonly minBars: number }
/** The whole page for one instrument, or nothing when the instrument has no option chain. */
export function intelFor(market: MarketSim, symbol: string, opts: IntelOptions) {
  const u = market.underlying(symbol)
  if (!u?.inst.tradeable) return null
  const rows = rowsOf(u)
  const atm = rows.reduce<Row | null>((best, r) => (best === null || Math.abs(r.strike - u.px) < Math.abs(best.strike - u.px) ? r : best), null)
  if (atm === null) return null
  const now = market.now
  const iv = ivCard(u, rows, atm, now)
  const move = moveCard(u, iv.atm_iv, now)
  const gamma = gammaCard(u, rows)
  const flow = flowCard(u, rows, now)
  const zones = zonesCard(u, gamma, atm, rows, movePx(u.px, iv.atm_iv, SESSION_MIN))
  const all = [...u.opts.values()]
  const moxyAgg = moxyCard(all.filter((o) => o.right === 'C'), all.filter((o) => o.right === 'P'), now, rulesFor(opts.minBars, MAX_AGE_MIN))
  return {
    symbol, instruments: opts.instruments, generated_at: new Date(now).toISOString(), expiry: `${EXPIRY.slice(0, 4)}-${EXPIRY.slice(4, 6)}-${EXPIRY.slice(6)}`, dte: 0, spot: px(u.px), multiplier: u.inst.multiplier,
    signal: signalOf([move.lean, flow.lean, zones.lean, moxyAgg?.lean ?? null]), iv, move, flow, gamma, zones, moxy: moxyAgg,
  }
}
export type IntelSnapshot = NonNullable<ReturnType<typeof intelFor>>
export { signalOf }
