import { describe, expect, it } from 'vitest'
import { MockEngine } from '../engine'
import { SCENARIOS } from '../scenarios'
describe('the busy spread book (mock only, for the Spreads page)', () => {
  it('closes more than ten spreads, keeps the books balanced, and is the same every time', () => {
    const e = new MockEngine({ scenario: 'SPREAD_BOOK' })
    expect(SCENARIOS.SPREAD_BOOK?.check(e)).toEqual([])
    const closed = e.receiptsView('SPREAD')
    expect(closed.length).toBeGreaterThan(10)
    expect(closed.some((r) => Number(r.net) > 0) && closed.some((r) => Number(r.net) < 0)).toBe(true)
    const again = new MockEngine({ scenario: 'SPREAD_BOOK' })
    expect(again.receiptsView('SPREAD').map((r) => r.net)).toEqual(closed.map((r) => r.net))
  }, 20_000) // Two whole played days: one second alone, more on a busy computer.
})
