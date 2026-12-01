import { describe, expect, it } from 'vitest'
import { growthGeometry } from './growth'
describe('growthGeometry', () => {
  it('draws nothing for fewer than two values', () => {
    expect(growthGeometry([], 100, 50, 4)).toBeNull()
    expect(growthGeometry([5], 100, 50, 4)).toBeNull()
  })
  it('puts the lowest value at the bottom and the highest at the top', () => {
    const g = growthGeometry([10, 20], 100, 50, 4)
    expect(g?.baseline).toBe(46)
    expect(g?.last).toEqual({ x: 96, y: 4 })
  })
  it('draws a flat line in the middle band rather than dividing by zero', () => {
    const g = growthGeometry([7, 7, 7], 100, 50, 4)
    expect(g?.last.y).toBe(46)
    expect(g?.line.split(' ')).toHaveLength(3)
  })
})
