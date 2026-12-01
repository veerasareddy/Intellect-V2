// The result of a spread at expiry for every price of the underlying (14 §2): the curve the ticket draws. Piecewise linear, so the
// points are the strikes and one point beyond each end. Integer micro-units throughout (REQ-A-016): nothing here is a float.
import type { Px } from './contract/money'
export interface PayoffLeg { readonly side: 'BUY' | 'SELL'; readonly ratio: number; readonly right: 'C' | 'P'; readonly strike: Px }
export interface PayoffPoint { readonly price: Px; readonly pnl: Px }
const intrinsic = (right: 'C' | 'P', strike: Px, at: Px): Px => Math.max(0, right === 'C' ? at - strike : strike - at)
/** What the whole position makes at expiry if the underlying finishes at `at`: the net received (or paid) plus what each leg is worth. */
export function payoffAt(legs: readonly PayoffLeg[], net: Px, credit: boolean, units: number, at: Px): Px {
  const legs$ = legs.reduce((sum, l) => sum + (l.side === 'BUY' ? 1 : -1) * l.ratio * intrinsic(l.right, l.strike, at), 0)
  return Math.round(((credit ? net : -net) + legs$) * units)
}
/** The curve: one point per strike, and one point past each end by the spread of the strikes (or 1% of the strike when they are all one). */
export function payoffCurve(legs: readonly PayoffLeg[], net: Px, credit: boolean, qty: number, multiplier: number): PayoffPoint[] {
  const strikes = [...new Set(legs.map((l) => l.strike))].sort((a, b) => a - b)
  const [low] = strikes, high = strikes[strikes.length - 1]
  if (low === undefined || high === undefined) return []
  const pad = Math.max(high - low, Math.round(low / 100))
  const prices = [Math.max(0, low - pad), ...strikes, high + pad]
  return prices.map((price) => ({ price, pnl: payoffAt(legs, net, credit, qty * multiplier, price) }))
}
