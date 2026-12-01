// The two market rules the Manual page shows beside the order ticket (REQ-SIG-015): the VIX regime and the trend decision.
// Both are worked out here, never on the screen. The trend decision in the spec uses ROC, MACD expansion, EMA stack, ADX/DI and
// Stochastic (12 §3); this stand-in uses the first three plus the SMA 18, which the mock's one indicator library has, and says so.
import { ema, moxy, sma, type Bar } from '@engine/indicators'
import { engine } from './adapter'
type Lean = 'bull' | 'bear' | 'flat'
interface Condition { readonly name: string; readonly lean: Lean; readonly detail: string }
const TIERS: readonly { readonly below: number; readonly tier: string; readonly label: string }[] = [
  { below: 15, tier: 'CALM', label: 'Calm' }, { below: 20, tier: 'NORMAL', label: 'Normal' }, { below: 25, tier: 'ELEVATED', label: 'Elevated' },
  { below: 35, tier: 'HIGH', label: 'High' }, { below: Infinity, tier: 'EXTREME', label: 'Extreme' },
]
export function vixWire() {
  const u = engine.market.underlying('VIX')
  if (!u) return null
  const tier = TIERS.find((t) => u.px < t.below) ?? TIERS[TIERS.length - 1]
  return { value: u.px, change: u.px - u.prevClose, tier: tier?.tier ?? 'CALM', label: tier?.label ?? 'Calm', scale_max: 40 }
}
const lean = (up: boolean, down: boolean): Lean => (up ? 'bull' : down ? 'bear' : 'flat')
const emaAt = (closes: number[], n: number): number => ema(closes, n)[closes.length - 1] ?? NaN
/** The EMA stack and the price against SMA 18. */
function levels(closes: number[]): Condition[] {
  const e8 = emaAt(closes, 8), e21 = emaAt(closes, 21), e50 = emaAt(closes, 50)
  const s18 = sma(closes, 18)[closes.length - 1] ?? NaN
  const px = closes[closes.length - 1] ?? NaN
  return [
    { name: 'EMA stack', lean: lean(e8 > e21 && e21 > e50, e8 < e21 && e21 < e50), detail: `EMA 8 ${e8.toFixed(2)}, 21 ${e21.toFixed(2)}, 50 ${e50.toFixed(2)}` },
    { name: 'Price against SMA 18', lean: lean(px > s18, px < s18), detail: `${px.toFixed(2)} against ${s18.toFixed(2)}` },
  ]
}
/** The momentum conditions: MACD expansion (Moxy) and the rate of change over ten bars. */
function momentum(bars: Bar[]): Condition[] {
  const n = bars.length
  const m = moxy(bars), now = m[n - 1], before = m[n - 2]
  const then = bars[n - 11]?.c
  const roc = then ? ((bars[n - 1]?.c ?? 0) / then - 1) * 100 : NaN
  return [
    { name: 'MACD expansion', lean: now && before ? lean(now.mom > 0 && now.hist > before.hist, now.mom < 0 && now.hist < before.hist) : 'flat', detail: now ? `momentum ${now.mom.toFixed(3)}, histogram ${now.hist.toFixed(3)}` : 'warming up' },
    { name: 'Rate of change', lean: lean(roc > 0.1, roc < -0.1), detail: Number.isFinite(roc) ? `${roc.toFixed(2)}% over 10 bars` : 'warming up' },
  ]
}
const conditionsOf = (bars: Bar[]): Condition[] => { const [stack, price] = levels(bars.map((b) => b.c)); const [macd, roc] = momentum(bars); return [stack, macd, roc, price].filter((c): c is Condition => c !== undefined) }
const DIRECTION: readonly { readonly atLeast: number; readonly direction: string }[] = [
  { atLeast: 3, direction: 'STRONG_UP' }, { atLeast: 1, direction: 'LEAN_UP' }, { atLeast: 0, direction: 'CHOP' }, { atLeast: -2, direction: 'LEAN_DOWN' }, { atLeast: -Infinity, direction: 'STRONG_DOWN' },
]
/** The verdict: STRONG_UP, LEAN_UP, CHOP, LEAN_DOWN or STRONG_DOWN, with each condition that voted for it. */
export function trendWire(symbol: string) {
  const bars = engine.barsView(`U:${symbol}`, '5m').bars
  const conditions = bars.length > 20 ? conditionsOf(bars) : []
  const bull = conditions.filter((c) => c.lean === 'bull').length, bear = conditions.filter((c) => c.lean === 'bear').length
  const net = bull - bear
  const direction = conditions.length === 0 ? 'CHOP' : (DIRECTION.find((d) => net >= d.atLeast)?.direction ?? 'CHOP')
  const reason = conditions.length === 0 ? 'Not enough bars yet.' : conditions.filter((c) => c.lean !== 'flat').map((c) => `${c.name} ${c.lean === 'bull' ? 'up' : 'down'}`).join(', ') || 'No condition leans either way.'
  return { direction, bull_score: bull, bear_score: bear, confidence: conditions.length ? Math.abs(net) / conditions.length : 0, reason, conditions, timeframe: '5m', basis: 'Rate of change, MACD expansion, EMA stack and SMA 18. ADX/DI and Stochastic are not in the simulated feed.' }
}
