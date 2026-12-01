import { describe, expect, it } from 'vitest'
import { toPx } from '../contract/money'
import { size } from '../pipeline'
const input = (levelCapital: number, price: number, over: Partial<Parameters<typeof size>[0]> = {}): Parameters<typeof size>[0] => ({
  levelCapital, allocation: 1, price: toPx(price), multiplier: 100, mode: 'DOWN', cap: 0, ...over,
})
describe('sizer (12 §7, REQ-SIG-011, REQ-A-016)', () => {
  it('sizes the owner example cleanly: $4,200 at $2.10 with a 100 multiplier is exactly 20 contracts', () => {
    const r = size(input(4200, 2.1))
    expect(r.qty).toBe(20)
    expect(r.floorQty).toBe(20)
    expect(r.cost).toBe(toPx(4200))
    expect(r.leftOver).toBe(0)
    expect(r.raw).toBe(20)
  })
  it('never loses a contract to floating-point division, over every price and budget in a wide grid', () => {
    let wrong = 0
    for (let cents = 5; cents <= 3000; cents += 5) {
      for (let capital = 500; capital <= 20_000; capital += 100) {
        const price = toPx(cents / 100)
        const exact = Math.floor((capital * 1_000_000) / (price * 100))
        if (size(input(capital, cents / 100)).qty !== exact) wrong++
      }
    }
    expect(wrong).toBe(0)
  })
  it('gets the case that used to buy one contract too few: $1,100 at $0.55 is 20', () => {
    expect(size(input(1100, 0.55)).qty).toBe(20)
    expect(size(input(4400, 0.55)).qty).toBe(80)
  })
  it('rounds DOWN, NEAREST and UP from the same exact remainder', () => {
    // $1,000 at $3.00 x 100 = $300 a contract: 3.33 contracts, $100 left over.
    expect(size(input(1000, 3, { mode: 'DOWN' })).qty).toBe(3)
    expect(size(input(1000, 3, { mode: 'NEAREST' })).qty).toBe(3)
    expect(size(input(1000, 3, { mode: 'UP' })).qty).toBe(4)
    // $1,050 at $3.00: 3.5 contracts, a remainder of exactly half rounds NEAREST up.
    expect(size(input(1050, 3, { mode: 'NEAREST' })).qty).toBe(4)
  })
  it('reports what is left over, and a negative amount when rounding UP spends past the budget', () => {
    expect(size(input(1000, 3, { mode: 'DOWN' })).leftOver).toBe(toPx(100))
    const up = size(input(1000, 3, { mode: 'UP' }))
    expect(up.leftOver).toBe(toPx(-200))
    expect(up.cost).toBe(toPx(1200))
  })
  it('applies the contract cap only when it bites, and says so', () => {
    expect(size(input(4200, 2.1, { cap: 10 }))).toMatchObject({ qty: 10, uncapped: 20, capped: true })
    expect(size(input(4200, 2.1, { cap: 50 }))).toMatchObject({ qty: 20, capped: false })
    expect(size(input(4200, 2.1, { cap: 0 })).capped).toBe(false)
  })
  it('buys none when one contract does not fit, so the gate can name the affordable price', () => {
    const r = size(input(150, 2.1))
    expect(r.qty).toBe(0)
    expect(r.raw).toBeCloseTo(150 / 210, 6)
  })
  it('applies the allocation to the capital before sizing', () => {
    expect(size(input(4200, 2.1, { allocation: 0.5 })).qty).toBe(10)
  })
})
