import { describe, expect, it } from 'vitest'
import { afterOne, barsOf, completedBars } from './sentence'
describe('counts read in the singular when they are one', () => {
  it('names bars and completed bars', () => {
    expect(barsOf(1)).toBe('1 bar')
    expect(barsOf(22)).toBe('22 bars')
    expect(completedBars(1)).toBe('1 completed bar')
    expect(completedBars(61)).toBe('61 completed bars')
  })
  it('turns the unit after a setting of 1 into the singular, and leaves other words alone', () => {
    expect(afterOne(' bars')).toBe(' bar')
    expect(afterOne(' Heikin-Ashi candles are')).toBe(' Heikin-Ashi candle are')
    expect(afterOne(' crosses above the zero line within the last')).toBe(' crosses above the zero line within the last')
    expect(afterOne(' bars after crossing')).toBe(' bar after crossing')
  })
})
