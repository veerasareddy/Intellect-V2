import { describe, expect, it } from 'vitest'
import { along, cents, dollars, leanChip, level, percent, plusMinus, priceChip, regimeChip, signed, times } from './format'
describe('how the Options page writes a number', () => {
  it('writes a level from micro-dollars with grouping, and a missing one as a dash', () => {
    expect(level(5_971_430_000)).toBe('5,971.43')
    expect(level(7_349_000_000, 0)).toBe('7,349')
    expect(level(null)).toBe('—')
  })
  it('writes dollars whole and cents with two places', () => {
    expect(dollars(181_550_000_000)).toBe('$181,550')
    expect(dollars(null)).toBe('—')
    expect(cents(750_000)).toBe('$0.75')
    expect(plusMinus(93_640_000)).toBe('\u00b1$93.64')
  })
  it('writes a fraction as a percentage and a ratio with its sign', () => {
    expect(percent(0.269)).toBe('26.9%')
    expect(percent(0.0127, 2)).toBe('1.27%')
    expect(percent(null)).toBe('—')
    expect(times(0.8857)).toBe('0.89\u00d7')
    expect(times(null)).toBe('—')
  })
  it('writes a negative with a true minus sign and never as zero when missing', () => {
    expect(signed(-32.1, 3)).toBe('\u221232.100')
    expect(signed(1.366, 3)).toBe('1.366')
    expect(signed(null, 3)).toBe('—')
  })
})
describe('the chips', () => {
  it('say what a card leans in V1\'s words, and keep price and gamma out of the direction words', () => {
    expect(leanChip('BULL')).toEqual({ text: '\u2197 BULL', tone: 'good' })
    expect(leanChip('NEUTRAL').tone).toBe('muted')
    expect(priceChip('BULL')?.text).toBe('\u2197 FAVORS BUYERS')
    expect(priceChip('BEAR')?.text).toBe('\u2198 FAVORS SELLERS')
    expect(priceChip('NEUTRAL')?.text).toBe('\u2192 FAIR PRICE')
    expect(priceChip(null)).toBeNull()
    expect(regimeChip('SHORT').text).toBe('\u26a1 TRENDING')
    expect(regimeChip('LONG').text).toBe('\u25ce PINNED')
  })
})
describe('positions on a bar', () => {
  it('keeps the marker inside 0 to 100', () => {
    expect(along(0.5)).toBe(50)
    expect(along(-1)).toBe(0)
    expect(along(1.7)).toBe(100)
  })
})
