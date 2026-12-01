import { describe, expect, it } from 'vitest'
import { ageText, dollars, pctTone, signedPercent } from './format'
describe('manual format', () => {
  it('writes dollars with separators and the currency', () => {
    expect(dollars('2150.00', 'USD')).toBe('$2,150.00')
  })
  it('signs a percent change and calls zero flat', () => {
    expect(signedPercent(1.234)).toBe('+1.23%')
    expect(signedPercent(-0.5)).toBe('-0.50%')
    expect(signedPercent(null)).toBe('—')
    expect([pctTone(1), pctTone(-1), pctTone(0), pctTone(null)]).toEqual(['good', 'bad', 'flat', 'flat'])
  })
  it('writes a quote\'s age in words', () => {
    expect(ageText(300)).toBe('live')
    expect(ageText(4200)).toBe('4s old')
    expect(ageText(null)).toBe('—')
  })
})
