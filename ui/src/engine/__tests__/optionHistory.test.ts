import { describe, expect, it } from 'vitest'
import { historyOf, readiness, rulesFor } from '../optionHistory'
const DAY = 86_400_000
const BAR = 120_000
const OPEN = Date.UTC(2026, 10, 6, 14, 30)
const rules = { ...rulesFor(200, 10), windowStart: OPEN }
/** The 2-minute bars of the sessions that begin `days` days after the window opens, each of `n` bars. */
const sessions = (days: readonly number[], n = 195): number[] => days.flatMap((d) => Array.from({ length: n }, (_, i) => OPEN + d * DAY + i * BAR))
const FIVE = sessions([0, 3, 4, 5, 6])
const NOW = OPEN + 6 * DAY + 195 * BAR + 2 * BAR
describe('the history state of one contract, recomputed from its stored bars (REQ-MD-018)', () => {
  it('has nothing to say about a contract with no bars: UNFILLED', () => {
    expect(historyOf([], OPEN, NOW, rules)).toEqual({ state: 'UNFILLED', bars: 0, sessions: 0, reason: 'No bars yet.' })
  })
  it('is COMPLETE with the minimum bars, five sessions back, no hole and a current newest bar', () => {
    expect(historyOf(FIVE, OPEN, NOW, rules)).toEqual({ state: 'COMPLETE', bars: 975, sessions: 5, reason: null })
  })
  it('is FILLING below the minimum bars, and says how many it has', () => {
    const h = historyOf(sessions([6], 150), OPEN, NOW, rules)
    expect(h).toMatchObject({ state: 'FILLING', bars: 150, reason: '150 of 200 bars.' })
  })
  it('is LISTED_LATE below the minimum when the strike was listed after the window began, and COMPLETE once it has the minimum back to its listing', () => {
    const late = OPEN + 6 * DAY
    expect(historyOf(sessions([6], 142), late, NOW, rules)).toMatchObject({ state: 'LISTED_LATE', bars: 142 })
    expect(historyOf(sessions([6], 195), late, NOW, rules).state).toBe('LISTED_LATE')
    expect(historyOf([...sessions([6], 195), ...Array.from({ length: 10 }, (_, i) => OPEN + 6 * DAY + (195 + i) * BAR)], late, OPEN + 6 * DAY + 205 * BAR, rules).state).toBe('COMPLETE')
  })
  it('is GAPPED for a stretch with no bar inside a session, but not for the night or the weekend between sessions', () => {
    const hole = FIVE.filter((_, i) => i !== 500)
    expect(historyOf(hole, OPEN, NOW, rules)).toMatchObject({ state: 'GAPPED', reason: '1 hole in the bars.' })
    expect(historyOf(FIVE, OPEN, NOW, rules).state).toBe('COMPLETE')
  })
  it('is GAPPED when the newest bar is too old, because the feed has stopped', () => {
    expect(historyOf(FIVE, OPEN, NOW + 30 * 60_000, rules)).toMatchObject({ state: 'GAPPED', reason: 'The newest bar is 36 minutes old.' })
  })
  it('is not COMPLETE when the history does not reach back over the whole window, however many bars it has', () => {
    const short = sessions([4, 5, 6])
    expect(historyOf(short, OPEN, NOW, rules)).toMatchObject({ state: 'FILLING', sessions: 3, reason: 'History does not yet reach back over the whole window.' })
  })
})
describe('the readiness of an instrument (REQ-MD-022)', () => {
  it('counts COMPLETE over the fillable contracts, and leaves out the ones listed late or unavailable from the vendor', () => {
    expect(readiness(['COMPLETE', 'COMPLETE', 'FILLING', 'LISTED_LATE', 'LISTED_LATE', 'VENDOR_UNAVAILABLE'])).toEqual({ fillable: 3, complete: 2, pct: 66.7 })
  })
  it('is 100 only when every fillable contract is complete, and says nothing when none is fillable', () => {
    expect(readiness(['COMPLETE', 'LISTED_LATE']).pct).toBe(100)
    expect(readiness(['LISTED_LATE', 'VENDOR_UNAVAILABLE']).pct).toBeNull()
    expect(readiness([]).pct).toBeNull()
  })
  it('never counts a GAPPED or FILLING contract as ready', () => {
    expect(readiness(['GAPPED', 'FILLING', 'UNFILLED']).pct).toBe(0)
  })
})
