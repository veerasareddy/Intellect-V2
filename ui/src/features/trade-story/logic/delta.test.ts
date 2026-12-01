import { describe, expect, it } from 'vitest'
import { formatDelta, spanText } from './delta'
describe('step gaps', () => {
  it('reads milliseconds, seconds, minutes and hours', () => {
    expect([0, 0.4, 38, 999.6, 1200, 125_000, 3_900_000].map(formatDelta)).toEqual(['+0 ms', '+0 ms', '+38 ms', '+1.00 s', '+1.20 s', '+2m 05s', '+1h 05m'])
  })
  it('gives a total without the plus sign', () => {
    expect(spanText(125_000)).toBe('2m 05s')
  })
})
