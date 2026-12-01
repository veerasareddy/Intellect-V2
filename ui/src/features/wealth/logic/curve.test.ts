import { describe, expect, it } from 'vitest'
import { wealthCurve } from './curve'
const stages = [
  { week: 1, phase: 'A', total: 100, actualEnd: 90 },
  { week: 2, phase: 'A', total: 200, actualEnd: null },
  { week: 3, phase: 'B', total: 400, actualEnd: null },
]
describe('wealthCurve', () => {
  it('needs at least two stages to draw a line', () => {
    expect(wealthCurve(stages.slice(0, 1), 1, 300, 100, 5)).toBeNull()
    expect(wealthCurve([], 1, 300, 100, 5)).toBeNull()
  })
  it('puts the highest total at the top padding and zero at the bottom padding', () => {
    const c = wealthCurve(stages, 1, 300, 100, 5)
    expect(c?.plan.split(' ').pop()).toBe('295.0,5.0')
    expect(c?.area.startsWith('5,95 ')).toBe(true)
  })
  it('stops the actual line at the stage reached, and marks it', () => {
    const c = wealthCurve(stages, 1, 300, 100, 5)
    expect(c?.actual.split(' ')).toHaveLength(1)
    expect(c?.marker?.x).toBe(5)
    expect(c?.marker?.y).toBeCloseTo(100 - 5 - (90 / 400) * 90, 6)
  })
  it('splits the plan into one band per phase, side by side with no gap', () => {
    const c = wealthCurve(stages, 1, 300, 100, 5)
    expect(c?.bands.map((b) => b.phase)).toEqual(['A', 'B'])
    const [a, b] = c?.bands ?? []
    expect((a?.x ?? 0) + (a?.width ?? 0)).toBeCloseTo(b?.x ?? NaN, 6)
  })
  it('marks the plan total when the stage has no actual yet, and nothing when the stage is unknown', () => {
    expect(wealthCurve(stages, 3, 300, 100, 5)?.marker?.y).toBe(5)
    expect(wealthCurve(stages, 9, 300, 100, 5)?.marker).toBeNull()
  })
})
