import { describe, expect, it } from 'vitest'
import { groupOf, stageMeta } from './stages'
describe('trade stages', () => {
  it('groups a trade by what it is doing', () => {
    expect(groupOf({ current_stage: 'closed' })).toBe('completed')
    expect(groupOf({ current_stage: 'sell_filled', entry_price: 3 })).toBe('completed')
    expect(groupOf({ current_stage: 'buy_filled', entry_price: 3 })).toBe('active')
    expect(groupOf({ current_stage: 'strategy_fail', entry_price: null })).toBe('rejected')
    expect(groupOf({ current_stage: 'buy_rejected', entry_price: 2 })).toBe('active')
    expect(groupOf({ current_stage: 'scanner_signal' })).toBe('signal')
  })
  it('labels an unknown stage in words and never hides it', () => {
    expect(stageMeta('buy_filled')).toEqual({ label: 'Active', tone: 'warn' })
    expect(stageMeta('late_fill_watch')).toEqual({ label: 'Late Fill Watch', tone: 'muted' })
  })
})
