import { describe, expect, it } from 'vitest'
import { layoutCurve } from './payoff'
const credit = [{ price: 5790, pnl: -340 }, { price: 5895, pnl: -340 }, { price: 5900, pnl: 160 }, { price: 6000, pnl: 160 }, { price: 6005, pnl: -340 }, { price: 6110, pnl: -340 }]
describe('the result-at-expiry picture', () => {
  it('puts the lowest price at the left and the highest at the right, inside the padding', () => {
    const l = layoutCurve(credit, 320, 120)
    expect(l?.x(5790)).toBe(10)
    expect(l?.x(6110)).toBe(310)
    expect(l?.x(5950)).toBeGreaterThan(l?.x(5900) ?? 0)
  })
  it('puts a gain above the zero line and a loss below it', () => {
    const l = layoutCurve(credit, 320, 120)
    expect(l?.y(160)).toBeLessThan(l?.zeroY ?? 0)
    expect(l?.y(-340)).toBeGreaterThan(l?.zeroY ?? 0)
    expect(l?.y(160)).toBe(14)
    expect(l?.y(-340)).toBe(106)
  })
  it('closes the area down to the zero line so it can be filled', () => {
    const l = layoutCurve(credit, 320, 120)
    expect(l?.line.startsWith('M10.0,')).toBe(true)
    expect(l?.area.endsWith('Z')).toBe(true)
    expect(l?.area).toContain(`L310.0,${l?.zeroY.toFixed(1) ?? ''}`)
  })
  it('draws a flat curve and refuses a curve it cannot place', () => {
    expect(layoutCurve([{ price: 1, pnl: 0 }, { price: 2, pnl: 0 }], 100, 50)?.zeroY).toBe(14)
    expect(layoutCurve([], 100, 50)).toBeNull()
    expect(layoutCurve([{ price: 1, pnl: 0 }], 100, 50)).toBeNull()
    expect(layoutCurve([{ price: 2, pnl: 0 }, { price: 2, pnl: 1 }], 100, 50)).toBeNull()
  })
})
