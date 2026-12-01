import { describe, expect, it } from 'vitest'
import { acceptedText, confirmText, isReal } from './outcome'
describe('command outcomes', () => {
  it('treats only a live account with Dry Run off as real money, and says so first (REQ-UI-050)', () => {
    expect(isReal('live', false)).toBe(true)
    expect(isReal('LIVE', true)).toBe(false)
    expect(isReal('paper', false)).toBe(false)
    expect(confirmText(true, 'Sell 3 contracts.')).toBe('REAL ORDER. Sell 3 contracts.')
    expect(confirmText(false, 'Sell 3 contracts.')).toBe('Sell 3 contracts.')
  })
  it('says when the engine moved the price onto the tick grid, and stays quiet when it did not', () => {
    expect(acceptedText('Change of order', 'USD', 9.45, 9.5)).toBe('Change of order: accepted by the engine. You asked for $9.4500; the order rests at $9.5000, the nearest price the market allows.')
    expect(acceptedText('Change of order', 'USD', 9.5, 9.5)).toBe('Change of order: accepted by the engine.')
    expect(acceptedText('Cancel', 'USD')).toBe('Cancel: accepted by the engine.')
  })
})
