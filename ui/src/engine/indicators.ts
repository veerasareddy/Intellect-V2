// One indicator library (REQ-MD-009, L14): used by charts, OSS, VOG and the mock engine.
// Definitions follow 11-market-data §5. Values are display/analysis numbers (not money).

export interface Bar { t: number; o: number; h: number; l: number; c: number; origin: BarOrigin; /** Shares or contracts traded in the bar. The simulated feed makes this up (see `simVolumePerSecond`). */ v?: number }
export type BarOrigin = 'live' | 'vendor_hist' | 'snapshot'
export const ORIGIN_RANK: Record<BarOrigin, number> = { live: 3, vendor_hist: 2, snapshot: 1 }

/** EMA seeded with the SMA of the first n values (TOS ExpAverage). NaN until seeded. */
export function ema(values: number[], n: number): number[] {
  const out = new Array<number>(values.length).fill(NaN)
  if (values.length < n || n < 1) return out
  let seed = 0
  for (let i = 0; i < n; i++) seed += values[i]!
  let e = seed / n
  out[n - 1] = e
  const a = 2 / (n + 1)
  for (let i = n; i < values.length; i++) { e = a * values[i]! + (1 - a) * e; out[i] = e }
  return out
}

export function sma(values: number[], n: number): number[] {
  const out = new Array<number>(values.length).fill(NaN)
  let sum = 0
  for (let i = 0; i < values.length; i++) {
    sum += values[i]!
    if (i >= n) sum -= values[i - n]!
    if (i >= n - 1) out[i] = sum / n
  }
  return out
}

/** Linearly weighted moving average: the newest value counts most. NaN until `n` finite values are in the window. */
export function wma(values: number[], n: number): number[] {
  const out = new Array<number>(values.length).fill(NaN)
  const total = (n * (n + 1)) / 2
  for (let i = n - 1; i < values.length; i++) {
    let sum = 0, ok = true
    for (let k = 0; k < n; k++) { const v = values[i - n + 1 + k] ?? Number.NaN; if (!Number.isFinite(v)) { ok = false; break } sum += v * (k + 1) }
    if (ok) out[i] = sum / total
  }
  return out
}
/**
 * Hull moving average, as Thinkorswim's HullMovingAvg: WMA(2 × WMA(price, n/2) − WMA(price, n), ceil(√n)), with n/2 cut to a whole number. For 21 that is
 * WMA(2 × WMA(10) − WMA(21), 5). Fast and smooth, and it follows a straight line with almost no lag.
 */
export function hma(values: number[], n: number): number[] {
  const half = wma(values, Math.max(1, Math.floor(n / 2))), full = wma(values, n)
  return wma(half.map((h, i) => 2 * h - (full[i] ?? Number.NaN)), Math.max(1, Math.ceil(Math.sqrt(n))))
}
export function heikinAshi(bars: Bar[]): Bar[] {
  const out: Bar[] = []
  let po = NaN, pc = NaN
  for (const b of bars) {
    const c = (b.o + b.h + b.l + b.c) / 4
    const o = Number.isNaN(po) ? (b.o + b.c) / 2 : (po + pc) / 2
    out.push({ t: b.t, o, c, h: Math.max(b.h, o, c), l: Math.min(b.l, o, c), origin: b.origin })
    po = o; pc = c
  }
  return out
}

/** Volume-weighted average price over each session: the running sum of typical price times volume over the running volume. A gap of more than `gapMs` between bars starts a new session. NaN until a bar has volume. */
export function vwap(bars: Bar[], gapMs = 6 * 3_600_000): number[] {
  const out = new Array<number>(bars.length).fill(NaN)
  let pv = 0, vol = 0, prev = NaN
  bars.forEach((b, i) => {
    if (!Number.isNaN(prev) && b.t - prev > gapMs) { pv = 0; vol = 0 }
    prev = b.t
    const v = b.v ?? 0
    pv += ((b.h + b.l + b.c) / 3) * v
    vol += v
    out[i] = vol > 0 ? pv / vol : NaN
  })
  return out
}
/** Wilder ATR. */
export function atr(bars: Bar[], n = 14): number[] {
  const out = new Array<number>(bars.length).fill(NaN)
  let prevClose = NaN, a = NaN, sum = 0
  bars.forEach((b, i) => {
    const tr = Number.isNaN(prevClose) ? b.h - b.l : Math.max(b.h - b.l, Math.abs(b.h - prevClose), Math.abs(b.l - prevClose))
    prevClose = b.c
    if (i < n) { sum += tr; if (i === n - 1) { a = sum / n; out[i] = a } }
    else { a = (a * (n - 1) + tr) / n; out[i] = a }
  })
  return out
}

export interface MoxyPoint { mom: number; signal: number; hist: number }
export interface MoxyState { momBull: boolean; accelUp: boolean; aboveZero: boolean; mom: number; hist: number }

/** Veera Moxy: MACD(12,26,9) normalized by ATR(14). */
export function moxy(bars: Bar[], fast = 12, slow = 26, sig = 9, atrN = 14): MoxyPoint[] {
  const closes = bars.map((b) => b.c)
  const ef = ema(closes, fast), es = ema(closes, slow), at = atr(bars, atrN)
  const mom = closes.map((_, i) => {
    const d = ef[i]! - es[i]!, a = at[i]!
    return Number.isFinite(d) && a > 0 ? d / a : NaN
  })
  const firstValid = mom.findIndex((m) => Number.isFinite(m))
  const signal = new Array<number>(mom.length).fill(NaN)
  if (firstValid >= 0) {
    const s = ema(mom.slice(firstValid), sig)
    s.forEach((v, j) => { signal[firstValid + j] = v })
  }
  return mom.map((m, i) => ({ mom: m, signal: signal[i]!, hist: m - signal[i]! }))
}

export function moxyState(points: MoxyPoint[]): MoxyState | null {
  const last = points[points.length - 1], prev = points[points.length - 2]
  if (!last || !prev || !Number.isFinite(last.hist) || !Number.isFinite(prev.hist)) return null
  return { momBull: last.mom > last.signal, accelUp: last.hist > prev.hist, aboveZero: last.mom > 0, mom: last.mom, hist: last.hist }
}

export function last(values: number[]): number { return values[values.length - 1] ?? NaN }

const nan = (a: readonly number[], i: number): number => a[i] ?? Number.NaN
/** Wilder RSI: the average gain over the average loss of the last n closes, smoothed the way Wilder did. NaN until n changes have been seen. */
export function rsi(values: number[], n = 14): number[] {
  const out = new Array<number>(values.length).fill(NaN)
  if (values.length <= n || n < 1) return out
  const index = (gain: number, loss: number): number => (loss === 0 ? 100 : 100 - 100 / (1 + gain / loss))
  let gain = 0, loss = 0
  for (let i = 1; i <= n; i++) { const d = nan(values, i) - nan(values, i - 1); if (d >= 0) gain += d; else loss -= d }
  gain /= n; loss /= n
  out[n] = index(gain, loss)
  for (let i = n + 1; i < values.length; i++) {
    const d = nan(values, i) - nan(values, i - 1)
    gain = (gain * (n - 1) + Math.max(d, 0)) / n
    loss = (loss * (n - 1) + Math.max(-d, 0)) / n
    out[i] = index(gain, loss)
  }
  return out
}
export interface MacdPoint { line: number; signal: number; hist: number }
/** MACD: the fast EMA less the slow EMA, its own EMA as the signal, and the gap between them. NaN until each part is seeded. */
export function macd(values: number[], fast = 12, slow = 26, sig = 9): MacdPoint[] {
  const ef = ema(values, fast), es = ema(values, slow)
  const line = values.map((_, i) => nan(ef, i) - nan(es, i))
  const first = line.findIndex((x) => Number.isFinite(x))
  const signal = new Array<number>(values.length).fill(NaN)
  if (first >= 0) ema(line.slice(first), sig).forEach((v, j) => { signal[first + j] = v })
  return line.map((l, i) => ({ line: l, signal: nan(signal, i), hist: l - nan(signal, i) }))
}
export interface StochPoint { k: number; d: number }
/** Stochastic: where the close sits between the lowest low and the highest high of the last k bars (0 to 100), and its simple average over d bars. A flat range reads 50. */
export function stochastic(bars: Bar[], k = 14, d = 3): StochPoint[] {
  const raw = bars.map((b, i) => {
    if (i < k - 1) return NaN
    const span = bars.slice(i - k + 1, i + 1)
    const hi = Math.max(...span.map((x) => x.h)), lo = Math.min(...span.map((x) => x.l))
    return hi === lo ? 50 : (100 * (b.c - lo)) / (hi - lo)
  })
  return raw.map((r, i) => (i < k - 1 + d - 1 ? { k: r, d: NaN } : { k: r, d: raw.slice(i - d + 1, i + 1).reduce((a, x) => a + x, 0) / d }))
}
export interface AdxPoint { adx: number; plus: number; minus: number }
const share = (part: number, whole: number): number => (whole === 0 ? 0 : (100 * part) / whole)
/** The two directional lines of Wilder's ADX: the smoothed up moves and down moves as a share of the smoothed true range. NaN before bar n. */
function directional(bars: Bar[], n: number): { plus: number; minus: number }[] {
  const out = bars.map(() => ({ plus: NaN, minus: NaN }))
  let tr = 0, pdm = 0, mdm = 0
  for (let i = 1; i < bars.length; i++) {
    const b = bars[i], p = bars[i - 1], o = out[i]
    if (b === undefined || p === undefined || o === undefined) continue
    const up = b.h - p.h, down = p.l - b.l
    const t = Math.max(b.h - b.l, Math.abs(b.h - p.c), Math.abs(b.l - p.c))
    const plusDm = up > down && up > 0 ? up : 0, minusDm = down > up && down > 0 ? down : 0
    if (i <= n) { tr += t; pdm += plusDm; mdm += minusDm } else { tr = tr - tr / n + t; pdm = pdm - pdm / n + plusDm; mdm = mdm - mdm / n + minusDm }
    if (i >= n) { o.plus = share(pdm, tr); o.minus = share(mdm, tr) }
  }
  return out
}
/** Wilder ADX with its two directional lines: how strong the trend is, and whether the up moves or the down moves lead. NaN until 2n bars have been seen. */
export function adx(bars: Bar[], n = 14): AdxPoint[] {
  const out: AdxPoint[] = bars.map(() => ({ adx: NaN, plus: NaN, minus: NaN }))
  if (bars.length <= 2 * n) return out
  const dx: number[] = []
  let smooth = NaN
  directional(bars, n).forEach((l, i) => {
    const o = out[i]
    if (o === undefined || Number.isNaN(l.plus)) return
    o.plus = l.plus; o.minus = l.minus
    dx.push(share(Math.abs(l.plus - l.minus), l.plus + l.minus))
    if (dx.length === n) smooth = dx.reduce((a, c) => a + c, 0) / n
    else if (dx.length > n) smooth = (smooth * (n - 1) + nan(dx, dx.length - 1)) / n
    if (dx.length >= n) o.adx = smooth
  })
  return out
}
