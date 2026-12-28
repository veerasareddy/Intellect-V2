import { describe, expect, it } from 'vitest'
import type { InstrumentSession } from '@/contract/types'
import { NOTHING, totals } from '../testData'
import { books, timeLeft } from './session'

const one = (id: string, state: InstrumentSession['state'], close: string | null = '2027-03-10T16:00:00-05:00'): InstrumentSession =>
  ({ id, state, reason: null, open: null, close, next_open: null })
const at = (now: string, ...instruments: InstrumentSession[]) => timeLeft({ now, instruments })

describe('time left', () => {
  it('is counted to the earliest close of the traded instruments that are open', () => {
    expect(at('2027-03-10T12:48:00-05:00', one('SPX', 'OPEN'), one('SPY', 'OPEN', '2027-03-10T13:00:00-05:00'), one('VIX', 'OPEN', '2027-03-10T12:50:00-05:00')))
      .toEqual({ text: '12m 00s', open: true })
    expect(at('2027-03-10T12:00:00-05:00', one('SPX', 'OPEN')).text).toBe('4h 00m')
    expect(at('2027-03-10T15:59:15-05:00', one('SPX', 'OPEN')).text).toBe('45s')
    expect(at('2027-03-10T16:00:05-05:00', one('SPX', 'OPEN')).text).toBe('0s')
  })

  it('is closed only when every traded instrument is closed, and unknown is never closed', () => {
    expect(at('2027-03-10T17:00:00-05:00', one('SPX', 'CLOSED'), one('SPY', 'CLOSED'))).toEqual({ text: 'Closed', open: false })
    expect(at('2027-03-10T10:00:00-05:00', one('SPX', 'CLOSED'), one('SPY', 'UNKNOWN')).text).toBe('—')
    expect(at('2027-03-10T10:00:00-05:00', one('VIX', 'CLOSED')).text).toBe('—')
    expect(timeLeft(undefined)).toEqual({ text: '—', open: false })
  })
})

describe('books', () => {
  const t = totals()
  const named = (real: typeof t, dry_run: typeof t) => books({ real, dry_run }).map((b) => b.label)

  it('are never added: a dry run has its own row beside the broker’s', () => {
    expect(named(t, t)).toEqual(['At the broker', 'Dry run'])
    expect(named(NOTHING, t)).toEqual(['Dry run'])
    expect(named(t, NOTHING)).toEqual([null])
    expect(named(NOTHING, NOTHING)).toEqual([null])
    expect(named(totals({ positions: 0 }), t)).toEqual(['At the broker', 'Dry run'])
  })
})
