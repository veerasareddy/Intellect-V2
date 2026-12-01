import { describe, expect, it } from 'vitest'
import { clockIn, price, tickLabel, zoneAbbreviation } from './chartText'
describe('chart text', () => {
  it('shows a clock time in the zone asked for, not the viewer\'s', () => {
    expect(clockIn('2026-11-15T14:30:00.000Z', 'America/New_York')).toBe('09:30')
    expect(clockIn('2026-11-15T14:30:00.000Z', 'America/Chicago')).toBe('08:30')
    expect(clockIn('2026-11-15T14:30:00.000Z', 'Europe/London')).toBe('14:30')
  })
  it('names the zone', () => {
    expect(zoneAbbreviation('America/New_York', '2026-11-15T14:30:00.000Z')).toMatch(/E[SD]T/)
    expect(zoneAbbreviation('America/Chicago', '2026-11-15T14:30:00.000Z')).toMatch(/C[SD]T/)
  })
  it('shows a missing price as a dash and keeps the currency', () => {
    expect(price(null, 'USD')).toBe('—')
    expect(price(2.1, 'USD')).toBe('$2.10')
  })
  it('names the day on a time label when the chart crosses into another session, and only then', () => {
    const zone = 'America/New_York'
    expect(tickLabel('2026-11-11T20:22:00Z', zone, null)).toBe('15:22')
    expect(tickLabel('2026-11-11T20:40:00Z', zone, '2026-11-11T20:22:00Z')).toBe('15:40')
    expect(tickLabel('2026-11-12T14:40:00Z', zone, '2026-11-11T20:40:00Z')).toBe('Nov 12 09:40')
  })
})
