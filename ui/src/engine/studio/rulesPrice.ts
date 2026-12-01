// The averages, candle and price rules of the catalogue (12 §9.2), each as the judge of one bar from the completed bars before and including it.
import { atr, ema, heikinAshi, hma, sma, vwap, type Bar } from '../indicators'
import { at, closes, cross, hasVolume, holds, NO_VOLUME, num, side, str, type Builder, type Judge, type Tri } from './ruleKit'

const emaCross: Builder = (p, bars) => {
  const c = closes(bars), f = ema(c, num(p, 'fast')), s = ema(c, num(p, 'slow')), d = str(p, 'direction')
  return (i) => cross(at(f, i - 1), at(s, i - 1), at(f, i), at(s, i), d)
}
/** Crossed `bars` bars ago and stayed on the new side since: the bar before the window was on the old side, every bar of the window on the new one. */
const emaCrossHeld: Builder = (p, bars) => {
  const c = closes(bars), f = ema(c, num(p, 'fast')), s = ema(c, num(p, 'slow')), d = str(p, 'direction'), n = num(p, 'bars')
  const onNew: Judge = (j) => side(at(f, j), at(s, j), d)
  return (i) => {
    const before = onNew(i - n)
    const since = holds(onNew, i, n)
    return before === null || since === null ? null : since && !before
  }
}
const emaRelation: Builder = (p, bars) => { const c = closes(bars), f = ema(c, num(p, 'fast')), s = ema(c, num(p, 'slow')); return (i) => side(at(f, i), at(s, i), str(p, 'relation')) }
const emaSlope: Builder = (p, bars) => {
  const e = ema(closes(bars), num(p, 'length')), rising = str(p, 'direction') === 'rising'
  const step: Judge = (j) => side(at(e, j), at(e, j - 1), rising ? 'above' : 'below')
  return (i) => holds(step, i, num(p, 'bars'))
}
const priceVsEma: Builder = (p, bars) => { const c = closes(bars), e = ema(c, num(p, 'length')); return (i) => side(at(c, i), at(e, i), str(p, 'relation')) }
const smaRelation: Builder = (p, bars) => { const c = closes(bars), m = sma(c, num(p, 'length')); return (i) => side(at(c, i), at(m, i), str(p, 'relation')) }
/** The line is "rising" when it is above the bar before, and "falling" when it is not (the chart colours it cyan-blue and pink the same way). */
const hullDirection: Builder = (p, bars) => {
  const h = hma(closes(bars), num(p, 'length')), rising = str(p, 'direction') === 'rising'
  return (i) => { const up = side(at(h, i), at(h, i - 1), 'above'); return up === null ? null : rising ? up : !up }
}
const vwapRelation: Builder = (p, bars) => {
  if (!hasVolume(bars)) return NO_VOLUME
  const c = closes(bars), w = vwap(bars)
  return (i) => side(at(c, i), at(w, i), str(p, 'relation'))
}
const green = (b: Bar | undefined): Tri => (b === undefined ? null : b.c > b.o)
const red = (b: Bar | undefined): Tri => (b === undefined ? null : b.c < b.o)
const haCandles: Builder = (p, bars) => {
  const ha = heikinAshi(bars), want = str(p, 'colour') === 'green' ? green : red, n = num(p, 'n'), m = num(p, 'm')
  return (i) => {
    if (i + 1 < m) return null
    let hits = 0
    for (let j = i - m + 1; j <= i; j++) if (want(ha[j]) === true) hits++
    return hits >= n
  }
}
const candlesInARow: Builder = (p, bars) => { const want = str(p, 'colour') === 'green' ? green : red; return (i) => holds((j) => want(bars[j]), i, num(p, 'count')) }
const priceLevel: Builder = (p, bars) => (i) => side(bars[i]?.c ?? Number.NaN, num(p, 'level'), str(p, 'relation'))
/** The first bar of a session is the first after a gap of more than six hours. The range is the bars that open inside the first `minutes`; it is known once a later bar opens. */
const priceVsOrb: Builder = (p, bars) => {
  const span = num(p, 'minutes') * 60_000, high: number[] = [], low: number[] = []
  let start = Number.NaN, hi = Number.NaN, lo = Number.NaN, prev = Number.NaN
  bars.forEach((b, i) => {
    if (Number.isNaN(prev) || b.t - prev > 6 * 3_600_000) { start = b.t; hi = Number.NaN; lo = Number.NaN }
    prev = b.t
    if (b.t < start + span) { hi = Number.isNaN(hi) ? b.h : Math.max(hi, b.h); lo = Number.isNaN(lo) ? b.l : Math.min(lo, b.l); high[i] = Number.NaN; low[i] = Number.NaN } else { high[i] = hi; low[i] = lo }
  })
  const above = str(p, 'relation') === 'above_high'
  return (i) => (above ? side(bars[i]?.c ?? Number.NaN, at(high, i), 'above') : side(bars[i]?.c ?? Number.NaN, at(low, i), 'below'))
}
/** The bar's range against the ATR of the bars before it, so a spike is not judged against an average it has already lifted. */
const atrExpansion: Builder = (p, bars) => {
  const a = atr(bars, num(p, 'length')), most = str(p, 'relation') === 'at_least', m = num(p, 'multiple')
  return (i) => { const b = bars[i], base = at(a, i - 1); if (b === undefined || !Number.isFinite(base)) return null; return most ? b.h - b.l >= m * base : b.h - b.l <= m * base }
}
const priceMove: Builder = (p, bars) => {
  const n = num(p, 'bars'), pts = num(p, 'points'), up = str(p, 'direction') === 'up'
  return (i) => { const now = bars[i], from = bars[i - n + 1]; if (now === undefined || from === undefined) return null; return up ? now.c - from.o >= pts : from.o - now.c >= pts }
}
const emaDistance: Builder = (p, bars) => {
  const c = closes(bars), e = ema(c, num(p, 'length')), pct = num(p, 'pct')
  return (i) => { const x = at(c, i), y = at(e, i); return Number.isFinite(x) && Number.isFinite(y) && y !== 0 ? (Math.abs(x - y) / y) * 100 <= pct : null }
}
/** Volume against the average of the bars before it, so a spike is not judged against an average it has already lifted. */
const rvol: Builder = (p, bars) => {
  if (!hasVolume(bars)) return NO_VOLUME
  const n = num(p, 'length'), m = num(p, 'multiple')
  return (i) => {
    if (i < n) return null
    let sum = 0
    for (let j = i - n; j < i; j++) sum += bars[j]?.v ?? 0
    const avg = sum / n
    return avg > 0 ? (bars[i]?.v ?? 0) >= m * avg : null
  }
}
export const PRICE_RULES: Readonly<Record<string, Builder>> = {
  ema_cross: emaCross, ema_cross_sustained: emaCrossHeld, ema_relation: emaRelation, ema_slope: emaSlope, price_vs_ema: priceVsEma, sma_relation: smaRelation, hull_direction: hullDirection,
  vwap_relation: vwapRelation, ha_candles: haCandles, consecutive_candles: candlesInARow, price_level: priceLevel, price_vs_orb: priceVsOrb, atr_expansion: atrExpansion, price_move: priceMove,
  ema_distance: emaDistance, rvol,
}
