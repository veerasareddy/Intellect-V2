import { describe, expect, it } from 'vitest'
import { clockIn, clockSeconds, price, tickLabel } from './chartText'
describe('chart text', () => {
  it('shows New York time, whatever the market\'s zone or the viewer\'s (REQ-UI-047)', () => {
    expect(clockIn('2026-11-15T14:30:00.000Z')).toBe('09:30')
    expect(clockSeconds('2026-06-15T14:30:05.000Z')).toBe('10:30:05')
  })
  it('shows a missing price as a dash and keeps the currency', () => {
    expect(price(null, 'USD')).toBe('—')
    expect(price(2.1, 'USD')).toBe('$2.10')
  })
  it('names the day on a time label when the chart crosses into another session, and only then', () => {
    expect(tickLabel('2026-11-11T20:22:00Z', null)).toBe('15:22')
    expect(tickLabel('2026-11-11T20:40:00Z', '2026-11-11T20:22:00Z')).toBe('15:40')
    expect(tickLabel('2026-11-12T14:40:00Z', '2026-11-11T20:40:00Z')).toBe('Nov 12 09:40')
  })
})
