import { describe, expect, it } from 'vitest'
import { totalText } from './totals'
describe('totalText', () => {
  it('shows a total in the one currency the positions share', () => {
    expect(totalText(125.5, ['USD', 'USD'], { sign: true })).toBe('+$125.50')
    expect(totalText(-40, ['USD'])).toBe('-$40.00')
  })
  it('never adds up two currencies: it shows a dash', () => {
    expect(totalText(125.5, ['USD', 'EUR'])).toBe('—')
  })
  it('shows a bare zero when there are no positions', () => {
    expect(totalText(0, [])).toBe('0.00')
  })
})
