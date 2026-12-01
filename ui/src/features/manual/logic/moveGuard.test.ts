import { describe, expect, it } from 'vitest'
import { movedMoreThanOneTick } from './moveGuard'
describe('movedMoreThanOneTick (REQ-UI-019)', () => {
  it('allows no move and a move of exactly one tick, in either direction', () => {
    expect(movedMoreThanOneTick(2.1, 2.1, 0.05)).toBe(false)
    expect(movedMoreThanOneTick(2.1, 2.15, 0.05)).toBe(false)
    expect(movedMoreThanOneTick(2.1, 2.05, 0.05)).toBe(false)
  })
  it('stops at more than one tick, in either direction', () => {
    expect(movedMoreThanOneTick(2.1, 2.2, 0.05)).toBe(true)
    expect(movedMoreThanOneTick(2.1, 2.0, 0.05)).toBe(true)
    expect(movedMoreThanOneTick(2.1, 2.16, 0.05)).toBe(true)
  })
  it('is not fooled by floating-point noise on a move of exactly one tick', () => {
    expect(movedMoreThanOneTick(0.1, 0.2, 0.1)).toBe(false)
    expect(movedMoreThanOneTick(1.1, 1.2, 0.1)).toBe(false)
  })
  it('treats any change as too much when the tick is unknown', () => {
    expect(movedMoreThanOneTick(2.1, 2.1, 0)).toBe(false)
    expect(movedMoreThanOneTick(2.1, 2.11, 0)).toBe(true)
  })
})
