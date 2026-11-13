// One indicator library (REQ-MD-009, L14): used by charts, OSS, VOG and the mock engine.
// Definitions follow 11-market-data §5. Values are display/analysis numbers (not money).

export interface Bar { t: number; o: number; h: number; l: number; c: number; origin: BarOrigin }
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
