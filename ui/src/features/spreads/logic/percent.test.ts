import { describe, expect, it } from 'vitest'
import { readPercent, stepPercent } from './percent'
describe('a typed percentage', () => {
  it('reads positive numbers with up to two places', () => {
    expect(readPercent('50')).toBe(50)
    expect(readPercent(' 12.5 ')).toBe(12.5)
    expect(readPercent('1000')).toBe(1000)
  })
  it('refuses anything else', () => {
    for (const bad of ['', '0', '-5', '1001', 'abc', '5%', '1.234', '1e2']) expect(readPercent(bad)).toBeNull()
  })
})
describe('stepping a percentage', () => {
  it('moves by the step and stays between 1 and 1000', () => {
    expect(stepPercent('50', 5, 50)).toBe('55')
    expect(stepPercent('50', -5, 50)).toBe('45')
    expect(stepPercent('3', -5, 50)).toBe('1')
    expect(stepPercent('998', 5, 50)).toBe('1000')
    expect(stepPercent('12.5', 5, 50)).toBe('17.5')
  })
  it('starts from the fallback when the text is not a percentage', () => {
    expect(stepPercent('', 5, 50)).toBe('55')
    expect(stepPercent('abc', -5, 100)).toBe('95')
  })
})
