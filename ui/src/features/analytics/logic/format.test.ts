import { describe, expect, it } from 'vitest'
import { directionTone, exitTone, isThin, milliseconds, money, percent, profitFactor, ratio, resultTone, ticks } from './format'
describe('analytics format', () => {
  it('marks a rate on fewer than five trades as thin', () => {
    expect(isThin(4)).toBe(true)
    expect(isThin(5)).toBe(false)
  })
  it('shows a missing figure as a dash, never zero, and keeps the currency', () => {
    expect(money(null, 'USD')).toBe('—')
    expect(money(0, 'USD')).toBe('$0.00')
    expect(money(-1234.5, 'EUR', { whole: true })).toBe('-€1,235')
    expect(percent(null)).toBe('—')
    expect(percent(83.333)).toBe('83.3%')
    expect(ratio(null)).toBe('—')
  })
  it('explains a profit factor that has no value instead of showing infinity or zero', () => {
    expect(profitFactor(2.719, 6)).toBe('2.72')
    expect(profitFactor(null, 6)).toBe('no losses')
    expect(profitFactor(null, 0)).toBe('—')
  })
  it('writes durations in the unit that reads best', () => {
    expect(milliseconds(null)).toBe('—')
    expect(milliseconds(0)).toBe('0 ms')
    expect(milliseconds(450)).toBe('450 ms')
    expect(milliseconds(2500)).toBe('2.5 s')
  })
  it('signs slippage so that a better-than-limit fill reads as negative', () => {
    expect(ticks(-2)).toBe('-2.00 ticks')
    expect(ticks(0.5)).toBe('+0.50 ticks')
    expect(ticks(null)).toBe('—')
  })
  it('colours slices: targets and wins green, stops and losses red, the rest apart', () => {
    expect(exitTone('TARGET')).toBe('good')
    expect(exitTone('RAPID_HARD_STOP')).toBe('bad')
    expect(exitTone('PROFIT_LOCKED')).toBe('cyan')
    expect(exitTone('SOMETHING_NEW')).toBe('gold')
    expect([resultTone('Wins'), resultTone('Losses'), resultTone('Flat')]).toEqual(['good', 'bad', 'muted'])
    expect([directionTone('CALL'), directionTone('PUT')]).toEqual(['good', 'bad'])
  })
})
