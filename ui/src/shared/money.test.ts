import { describe, expect, it } from 'vitest'
import { formatMoney, minorUnits } from './money'

describe('formatMoney', () => {
  it('shows the amount in its own currency', () => {
    expect(formatMoney(1234.5, 'USD')).toBe('$1,234.50')
    expect(formatMoney(1234.5, 'EUR')).toBe('€1,234.50')
    expect(formatMoney(1234.5, 'INR')).toBe('₹1,234.50')
  })

  it('never shows an unfamiliar currency as dollars', () => {
    expect(formatMoney(100, 'CHF')).toBe('CHF 100.00')
  })

  it("uses the currency's own decimals", () => {
    expect(minorUnits('JPY')).toBe(0)
    expect(formatMoney(15000, 'JPY')).toBe('¥15,000')
  })

  it('shows a bare number, not a guessed symbol, while the currency is unknown', () => {
    expect(formatMoney(9.5, null)).toBe('9.50')
    expect(formatMoney(-9.5, null)).toBe('-9.50')
  })

  it('signs negatives always and positives on request', () => {
    expect(formatMoney(-9.5, 'USD')).toBe('-$9.50')
    expect(formatMoney(9.5, 'USD', { sign: true })).toBe('+$9.50')
    expect(formatMoney(0, 'USD', { sign: true })).toBe('$0.00')
  })
  it('can show whole units for a large headline figure', () => {
    expect(formatMoney(49370.4, 'USD', { whole: true })).toBe('$49,370')
    expect(formatMoney(-1234.6, 'USD', { whole: true })).toBe('-$1,235')
  })
  it('can show more decimals than the currency uses, for a per-contract price', () => {
    expect(formatMoney(2.2667, 'USD', { decimals: 4 })).toBe('$2.2667')
    expect(formatMoney(-0.05, 'USD', { decimals: 4 })).toBe('-$0.0500')
  })
})
