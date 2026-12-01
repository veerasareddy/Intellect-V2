import { describe, expect, it } from 'vitest'
import type { Preview } from '@/data/studioPublish'
import { conditionText, funnel, gateText, headline, OUTCOME_TEXT, share, skipText } from './previewText'
const preview = (kind: Preview['kind'], counts: Record<string, number>, sessions = 5): Preview => ({
  engine: 'REPLAY', label: 'SIMULATED', kind, draft_hash: 'abc', sessions, from: '2026-11-06T14:30:00.000Z', to: '2026-11-12T15:40:00.000Z',
  counts: Object.entries(counts).map(([key, count]) => ({ key, count })), samples: [], samples_total: 0, skipped: [], conditions: [], notes: [],
})
describe('what a preview says', () => {
  it('says how many times a scanner fired, with the right singular', () => {
    expect(headline(preview('SCANNER', { moments: 800, fired: 8 }))).toBe('It would have fired 8 times in the last 5 sessions.')
    expect(headline(preview('SCANNER', { moments: 800, fired: 1 }, 1))).toBe('It would have fired 1 time in the last 1 session.')
    expect(headline(preview('SCANNER', { moments: 800, fired: 0 }))).toBe('It would not have fired in the last 5 sessions.')
  })
  it('says how many trades a strategy would have entered from how many signals, counting a bypassed strike check as an entry', () => {
    expect(headline(preview('STRATEGY', { heard: 26, ENTRY: 2, BYPASSED: 1 }))).toBe('It would have entered 3 trades in the last 5 sessions, from 26 signals.')
    expect(headline(preview('STRATEGY', { heard: 1, ENTRY: 0 }))).toBe('It would not have entered a trade in the last 5 sessions. It heard 1 signal.')
    expect(headline(preview('STRATEGY', { heard: 0 }))).toContain('did not fire')
  })
  it('lists the steps a scanner went through, and for a strategy only the steps something reached', () => {
    expect(funnel(preview('SCANNER', { moments: 815, passed: 8, cooled: 0, fired: 8 })).map((l) => `${String(l.count)} ${l.text}`)).toEqual(['815 moments judged', '8 with every condition true', '0 held back by the cooldown', '8 fired'])
    expect(funnel(preview('STRATEGY', { heard: 26, OUTSIDE_WINDOW: 3, COOLING: 0, NO_GO: 19, ENTRY: 2 })).map((l) => `${String(l.count)} ${l.text}`)).toEqual(['26 signals heard', '3 outside its trade windows', '19 strike check said no-go', '2 would enter'])
  })
  it('has words for every outcome and every reason a moment is skipped, and shows an unknown code as it came', () => {
    for (const text of Object.values(OUTCOME_TEXT)) expect(text.length).toBeGreaterThan(3)
    expect(skipText('FRAME_NOT_BUILT')).toContain('30m, 1h or 1d')
    expect(skipText('SOMETHING_NEW')).toBe('SOMETHING_NEW')
    expect(gateText('only_if')).toBe('Market check')
    expect(gateText('confirm')).toBe('Strike check')
  })
  it('names a condition by its catalogue label and what it looks at, the option strike in words', () => {
    const t = { gate: 'signal', path: [0], type: 'price_move', on: 'STRIKE', frame: '2m', pass: 1, fail: 2, skip: 3, not_evaluated: 0 }
    expect(conditionText(t, () => 'Price move in points', 'STRIKE')).toBe('Price move in points · the option strike · 2m')
    expect(conditionText({ ...t, on: 'ES', frame: '5m' }, () => 'Price move in points', 'STRIKE')).toBe('Price move in points · ES · 5m')
  })
  it('shows a share as a whole percent, and a dash when nothing was judged', () => {
    expect(share(1, 3)).toBe('33%')
    expect(share(0, 0)).toBe('—')
  })
})
