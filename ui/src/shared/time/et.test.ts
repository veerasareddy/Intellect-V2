import { describe, expect, it } from 'vitest'
import { etClock, etClock12, etClockMs, etDate, etDateBefore, etDateTime } from './et'
describe('New York dates', () => {
  it('uses the New York day, not the UTC day', () => {
    // 2026-11-30 02:30 UTC is still 21:30 on 11-29 in New York (EST, UTC-5).
    expect(etDate(Date.UTC(2026, 10, 30, 2, 30))).toBe('2026-11-29')
  })
  it('crosses the daylight-saving change correctly', () => {
    // 2026-03-08 06:30 UTC is 01:30 EST; two hours later it is 03:30 EDT, the same New York day.
    expect(etDate(Date.UTC(2026, 2, 8, 6, 30))).toBe('2026-03-08')
    expect(etDate(Date.UTC(2026, 2, 8, 8, 30))).toBe('2026-03-08')
  })
  it('counts days back from the New York date', () => {
    expect(etDateBefore(Date.UTC(2026, 10, 30, 17, 0), 7)).toBe('2026-11-23')
  })
})
describe('New York clock', () => {
  it('shows the time with its zone', () => {
    expect(etClock('2026-11-29T15:04:05Z')).toBe('10:04:05 ET')
    expect(etClock('2026-07-01T04:00:00Z')).toBe('00:00:00 ET')
  })
  it('shows a dash for a missing or invalid time', () => {
    expect([etClock(null), etClock(undefined), etClock('nonsense')]).toEqual(['—', '—', '—'])
  })
})
describe('New York date and time', () => {
  it('shows the day and the time with the zone', () => {
    expect(etDateTime('2026-11-29T19:50:00Z')).toBe('Nov 29, 14:50 ET')
    expect(etDateTime('2026-11-30T05:05:00Z')).toBe('Nov 30, 00:05 ET')
    expect(etDateTime('2026-11-29T19:50:00Z', { zone: false })).toBe('Nov 29, 14:50')
  })
  it('shows a dash for a missing time', () => {
    expect([etDateTime(null), etDateTime('x')]).toEqual(['—', '—'])
  })
})
describe('New York clock with milliseconds', () => {
  it('shows the milliseconds and the zone', () => {
    expect(etClockMs('2026-11-29T15:04:05.318Z')).toBe('10:04:05.318 ET')
    expect(etClockMs('2026-07-01T04:00:00.007Z')).toBe('00:00:00.007 ET')
  })
  it('shows a dash for a missing time', () => {
    expect([etClockMs(null), etClockMs('x')]).toEqual(['—', '—'])
  })
})
describe('New York clock on twelve hours', () => {
  const at = (isoUtc: string) => etClock12(Date.parse(isoUtc))
  it('names morning, noon, midnight and evening', () => {
    expect(at('2026-11-16T14:30:05Z')).toBe('09:30:05 AM ET')
    expect(at('2026-11-16T17:00:00Z')).toBe('12:00:00 PM ET')
    expect(at('2026-11-16T05:05:09Z')).toBe('12:05:09 AM ET')
    expect(at('2026-11-16T23:15:00Z')).toBe('06:15:00 PM ET')
    expect(at('2026-07-15T13:30:00Z')).toBe('09:30:00 AM ET')
  })
})
