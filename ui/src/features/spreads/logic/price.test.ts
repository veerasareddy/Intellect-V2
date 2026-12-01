import { describe, expect, it } from 'vitest'
import { awayText, stepPrice, toMicro } from './price'
describe('typing and stepping a net price', () => {
  it('reads only positive decimals with up to six places', () => {
    expect(toMicro('1.25')).toBe(1_250_000)
    expect(toMicro(' 0.05 ')).toBe(50_000)
    expect(toMicro('0')).toBeNull()
    expect(toMicro('-1')).toBeNull()
    expect(toMicro('1.2.3')).toBeNull()
    expect(toMicro('abc')).toBeNull()
    expect(toMicro('')).toBeNull()
    expect(toMicro('1.1234567')).toBeNull()
  })
  it('steps by whole ticks without float drift', () => {
    expect(stepPrice('1.20', 0.05, 1, 1)).toBe('1.25')
    expect(stepPrice('1.20', 0.05, -1, 1)).toBe('1.15')
    expect(stepPrice('0.35', 0.05, 5, 1)).toBe('0.60')
    expect(stepPrice('0.10', 0.05, -5, 1)).toBe('0.05')
  })
  it('never steps below one tick, and starts from the fallback when the text is not a price', () => {
    expect(stepPrice('0.05', 0.05, -3, 1)).toBe('0.05')
    expect(stepPrice('', 0.05, 1, 1.2)).toBe('1.25')
  })
  it('says how far a price is from the mid, in the instrument currency', () => {
    expect(awayText(1, 1.23, 'USD')).toBe('$0.23 below mid')
    expect(awayText(4.5, 1.25, 'USD')).toBe('$3.25 above mid')
    expect(awayText(1.25, 1.25, 'USD')).toBe('At mid')
  })
})
