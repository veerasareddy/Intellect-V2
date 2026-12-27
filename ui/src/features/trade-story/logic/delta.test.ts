import { describe, expect, it } from 'vitest'
import { formatDelta, gapBetween, spanText } from './delta'
describe('step gaps', () => {
  it('reads milliseconds, seconds, minutes and hours', () => {
    expect([0, 0.4, 38, 999.6, 1200, 125_000, 3_900_000].map(formatDelta)).toEqual(['+0 ms', '+0 ms', '+38 ms', '+1.00 s', '+1.20 s', '+2m 05s', '+1h 05m'])
  })
  it('measures between two instants, never backwards, and nothing from a missing one', () => {
    expect(gapBetween('2026-11-29T15:00:00Z', '2026-11-29T15:00:05Z')).toBe('+5.00 s')
    expect(gapBetween(null, '2026-11-29T15:00:05Z')).toBeNull()
    expect(gapBetween('2026-11-29T15:00:05Z', '2026-11-29T15:00:00Z')).toBe('+0 ms')
  })
  it('gives a total without the plus sign', () => {
    expect(spanText(125_000)).toBe('2m 05s')
  })
})
