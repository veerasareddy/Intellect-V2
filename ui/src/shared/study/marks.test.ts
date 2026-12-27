import { describe, expect, it } from 'vitest'
import { instrumentMarks, optionMarks } from './marks'
import type { StudyFill, StudyView } from './view'

const fills: StudyFill[] = [
  { t: '2026-11-12T15:21:10.000Z', side: 'BUY', qty: 1, price: 2.4, instrumentPrice: 5912.4 },
  { t: '2026-11-12T15:21:40.000Z', side: 'BUY', qty: 1, price: 2.5, instrumentPrice: 5912.9 },
  { t: '2026-11-12T15:43:05.000Z', side: 'SELL', qty: 2, price: 3.1, instrumentPrice: 5920 },
]
const study = (over: Partial<StudyView> = {}): StudyView => ({
  zone: 'America/Chicago', fills, exit: { t: fills[2]?.t ?? '', price: 3.1 }, exitReason: 'TARGET', ...over,
} as StudyView)

describe('the buy and sell arrows of a trade study', () => {
  it('draws an arrow for every fill on the option chart at its own price, and writes nothing on the chart', () => {
    const marks = optionMarks(study())
    expect(marks.map((m) => [m.kind, m.price])).toEqual([['ENTRY', 2.4], ['ENTRY', 2.5], ['EXIT', 3.1]])
    expect(marks.every((m) => !('caption' in m))).toBe(true)
  })

  it('says the quantity, the price and the time to the second when pointed at, and for the last sell why the trade ended', () => {
    expect(optionMarks(study()).map((m) => m.title)).toEqual(['BUY 1 @ 2.40 at 09:21:10', 'BUY 1 @ 2.50 at 09:21:40', 'SELL 2 @ 3.10 at 09:43:05 · Target'])
  })

  it('gives no reason while the trade has not ended', () => {
    expect(optionMarks(study({ exit: null })).at(-1)?.title).toBe('SELL 2 @ 3.10 at 09:43:05')
  })

  it('draws the instrument’s arrows at the instrument price recorded at each fill', () => {
    expect(instrumentMarks(study()).map((m) => m.price)).toEqual([5912.4, 5912.9, 5920])
  })

  it('leaves out a fill whose instrument price was not recorded instead of guessing it', () => {
    const missing = study({ fills: [{ t: '2026-11-12T15:21:10.000Z', side: 'BUY', qty: 1, price: 2.4, instrumentPrice: null }, ...fills.slice(2)] })
    expect(instrumentMarks(missing).map((m) => m.kind)).toEqual(['EXIT'])
  })
})
