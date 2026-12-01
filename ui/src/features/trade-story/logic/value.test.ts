import { describe, expect, it } from 'vitest'
import type { StoryValue } from '@/data/decisions'
import { formatValue, gapBetween } from './value'
const f = (v: StoryValue): string => formatValue(v)
describe('formatValue', () => {
  it('writes money in its own currency, with a sign on request', () => {
    expect(f({ kind: 'money', amount: 1167.2, currency: 'USD', sign: true })).toBe('+$1,167.20')
    expect(f({ kind: 'money', amount: -975.2, currency: 'USD' })).toBe('-$975.20')
    expect(f({ kind: 'money', amount: 12, currency: 'EUR' })).toBe('€12.00')
  })
  it('writes numbers and percentages with the digits the engine asked for', () => {
    expect(f({ kind: 'number', value: 5980, digits: 0 })).toBe('5,980')
    expect(f({ kind: 'number', value: 0.5412, digits: 3 })).toBe('0.541')
    expect(f({ kind: 'percent', value: 25.319, digits: 1, sign: true })).toBe('+25.3%')
    expect(f({ kind: 'percent', value: 15, digits: 0 })).toBe('15%')
  })
  it('writes microseconds below a millisecond and a duration above it', () => {
    expect(f({ kind: 'duration_us', us: 100 })).toBe('100 µs')
    expect(f({ kind: 'duration_us', us: 2500 })).toBe('3 ms')
    expect(f({ kind: 'duration_ms', ms: 5000 })).toBe('5.00 s')
    expect(f({ kind: 'duration_ms', ms: 125_000 })).toBe('2m 05s')
  })
  it('passes text through', () => {
    expect(f({ kind: 'text', text: 'STRATEGY' })).toBe('STRATEGY')
  })
  it('measures the gap between two instants, and says nothing when one is missing', () => {
    expect(gapBetween('2026-11-29T15:00:00Z', '2026-11-29T15:00:05Z')).toBe('+5.00 s')
    expect(gapBetween(null, '2026-11-29T15:00:05Z')).toBeNull()
    expect(gapBetween('2026-11-29T15:00:05Z', '2026-11-29T15:00:00Z')).toBe('+0 ms')
  })
})
