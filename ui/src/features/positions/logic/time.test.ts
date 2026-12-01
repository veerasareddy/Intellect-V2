import { describe, expect, it } from 'vitest'
import { quoteAge, timeToClose } from './time'
describe('time to close', () => {
  it('reads hours, minutes, seconds, and Closed when the market is shut or time is up', () => {
    expect([timeToClose(11_520, true), timeToClose(725, true), timeToClose(45, true)]).toEqual(['3h 12m', '12m 05s', '45s'])
    expect([timeToClose(500, false), timeToClose(0, true), timeToClose(-5, true)]).toEqual(['Closed', 'Closed', 'Closed'])
  })
  it('colours a quote by its age: fresh under 2 s, ageing under 5 s, stale after', () => {
    expect(quoteAge(400)).toEqual({ text: '0.4s', tone: 'good' })
    expect(quoteAge(3200)).toEqual({ text: '3.2s', tone: 'warn' })
    expect(quoteAge(5000)).toEqual({ text: '5.0s', tone: 'bad' })
    expect(quoteAge(42_000).text).toBe('42s')
  })
})
