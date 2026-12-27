import { describe, expect, it } from 'vitest'
import type { TradeStudy } from '@/data/tradeStudy'
import { instrumentMarks, optionMarks } from './marks'
const fills: TradeStudy['fills'] = [
  { t: '2026-11-12T15:21:10.000Z', side: 'BUY', qty: 1, option_price: 2.4, underlying_price: 5912.4 },
  { t: '2026-11-12T15:21:40.000Z', side: 'BUY', qty: 1, option_price: 2.5, underlying_price: 5912.9 },
  { t: '2026-11-12T15:43:05.000Z', side: 'SELL', qty: 2, option_price: 3.1, underlying_price: 5920 },
]
const study = (over: Partial<TradeStudy> = {}): TradeStudy => ({
  trade_id: 'S1', symbol: 'SPX', contract_id: 'c', contract_label: 'SPX 5955C', currency: 'USD', zone: 'America/Chicago', direction: 'CALL', qty: 2, strategy: 'spx_oss_2m', exit_reason: 'TARGET', pnl: 140, return_pct: 29.2,
  entry: { t: fills[0]?.t ?? '', option_price: 2.45 }, exit: { t: fills[2]?.t ?? '', option_price: 3.1 }, fills,
  underlying: { frame: '15m', covered: true, bars: {} as TradeStudy['underlying']['bars'] }, option: { frame: '2m', covered: true, bars: {} as TradeStudy['option']['bars'] },
  how: { by_hand: false, scanner: 'spx_oss_call_2m', trigger: 'ema_cross', vog: 'GO', shield: 'DAY', target_pct: 25 }, ...over,
})
describe('the buy and sell arrows of a trade study', () => {
  it('draws an arrow for every fill on the option chart at its own price, and writes nothing on the chart', () => {
    const marks = optionMarks(study())
    expect(marks.map((m) => [m.kind, m.price])).toEqual([['ENTRY', 2.4], ['ENTRY', 2.5], ['EXIT', 3.1]])
    expect(marks.every((m) => !('caption' in m))).toBe(true)
  })
  it('says the quantity, the price and the time to the second when pointed at, and for the last sell why the trade ended', () => {
    const marks = optionMarks(study())
    expect(marks.map((m) => m.title)).toEqual(['BUY 1 @ 2.40 at 10:21:10 ET', 'BUY 1 @ 2.50 at 10:21:40 ET', 'SELL 2 @ 3.10 at 10:43:05 ET · Target'])
  })
  it('draws the instrument\'s arrows at the instrument price recorded at each fill', () => {
    expect(instrumentMarks(study()).map((m) => m.price)).toEqual([5912.4, 5912.9, 5920])
  })
  it('leaves out a fill whose instrument price was not recorded instead of guessing it', () => {
    const missing = study({ fills: [{ t: '2026-11-12T15:21:10.000Z', side: 'BUY', qty: 1, option_price: 2.4, underlying_price: null }, ...fills.slice(2)] })
    expect(instrumentMarks(missing).map((m) => m.kind)).toEqual(['EXIT'])
  })
})
