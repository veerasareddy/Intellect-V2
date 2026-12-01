import { describe, expect, it } from 'vitest'
import { advance, createParticles } from './particles'

const sequence = (values: number[]) => {
  let i = 0
  return () => values[i++ % values.length] ?? 0
}

describe('particles', () => {
  it('creates the requested number inside the canvas', () => {
    const particles = createParticles(72, 800, 600, Math.random)
    expect(particles).toHaveLength(72)
    for (const p of particles) {
      expect(p.x).toBeGreaterThanOrEqual(0)
      expect(p.x).toBeLessThanOrEqual(800)
      expect(p.y).toBeLessThanOrEqual(600)
    }
  })

  it('is deterministic for a given random source', () => {
    const a = createParticles(3, 100, 100, sequence([0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7]))
    const b = createParticles(3, 100, 100, sequence([0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7]))
    expect(a).toEqual(b)
  })

  it('wraps around the edges instead of leaving the canvas', () => {
    const p = { x: 0.1, y: 99.9, vx: -0.25, vy: 0.25, radius: 1, alpha: 0.1, color: '#fff' }
    advance(p, 100, 100)
    expect(p.x).toBe(100)
    expect(p.y).toBe(0)
  })
})
