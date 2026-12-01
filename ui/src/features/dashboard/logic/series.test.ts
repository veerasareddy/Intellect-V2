import { describe, expect, it } from 'vitest'
import type { Delta50Leg, SymbolInfo } from '@/data/health'
import { reasonFor } from './deltaReason'
import { MAX_SAMPLES, appendPoint } from './flowSeries'
import { orderSymbols } from './prices'
import { groupCandles, candleFreshness } from './candles'

const point = (ts: string, calls = 1) => ({ ts, calls, puts: 1, net: calls - 1 })
const info = (extra: Partial<SymbolInfo> = {}): SymbolInfo => ({ chain_loaded: true, greeks_count: 10, strikes: 41, ...extra })
const leg = (status: string): Delta50Leg => ({ status, strike: 5950 })

describe('appendPoint', () => {
  it('adds a new point, and replaces the last one when the timestamp repeats', () => {
    const one = appendPoint([], point('a'))
    expect(appendPoint(one, point('b'))).toHaveLength(2)
    expect(appendPoint(one, point('a', 9))).toEqual([point('a', 9)])
  })

  it('keeps only the newest 300 points', () => {
    let history = [] as ReturnType<typeof appendPoint>
    for (let i = 0; i < MAX_SAMPLES + 25; i++) history = appendPoint(history, point(String(i)))
    expect(history).toHaveLength(MAX_SAMPLES)
    expect(history[0]?.ts).toBe('25')
  })
})

describe('orderSymbols', () => {
  it('puts known symbols in the fixed order, then the rest alphabetically', () => {
    expect(orderSymbols(['IWM', 'ZZZ', 'ES', 'AAA', 'SPX', 'VIX'])).toEqual(['ES', 'SPX', 'VIX', 'IWM', 'AAA', 'ZZZ'])
  })
})

describe('reasonFor', () => {
  it('names the leg status in words', () => {
    expect(reasonFor(leg('no_chain'), info())).toBe('No chain loaded')
    expect(reasonFor(leg('stale_greeks'), info())).toBe('Stale greeks (>120s)')
    expect(reasonFor(leg('approx'), info())).toBe('Approx Δ50')
  })

  it('says Outside RTH when the session is closed, whatever the leg says', () => {
    expect(reasonFor(leg('no_chain'), info({ session_active: false }))).toBe('Outside RTH')
    expect(reasonFor(leg('outside_rth'), info())).toBe('Outside RTH')
  })

  it('falls back to waiting when nothing is known', () => {
    expect(reasonFor(undefined, info())).toBe('Waiting for live ATM greeks')
    expect(reasonFor(leg('something_new'), info())).toBe('Waiting for live ATM greeks')
  })
})

describe('candles', () => {
  const row = (symbol: string, timeframe: string, bars = 10, ok = true) => ({ symbol, timeframe, bars, ok })

  it('groups by symbol, orders timeframes small to large, and drops symbols with no rows', () => {
    const groups = groupCandles([row('SPX', '10 mins'), row('ES', '1 hour'), row('ES', '1 min'), row('XYZ', '1 min')], ['ES', 'SPX', 'QQQ'])
    expect(groups.map((g) => g.symbol)).toEqual(['ES', 'SPX'])
    expect(groups[0]?.rows.map((r) => r.timeframe)).toEqual(['1 min', '1 hour'])
  })

  it('uses a default symbol list until the registry loads', () => {
    expect(groupCandles([row('GLD', '1 min')], []).map((g) => g.symbol)).toEqual(['GLD'])
  })

  it('colours a row by the backend flag only: none, stale or fresh', () => {
    expect(candleFreshness({ bars: 0, ok: true })).toBe('none')
    expect(candleFreshness({ bars: 5, ok: false })).toBe('stale')
    expect(candleFreshness({ bars: 5, ok: true })).toBe('fresh')
  })
})
