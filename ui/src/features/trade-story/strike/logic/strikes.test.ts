import { describe, expect, it } from 'vitest'
import type { StrikeHistory, Strikes } from '@/contract/types'
import { onSide, optionLabel, starting, stateText } from './strikes'

const row = (strike: string, side: StrikeHistory['side'], state: StrikeHistory['state'] = 'COMPLETE'): StrikeHistory => ({ contract_id: `X:${strike}:${side}`, strike, side, state, bars: 900 })
const list: Strikes = {
  symbol: 'SPX', currency: 'USD', zone: 'America/New_York', atm_strike: '5955.00', min_bars: 200, instruments: ['SPX'],
  strikes: [row('5945', 'CALL'), row('5950', 'CALL'), row('5955', 'CALL'), row('5950', 'PUT'), row('5955', 'PUT', 'LISTED_LATE')],
}

describe('choosing a strike for the chart', () => {
  it('lists one side and starts on the strike the engine calls at the money', () => {
    expect(onSide(list, 'PUT').map((s) => s.strike)).toEqual(['5950', '5955'])
    expect(starting(list, 'CALL')?.strike).toBe('5955')
    expect(starting(list, 'PUT')?.strike).toBe('5955')
  })

  it('starts on the first strike while the engine names none at the money, and on nothing without strikes', () => {
    expect(starting({ ...list, atm_strike: null }, 'CALL')?.strike).toBe('5945')
    expect(starting({ ...list, strikes: [] }, 'CALL')).toBeNull()
  })

  it('marks the money and an incomplete history in the label', () => {
    expect(optionLabel(row('5955', 'CALL'), '5955.00')).toBe('5955 (at the money)')
    expect(optionLabel(row('5950', 'CALL'), '5955.00')).toBe('5950')
    expect(optionLabel(row('560.50', 'CALL'), null)).toBe('560.5')
    expect(optionLabel(row('5955', 'PUT', 'LISTED_LATE'), '5955')).toBe('5955 (at the money) · listed late')
    expect(optionLabel(row('5955', 'PUT', 'VENDOR_UNAVAILABLE'), null)).toBe('5955 · vendor unavailable')
    expect(stateText('LISTED_LATE')).toContain('less history')
  })
})
