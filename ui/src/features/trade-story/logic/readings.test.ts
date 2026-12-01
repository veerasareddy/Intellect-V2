import { describe, expect, it } from 'vitest'
import { readings } from './readings'
describe('the indicator readings behind a decision', () => {
  it('reads the bars, the EMAs, Moxy as arrows and the Heikin-Ashi count', () => {
    expect(readings({ indicators: { bars: 815, ema8: 1.5, ema21: 0.834, ema50: 0.53, momBull: true, accelUp: true, aboveZero: true, ha: '2/2 bull' } })).toEqual({ bars: 815, ema: '1.50 / 0.83 / 0.53', moxy: 'M↑ A↑ Z+', ha: '2/2 bull' })
    expect(readings({ indicators: { bars: 791, ema8: 2, ema21: 1.9, ema50: 2.1, momBull: false, accelUp: true, aboveZero: false, ha: '0/2 bull' } }).moxy).toBe('M↓ A↑ Z−')
  })
  it('shows a dash for what the engine did not have, never a zero', () => {
    expect(readings({ indicators: {} })).toEqual({ bars: null, ema: '—', moxy: '—', ha: '—' })
    expect(readings({ indicators: { bars: 173, ema8: null, ema21: null, ema50: null, momBull: null, accelUp: null, aboveZero: null } })).toEqual({ bars: 173, ema: '—', moxy: '—', ha: '—' })
    expect(readings({ indicators: { ema8: 1, ema21: Number.NaN, ema50: 3 } }).ema).toBe('—')
  })
})
