// The momentum rules of the catalogue (12 §9.2): Veera Moxy, MACD, RSI, stochastic, ADX and the trend decision. Each is the judge of one bar from the completed bars before and including it.
import { adx, macd, moxy, rsi, stochastic } from '../indicators'
import { at, closes, cross, num, side, str, within, type Builder, type Judge } from './ruleKit'

const moxyMomentum: Builder = (p, bars) => { const m = moxy(bars), bull = str(p, 'state') === 'bullish'; return (i) => side(m[i]?.mom ?? Number.NaN, m[i]?.signal ?? Number.NaN, bull ? 'above' : 'below') }
const moxyAccel: Builder = (p, bars) => { const m = moxy(bars), up = str(p, 'state') === 'up'; return (i) => side(m[i]?.hist ?? Number.NaN, m[i - 1]?.hist ?? Number.NaN, up ? 'above' : 'below') }
const moxyZero: Builder = (p, bars) => { const m = moxy(bars); return (i) => side(m[i]?.mom ?? Number.NaN, 0, str(p, 'relation')) }
const moxyCrossZero: Builder = (p, bars) => {
  const m = moxy(bars), d = str(p, 'direction')
  const one: Judge = (j) => cross(m[j - 1]?.mom ?? Number.NaN, 0, m[j]?.mom ?? Number.NaN, 0, d)
  return (i) => within(one, i, num(p, 'bars'))
}
const moxyCrossSignal: Builder = (p, bars) => {
  const m = moxy(bars), d = str(p, 'direction')
  const one: Judge = (j) => cross(m[j - 1]?.mom ?? Number.NaN, m[j - 1]?.signal ?? Number.NaN, m[j]?.mom ?? Number.NaN, m[j]?.signal ?? Number.NaN, d)
  return (i) => within(one, i, num(p, 'bars'))
}
const macdOf = (p: Parameters<Builder>[0], bars: Parameters<Builder>[1]) => macd(closes(bars), num(p, 'fast'), num(p, 'slow'), num(p, 'signal'))
const macdCross: Builder = (p, bars) => {
  const m = macdOf(p, bars), d = str(p, 'direction')
  return (i) => cross(m[i - 1]?.line ?? Number.NaN, m[i - 1]?.signal ?? Number.NaN, m[i]?.line ?? Number.NaN, m[i]?.signal ?? Number.NaN, d)
}
const macdRelation: Builder = (p, bars) => {
  const m = macdOf(p, bars), r = str(p, 'relation')
  return (i) => {
    const x = m[i]
    if (x === undefined) return null
    switch (r) {
      case 'above_signal': return side(x.line, x.signal, 'above')
      case 'below_signal': return side(x.line, x.signal, 'below')
      case 'hist_positive': return side(x.hist, 0, 'above')
      case 'hist_negative': return side(x.hist, 0, 'below')
      case 'above_zero': return side(x.line, 0, 'above')
      default: return side(x.line, 0, 'below')
    }
  }
}
const rsiThreshold: Builder = (p, bars) => { const r = rsi(closes(bars), num(p, 'length')); return (i) => side(at(r, i), num(p, 'level'), str(p, 'relation')) }
const rsiCross: Builder = (p, bars) => { const r = rsi(closes(bars), num(p, 'length')), l = num(p, 'level'); return (i) => cross(at(r, i - 1), l, at(r, i), l, str(p, 'direction')) }
const stochCross: Builder = (p, bars) => {
  const s = stochastic(bars, num(p, 'k'), num(p, 'd')), d = str(p, 'direction')
  return (i) => cross(s[i - 1]?.k ?? Number.NaN, s[i - 1]?.d ?? Number.NaN, s[i]?.k ?? Number.NaN, s[i]?.d ?? Number.NaN, d)
}
const stochRelation: Builder = (p, bars) => {
  const s = stochastic(bars, num(p, 'k'), num(p, 'd')), r = str(p, 'relation')
  return (i) => {
    const x = s[i]
    if (x === undefined) return null
    if (r === 'oversold') return side(x.k, 20, 'below')
    if (r === 'overbought') return side(x.k, 80, 'above')
    return side(x.k, x.d, r === 'k_above_d' ? 'above' : 'below')
  }
}
const adxThreshold: Builder = (p, bars) => {
  const a = adx(bars, num(p, 'length')), min = num(p, 'min'), di = str(p, 'di')
  return (i) => {
    const x = a[i]
    if (x === undefined || !Number.isFinite(x.adx) || !Number.isFinite(x.plus) || !Number.isFinite(x.minus)) return null
    if (x.adx < min) return false
    return di === 'any' ? true : di === 'plus_above' ? x.plus > x.minus : x.minus > x.plus
  }
}
export const MOMENTUM_RULES: Readonly<Record<string, Builder>> = {
  moxy_momentum: moxyMomentum, moxy_accel: moxyAccel, moxy_zero: moxyZero, moxy_cross_zero: moxyCrossZero, moxy_cross_signal: moxyCrossSignal, macd_cross: macdCross, macd_relation: macdRelation,
  rsi_threshold: rsiThreshold, rsi_cross: rsiCross, stoch_cross: stochCross, stoch_relation: stochRelation, adx_threshold: adxThreshold,
}
