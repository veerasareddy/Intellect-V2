import { describe, expect, it } from 'vitest'
import type { PositionRow } from '@/data/positions'
import { commonCurrency, priceText, totalText } from './money'
const row = (currency: string): PositionRow => ({ currency }) as PositionRow
describe('position totals', () => {
  it('finds the one currency, or none when they differ or there are no rows', () => {
    expect(commonCurrency([row('USD'), row('USD')])).toBe('USD')
    expect(commonCurrency([row('USD'), row('EUR')])).toBeNull()
    expect(commonCurrency([])).toBeNull()
  })
  it('writes a total in its currency, a dash for nothing, and never adds two currencies', () => {
    expect(totalText(-1535, [row('USD')], { sign: true })).toBe('-$1,535.00')
    expect(totalText(2305, [row('USD')], { sign: true, whole: true })).toBe('+$2,305')
    expect(totalText(0, [])).toBe('—')
    expect(totalText(10, [row('USD'), row('EUR')])).toBe('mixed currencies')
  })
  it('shows an average cost to the cent, and to four decimals only when the cents are not exact', () => {
    expect(priceText(4, 'USD')).toBe('$4.00')
    expect(priceText(2.25, 'USD')).toBe('$2.25')
    expect(priceText(2.266667, 'USD')).toBe('$2.2667')
    expect(priceText(1234.5, 'USD')).toBe('$1,234.50')
  })
})
