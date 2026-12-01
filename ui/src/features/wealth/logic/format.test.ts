import { describe, expect, it } from 'vitest'
import { deviationText, gradeTone, kindText, money, percent, whole } from './format'
describe('format', () => {
  it('shows a missing amount as a dash, never zero', () => {
    expect(money(null, 'USD')).toBe('—')
    expect(money(0, 'USD')).toBe('$0.00')
    expect(money(12.5, 'USD', { sign: true })).toBe('+$12.50')
  })
  it('keeps the currency on whole amounts', () => {
    expect(whole(1234.56, 'USD')).toBe('$1,235')
    expect(whole(-9, 'EUR')).toBe('-€9')
  })
  it('colours grades by band and gives an unknown grade no colour', () => {
    expect(gradeTone('S')).toBe('good')
    expect(gradeTone('B')).toBe('warn')
    expect(gradeTone('F')).toBe('bad')
    expect(gradeTone('—')).toBe('muted')
  })
  it('names ledger and deviation kinds in words, and passes an unknown kind through unchanged', () => {
    expect(kindText('PLAN_FLOOR_CREDIT')).toBe('Sizing credit')
    expect(kindText('NEW_KIND')).toBe('NEW_KIND')
    expect(deviationText('QTY_ROUNDED')).toBe('Quantity rounded')
  })
  it('writes percentages with the digits asked', () => {
    expect(percent(41.26)).toBe('41%')
    expect(percent(41.26, 1)).toBe('41.3%')
  })
})
