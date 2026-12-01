import { describe, expect, it } from 'vitest'
import { marketClock } from './marketClock'

// 2026-11-16 is a Monday. In November New York is UTC-5, so 14:30Z is 09:30 ET.
const at = (isoUtc: string) => marketClock(new Date(isoUtc))

describe('marketClock', () => {
  it('is open from 09:30 to 16:00 ET on a weekday', () => {
    expect(at('2026-11-16T14:29:59Z').status).toBe('PRE-MARKET')
    expect(at('2026-11-16T14:30:00Z')).toMatchObject({ status: 'MARKET OPEN', tone: 'open' })
    expect(at('2026-11-16T20:59:59Z').status).toBe('MARKET OPEN')
    expect(at('2026-11-16T21:00:00Z').status).toBe('AFTER-HOURS')
  })

  it('runs pre-market from 04:00 and after-hours until 20:00', () => {
    expect(at('2026-11-16T08:59:59Z').status).toBe('MARKET CLOSED')
    expect(at('2026-11-16T09:00:00Z')).toMatchObject({ status: 'PRE-MARKET', tone: 'extended' })
    expect(at('2026-11-17T00:59:59Z').status).toBe('AFTER-HOURS')
    expect(at('2026-11-17T01:00:00Z').status).toBe('MARKET CLOSED')
  })

  it('is closed all weekend', () => {
    expect(at('2026-11-14T17:00:00Z')).toMatchObject({ status: 'WEEKEND', tone: 'closed' })
    expect(at('2026-11-15T17:00:00Z').status).toBe('WEEKEND')
  })

  it('formats the time on a 12-hour clock in Eastern time', () => {
    expect(at('2026-11-16T14:30:05Z').time).toBe('09:30:05 AM ET')
    expect(at('2026-11-16T17:00:00Z').time).toBe('12:00:00 PM ET')
    expect(at('2026-11-16T05:05:09Z').time).toBe('12:05:09 AM ET')
    expect(at('2026-11-16T23:15:00Z').time).toBe('06:15:00 PM ET')
  })

  it('follows daylight saving time', () => {
    // 2026-07-15 is in EDT (UTC-4): 13:30Z is 09:30 ET.
    expect(at('2026-07-15T13:30:00Z').status).toBe('MARKET OPEN')
  })
})
