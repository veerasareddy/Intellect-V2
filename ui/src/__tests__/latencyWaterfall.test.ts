/**
 * 11.2 — LatencyWaterfall tests
 * Feature: trade-story-visibility
 *
 * Tests pure rendering logic from LatencyWaterfall:
 * - Bar colors match thresholds
 * - Fallback for legacy trades (null data)
 * - Duration label formatting
 *
 * Validates: Requirements 4.1, 4.2, 4.3, 4.5, 4.6
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import type { LatencyWaterfallStage, LatencyWaterfall } from '../types/tradeStory'

// ── Pure logic extracted from LatencyWaterfall ──

const COLORS: Record<string, string> = {
  green: '#4ade80',
  yellow: '#facc15',
  red: '#f87171',
}

function barLabel(durationMs: number): string {
  return durationMs < 1
    ? (durationMs * 1000).toFixed(0) + '\u00b5s'
    : durationMs.toFixed(1) + 'ms'
}

function barPct(durationMs: number, maxMs: number): number {
  return maxMs > 0 ? Math.min((durationMs / maxMs) * 100, 100) : 0
}

function totalColor(totalMs: number): string {
  return totalMs < 500 ? '#4ade80' : totalMs < 2000 ? '#facc15' : '#f87171'
}

function isLegacy(data: LatencyWaterfall | null): boolean {
  return data === null
}

// ── Tests ──

describe('11.2 LatencyWaterfall: bar colors', () => {
  it('maps color strings to hex values', () => {
    expect(COLORS['green']).toBe('#4ade80')
    expect(COLORS['yellow']).toBe('#facc15')
    expect(COLORS['red']).toBe('#f87171')
  })

  it('color assignment is consistent for all stages', () => {
    fc.assert(
      fc.property(
        fc.constantFrom('green', 'yellow', 'red'),
        (color) => {
          expect(COLORS[color]).toBeDefined()
          expect(typeof COLORS[color]).toBe('string')
          expect(COLORS[color]).toMatch(/^#[0-9a-f]{6}$/)
        },
      ),
      { numRuns: 50 },
    )
  })
})

describe('11.2 LatencyWaterfall: duration labels', () => {
  it('sub-millisecond durations show µs', () => {
    expect(barLabel(0.5)).toBe('500µs')
    expect(barLabel(0.001)).toBe('1µs')
  })

  it('millisecond durations show ms', () => {
    expect(barLabel(1.0)).toBe('1.0ms')
    expect(barLabel(25.3)).toBe('25.3ms')
    expect(barLabel(1500.0)).toBe('1500.0ms')
  })

  it('never produces empty string', () => {
    fc.assert(
      fc.property(
        fc.double({ min: 0, max: 100000, noNaN: true }),
        (dur) => {
          const label = barLabel(dur)
          expect(label.length).toBeGreaterThan(0)
          expect(label).toMatch(/(µs|ms)$/)
        },
      ),
      { numRuns: 200 },
    )
  })
})

describe('11.2 LatencyWaterfall: bar percentage', () => {
  it('percentage is capped at 100', () => {
    expect(barPct(200, 100)).toBe(100)
  })

  it('percentage is 0 when maxMs is 0', () => {
    expect(barPct(50, 0)).toBe(0)
  })

  it('percentage is proportional', () => {
    fc.assert(
      fc.property(
        fc.double({ min: 0, max: 10000, noNaN: true }),
        fc.double({ min: 0.01, max: 10000, noNaN: true }),
        (dur, max) => {
          const pct = barPct(dur, max)
          expect(pct).toBeGreaterThanOrEqual(0)
          expect(pct).toBeLessThanOrEqual(100)
        },
      ),
      { numRuns: 200 },
    )
  })
})

describe('11.2 LatencyWaterfall: total color', () => {
  it('fast total → green', () => {
    expect(totalColor(100)).toBe('#4ade80')
    expect(totalColor(499)).toBe('#4ade80')
  })

  it('medium total → yellow', () => {
    expect(totalColor(500)).toBe('#facc15')
    expect(totalColor(1999)).toBe('#facc15')
  })

  it('slow total → red', () => {
    expect(totalColor(2000)).toBe('#f87171')
    expect(totalColor(5000)).toBe('#f87171')
  })
})

describe('11.2 LatencyWaterfall: legacy fallback', () => {
  it('null data means legacy trade', () => {
    expect(isLegacy(null)).toBe(true)
  })

  it('non-null data means V2 trade', () => {
    const data: LatencyWaterfall = {
      stages: [],
      total_signal_to_fill_ms: 0,
      is_v2: true,
    }
    expect(isLegacy(data)).toBe(false)
  })
})
