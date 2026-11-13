/**
 * Regression: Manual-page positions showed frozen prices as live
 * (operator report 2026-10-26). See positionFreshness.ts.
 */
import { describe, it, expect } from 'vitest'
import {
  POSITION_RETENTION_MS,
  resolveEmptyIbkrFrame,
  staleQuoteLabel,
  positionRowChanged,
} from '../components/manual-orders/positionFreshness'

describe('resolveEmptyIbkrFrame', () => {
  const rows = [{ con_id: 1, bid: 5.4 }]

  it('retains rows through a short blip', () => {
    const a = resolveEmptyIbkrFrame(rows, null, 1000)
    expect(a.show).toBe(rows)
    const b = resolveEmptyIbkrFrame(rows, a.retention, 1000 + POSITION_RETENTION_MS - 1)
    expect(b.show).toBe(rows)
  })

  it('stops retaining once the window has passed, however many empty frames arrive', () => {
    // Every 500 ms an empty frame — the old logic re-armed forever.
    let ret = resolveEmptyIbkrFrame(rows, null, 0).retention
    let last: unknown[] | null = rows
    for (let t = 500; t <= 10_000; t += 500) {
      const r = resolveEmptyIbkrFrame(rows, ret, t)
      ret = r.retention
      last = r.show
      if (last === null) break
    }
    expect(last).toBeNull()
  })
})

describe('staleQuoteLabel', () => {
  it('is empty for fresh or unknown-age quotes', () => {
    expect(staleQuoteLabel({ quote_stale: false, quote_age_sec: 1 })).toBe('')
    expect(staleQuoteLabel({ quote_stale: null, quote_age_sec: null })).toBe('')
    expect(staleQuoteLabel({})).toBe('')
  })
  it('names the age of a stale quote', () => {
    expect(staleQuoteLabel({ quote_stale: true, quote_age_sec: 42 })).toBe('STALE 42s')
    expect(staleQuoteLabel({ quote_stale: true, quote_age_sec: 300 })).toBe('STALE 5m')
    expect(staleQuoteLabel({ quote_stale: true, quote_age_sec: 7300 })).toBe('STALE 2h')
    expect(staleQuoteLabel({ quote_stale: true })).toBe('STALE')
  })
})

describe('positionRowChanged', () => {
  const base = { con_id: 1, bid: 0.8, ask: 0.85, quantity: 9, quote_stale: false, quote_age_sec: 1 }
  it('repaints when a quote goes stale without moving', () => {
    expect(positionRowChanged({ ...base, quote_stale: true, quote_age_sec: 20 }, base)).toBe(true)
  })
  it('does not repaint an unchanged fresh row', () => {
    expect(positionRowChanged({ ...base, quote_age_sec: 2 }, base)).toBe(false)
  })
})
