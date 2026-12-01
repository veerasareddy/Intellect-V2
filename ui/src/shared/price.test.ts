import { describe, expect, it } from 'vitest'
import { parsePrice, parseQuantity } from './price'
const reason = (text: string): string | null => { const r = parsePrice(text); return r.ok ? null : r.message }
describe('typed prices and quantities', () => {
  it('accepts a positive price with up to four decimals', () => {
    expect(parsePrice('2.45')).toEqual({ ok: true, value: 2.45 })
    expect(parsePrice(' 3 ')).toEqual({ ok: true, value: 3 })
    expect(parsePrice('0.0001')).toEqual({ ok: true, value: 0.0001 })
  })
  it('refuses empty, negative, zero, text and too many decimals, each with a reason', () => {
    for (const bad of ['', '  ', '-1', '0', '0.00', 'abc', '1,5', '2.12345', '1e3']) expect(parsePrice(bad).ok, bad).toBe(false)
    expect(reason('')).toBe('Enter a price.')
    expect(reason('0')).toBe('The price must be above zero.')
    expect(reason('2.12345')).toContain('four decimals')
  })
  it('accepts a whole number of contracts of at least one', () => {
    expect(parseQuantity('12')).toEqual({ ok: true, value: 12 })
    for (const bad of ['', '0', '1.5', '-2', 'x']) expect(parseQuantity(bad).ok, bad).toBe(false)
  })
})
