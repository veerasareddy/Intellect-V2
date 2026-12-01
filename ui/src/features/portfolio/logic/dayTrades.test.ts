import { describe, expect, it } from 'vitest'
import { dayTradesText, dayTradesTone } from './dayTrades'
describe('day trades', () => {
  it('reads left over the limit, infinity, or a dash', () => {
    expect([dayTradesText({ left: 3, limit: 3 }), dayTradesText({ left: 0, limit: null }), dayTradesText(null)]).toEqual(['3 / 3', '∞', '—'])
  })
  it('warns at one left and stops at none', () => {
    expect([dayTradesTone({ left: 3, limit: 3 }), dayTradesTone({ left: 1, limit: 3 }), dayTradesTone({ left: 0, limit: 3 }), dayTradesTone(null)]).toEqual(['good', 'warn', 'bad', 'none'])
  })
})
