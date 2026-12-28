import { describe, expect, it } from 'vitest'
import { exitTone, isThin, milliseconds, ticks, zoneWord } from './format'

describe('analytics format', () => {
  it('marks a rate on fewer than five trades as thin', () => {
    expect(isThin(4)).toBe(true)
    expect(isThin(5)).toBe(false)
  })
  it('writes durations in the unit that reads best', () => {
    expect(milliseconds(null)).toBe('—')
    expect(milliseconds(0)).toBe('0 ms')
    expect(milliseconds(999)).toBe('999 ms')
    expect(milliseconds(1000)).toBe('1.0 s')
  })
  it('signs slippage so that a better-than-limit fill reads as negative', () => {
    expect(ticks('-2')).toBe('−2.00 ticks')
    expect(ticks('0.5')).toBe('+0.50 ticks')
    expect(ticks('0')).toBe('0.00 ticks')
    expect(ticks(null)).toBe('—')
  })
  it('colours slices: targets green, stops red, the rest apart, and what no order closed muted', () => {
    expect([exitTone('FILL_PROTECTION'), exitTone('HARD_STOP'), exitTone('TIME_STOP_PROFIT_LOCK'), exitTone('MAX_HOLD'), exitTone('OWNER_FLATTEN'), exitTone(null)])
      .toEqual(['good', 'bad', 'cyan', 'purple', 'gold', 'muted'])
  })
  it('names New York as ET and any other zone by its own name', () => {
    expect(zoneWord('America/New_York')).toBe('ET')
    expect(zoneWord('Asia/Kolkata')).toBe('Asia/Kolkata')
  })
})
