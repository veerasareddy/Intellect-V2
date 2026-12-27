import { describe, expect, it } from 'vitest'
import type { OpenSpread } from '@/data/spreads'
import { isPaused, nearestCushion } from './book'
const leg = (side: 'BUY' | 'SELL', pts: number | null, em: number | null): OpenSpread['legs'][number] => ({ contract_id: `${side}${String(pts)}`, label: 'x', short: 'x', side, right: 'P', strike: 1, qty: 1, fill_px: 1, bid: 1, ask: 1, mid: 1, pnl: 0, cushion_pts: pts, cushion_em: em })
describe('the nearest short strike of a spread', () => {
  it('takes the closest short leg and ignores long legs', () => {
    expect(nearestCushion([leg('SELL', 20, 1.2), leg('BUY', 2, 0.1), leg('SELL', 11.6, 0.6)])).toEqual({ pts: 11.6, em: 0.6 })
  })
  it('keeps a breached strike (negative) as the nearest', () => {
    expect(nearestCushion([leg('SELL', -3, -0.2), leg('SELL', 8, 0.5)])).toEqual({ pts: -3, em: -0.2 })
  })
  it('gives nothing when no short leg has a figure', () => {
    expect(nearestCushion([leg('BUY', 5, 0.3), leg('SELL', null, null)])).toBeNull()
    expect(nearestCushion([])).toBeNull()
  })
})
it('rests the exit rules while a spread closes and in a dry run, and never otherwise', () => {
  expect(isPaused({ state: 'EXITING', book: 'PAPER' })).toBe(true)
  expect(isPaused({ state: 'OPEN', book: 'DRY' })).toBe(true)
  expect(isPaused({ state: 'OPEN', book: 'PAPER' })).toBe(false)
})
