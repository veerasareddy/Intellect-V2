import { describe, expect, it } from 'vitest'
import { isBullish, optionSide, pnlTone } from './tone'
describe('tone', () => {
  it('reads the option side from the bias', () => {
    expect([isBullish('Bullish'), isBullish('bearish'), optionSide('bearish'), optionSide('call')]).toEqual([true, false, 'PUT', 'CALL'])
  })
  it('tones a result without calling zero a win', () => {
    expect([pnlTone(5), pnlTone(-1), pnlTone(0), pnlTone(null)]).toEqual(['good', 'bad', 'flat', 'none'])
  })
})
