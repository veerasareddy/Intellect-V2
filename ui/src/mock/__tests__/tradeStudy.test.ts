import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Portfolio from '../portfolio'
import type * as Study from '../tradeStudy'
let portfolioWire: typeof Portfolio.portfolioWire
let studyWire: typeof Study.studyWire
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ portfolioWire } = await import('../portfolio'))
  ;({ studyWire } = await import('../tradeStudy'))
})
const firstTrade = (): string => portfolioWire().trades[0]?.trade_id ?? ''
describe('a closed trade laid out to learn from', () => {
  it('has a study for every closed trade in the Portfolio log, and none for a trade that does not exist', () => {
    expect(portfolioWire().trades.length).toBeGreaterThan(0)
    for (const t of portfolioWire().trades) expect(studyWire(t.trade_id), t.trade_id).not.toBeNull()
    expect(studyWire('SNOPE00')).toBeNull()
  })
  it('draws the instrument on 15-minute bars with a Hull moving average, every line as long as the candles', () => {
    const u = studyWire(firstTrade())?.underlying
    expect(u?.frame).toBe('15m')
    const n = u?.bars.bars.length ?? -1
    expect([u?.bars.ha.length, u?.bars.hma['21']?.length]).toEqual([n, n])
    expect(u?.bars.hma['21']?.some((v) => v !== null)).toBe(true)
  })
  it('draws the option on 2-minute bars with the Manual page\'s standard lines, every line as long as the candles', () => {
    const o = studyWire(firstTrade())?.option
    expect(o?.frame).toBe('2m')
    const n = o?.bars.bars.length ?? -1
    expect(Object.values(o?.bars.ema ?? {}).map((e) => e.length)).toEqual([n, n, n, n])
    expect([o?.bars.sma18.length, o?.bars.vwap.length, o?.bars.ha.length, o?.bars.moxy.points.length]).toEqual([n, n, n, n])
  })
  it('records the buy before the sell, with the fill prices and the result the Portfolio log shows', () => {
    const t = portfolioWire().trades[0]
    const s = studyWire(firstTrade())
    expect(Date.parse(s?.entry.t ?? '')).toBeLessThanOrEqual(Date.parse(s?.exit.t ?? ''))
    expect([s?.entry.option_price, s?.exit.option_price, s?.pnl]).toEqual([t?.entry_price, t?.exit_price, t?.pnl])
  })
  it('lists every fill in order with the price of the option and of the instrument at that moment, bought quantity equal to sold quantity', () => {
    const t = portfolioWire().trades[0]
    const s = studyWire(firstTrade())
    const fills = s?.fills ?? []
    expect(fills[0]?.side).toBe('BUY')
    expect(fills[fills.length - 1]?.side).toBe('SELL')
    expect(fills.map((f) => Date.parse(f.t))).toEqual([...fills.map((f) => Date.parse(f.t))].sort((a, b) => a - b))
    const qty = (side: string): number => fills.filter((f) => f.side === side).reduce((n, f) => n + f.qty, 0)
    expect([qty('BUY'), qty('SELL')]).toEqual([t?.qty, t?.qty])
    expect(fills.every((f) => f.option_price > 0 && f.underlying_price !== null && f.underlying_price > 0)).toBe(true)
  })
  it('says how the trade was taken', () => {
    const how = studyWire(firstTrade())?.how
    expect(typeof how?.by_hand).toBe('boolean')
    expect(how?.by_hand === true || how?.scanner !== null).toBe(true)
  })
})
