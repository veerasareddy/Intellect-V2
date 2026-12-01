import { describe, expect, it } from 'vitest'
import { toPx } from '../contract/money'
import { payoffAt, payoffCurve, type PayoffLeg } from '../spreadPayoff'
const leg = (side: 'BUY' | 'SELL', right: 'C' | 'P', strike: number): PayoffLeg => ({ side, ratio: 1, right, strike: toPx(strike) })
const condor = [leg('SELL', 'P', 5900), leg('BUY', 'P', 5895), leg('SELL', 'C', 6000), leg('BUY', 'C', 6005)]
describe('spread result at expiry', () => {
  it('is the credit between the short strikes, and the credit less the width beyond the long strikes (iron condor, 1.60 credit, 5 wide)', () => {
    const at = (p: number): number => payoffAt(condor, toPx(1.6), true, 100, toPx(p))
    expect(at(5950)).toBe(toPx(160))
    expect(at(5900)).toBe(toPx(160))
    expect(at(5895)).toBe(toPx(-340))
    expect(at(5800)).toBe(toPx(-340))
    expect(at(6005)).toBe(toPx(-340))
    expect(at(5897.5)).toBe(toPx(-90))
  })
  it('breaks even where the result crosses zero (credit 1.60: 5898.40 and 6001.60)', () => {
    expect(payoffAt(condor, toPx(1.6), true, 100, toPx(5898.4))).toBe(0)
    expect(payoffAt(condor, toPx(1.6), true, 100, toPx(6001.6))).toBe(0)
  })
  it('is the debit lost at most for a long straddle and grows on both sides', () => {
    const straddle = [leg('BUY', 'C', 5950), leg('BUY', 'P', 5950)]
    expect(payoffAt(straddle, toPx(20), false, 100, toPx(5950))).toBe(toPx(-2000))
    expect(payoffAt(straddle, toPx(20), false, 100, toPx(5990))).toBe(toPx(2000))
    expect(payoffAt(straddle, toPx(20), false, 100, toPx(5910))).toBe(toPx(2000))
  })
  it('draws one point per strike and one beyond each end, in rising price order', () => {
    const c = payoffCurve(condor, toPx(1.6), true, 2, 100)
    expect(c.map((p) => p.price)).toEqual([toPx(5785), toPx(5895), toPx(5900), toPx(6000), toPx(6005), toPx(6115)])
    expect(c.map((p) => p.price)).toEqual([...c.map((p) => p.price)].sort((a, b) => a - b))
    expect(c[0]?.pnl).toBe(toPx(-680))
  })
  it('pads a straddle by one percent of its strike, since it has only one', () => {
    const c = payoffCurve([leg('BUY', 'C', 6000), leg('BUY', 'P', 6000)], toPx(30), false, 1, 100)
    expect(c.map((p) => p.price)).toEqual([toPx(5940), toPx(6000), toPx(6060)])
  })
  it('draws nothing for no legs', () => { expect(payoffCurve([], 0, true, 1, 100)).toEqual([]) })
})
