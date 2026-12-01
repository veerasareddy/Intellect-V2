import { describe, expect, it } from 'vitest'
import { elapsedTone, formatElapsed, timeAgo } from './time'
describe('elapsed time', () => {
  it('formats seconds, minutes and hours', () => {
    expect(formatElapsed(38)).toBe('38s')
    expect(formatElapsed(303)).toBe('5m 03s')
    expect(formatElapsed(7500)).toBe('2h 05m')
    expect(formatElapsed(-4)).toBe('0s')
  })
  it('turns urgent the longer a trade runs', () => {
    expect([elapsedTone(30), elapsedTone(120), elapsedTone(600)]).toEqual(['good', 'warn', 'bad'])
  })
  it('says how long ago', () => {
    expect([timeAgo(0, 30_000), timeAgo(0, 660_000), timeAgo(0, 7_200_000), timeAgo(0, 200_000_000), timeAgo(10, 0)]).toEqual(['30s', '11m', '2h', '2d', 'now'])
  })
})
