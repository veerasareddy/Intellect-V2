import { describe, expect, it } from 'vitest'
import type { ChainRowView, OptionView } from '@/data/manual'
import { neighbourStrike, optionAt, pickByDelta } from './chain'
const opt = (delta: number, bid = 1, ask = 1.1): OptionView => ({ contract_id: `c${String(delta)}`, label: 'x', itm: false, bid, ask, mid: 1.05, delta, iv: 20, age_ms: 0, moxy: 'bull', tick: 0.05, entry_prices: [] })
const rows: ChainRowView[] = [
  { strike: 5900, atm: false, call: opt(0.7), put: opt(-0.3) },
  { strike: 5950, atm: true, call: opt(0.5), put: opt(-0.5) },
  { strike: 6000, atm: false, call: opt(0.31), put: opt(-0.69) },
  { strike: 6050, atm: false, call: opt(0.1, 0, 0.05), put: opt(-0.9) },
]
describe('pickByDelta', () => {
  it('picks the call whose delta is closest to the wanted one', () => {
    expect(pickByDelta(rows, 'C', 0.3)).toBe(6000)
    expect(pickByDelta(rows, 'C', 0.5)).toBe(5950)
  })
  it('compares the size of a put delta, which is negative', () => {
    expect(pickByDelta(rows, 'P', 0.3)).toBe(5900)
    expect(pickByDelta(rows, 'P', 0.9)).toBe(6050)
  })
  it('ignores a contract with no bid, however close its delta is', () => {
    expect(pickByDelta(rows, 'C', 0.1)).toBe(6000)
  })
  it('gives the lower strike on a tie, and nothing for an empty chain', () => {
    const tie: ChainRowView[] = [{ strike: 1, atm: false, call: opt(0.25), put: opt(-0.25) }, { strike: 2, atm: false, call: opt(0.35), put: opt(-0.35) }]
    expect(pickByDelta(tie, 'C', 0.3)).toBe(1)
    expect(pickByDelta([], 'C', 0.3)).toBeNull()
  })
})
describe('optionAt and neighbourStrike', () => {
  it('finds the option at a strike and right, or null', () => {
    expect(optionAt(rows, 5950, 'P')?.delta).toBe(-0.5)
    expect(optionAt(rows, 1, 'C')).toBeNull()
    expect(optionAt(rows, null, 'C')).toBeNull()
  })
  it('moves one row at a time and stops at the ends', () => {
    expect(neighbourStrike(rows, 5950, 1)).toBe(6000)
    expect(neighbourStrike(rows, 5950, -1)).toBe(5900)
    expect(neighbourStrike(rows, 5900, -1)).toBe(5900)
    expect(neighbourStrike(rows, 6050, 1)).toBe(6050)
  })
  it('starts at the ATM row when no strike is chosen, and has nowhere to go with an empty chain', () => {
    expect(neighbourStrike(rows, null, 1)).toBe(5950)
    expect(neighbourStrike(rows, 777, -1)).toBe(5950)
    expect(neighbourStrike([], 5950, 1)).toBeNull()
  })
})
