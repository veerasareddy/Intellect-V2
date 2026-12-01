import { describe, expect, it } from 'vitest'
import type { StrikeList } from '@/data/strikes'
import { nearest, onSide, optionLabel, stateText, stepOf } from './strikes'
const row = (strike: number, side: 'CALL' | 'PUT', state: StrikeList['strikes'][number]['state'] = 'COMPLETE') => ({ contract_id: `X:${String(strike)}:${side}`, strike, side, state, bars: 900 })
const list: StrikeList = { symbol: 'SPX', currency: 'USD', zone: 'America/New_York', atm: 5955, min_bars: 200, instruments: ['SPX'], strikes: [row(5945, 'CALL'), row(5950, 'CALL'), row(5955, 'CALL'), row(5960, 'CALL'), row(5950, 'PUT'), row(5955, 'PUT', 'LISTED_LATE')] }
describe('choosing a strike for the chart', () => {
  it('lists one side and starts on the strike nearest the money', () => {
    expect(onSide(list, 'PUT').map((s) => s.strike)).toEqual([5950, 5955])
    expect(nearest(list, 'CALL')?.strike).toBe(5955)
    expect(nearest({ ...list, strikes: [] }, 'CALL')).toBeNull()
  })
  it('finds the gap between strikes and marks the money and an incomplete history in the label', () => {
    expect(stepOf(list)).toBe(5)
    expect(optionLabel(row(5955, 'CALL'), 5955, 5)).toBe('5955 (at the money)')
    expect(optionLabel(row(5960, 'CALL'), 5955, 5)).toBe('5960')
    expect(optionLabel(row(5955, 'PUT', 'LISTED_LATE'), 5955, 5)).toBe('5955 (at the money) · listed late')
    expect(stateText('LISTED_LATE')).toContain('less history')
  })
})
