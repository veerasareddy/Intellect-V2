import { describe, expect, it } from 'vitest'
import type { ChartBars, ChainOption, OptionChain } from '@/contract/types'
import { ageNow, atStrike, chartOf, inTheMoney, shadedNote, sourceLine, vixRing } from './market'

const option = (contract_id: string): ChainOption => ({ contract_id, bid: '1.10', ask: '1.40', mid: '1.25', delta: '0.50', gamma: null, theta: null, vega: null, iv: '0.155', age_ms: 200, moxy: null })
const chain: OptionChain = { symbol: 'SPX', expiry: '20270310', spot: '6006.14', atm_strike: '6005.00', quality: 'LIVE', greeks_age_ms: 34000, strikes: [{ strike: '6005.00', call: option('c'), put: null }] }

const bars: ChartBars = {
  symbol: 'SPX', contract_id: 'c', tf: '2m',
  bars: [{ start: 'a', open: '1.0', high: '2.0', low: '0.5', close: '1.5' }, { start: 'b', open: '1.5', high: '1.6', low: '1.4', close: '1.55' }, { start: 'c', open: '1', high: '1', low: '1', close: '1' }],
  origins: ['vendor_hist', 'snapshot', 'live'],
  heikin_ashi: [{ open: '1.1', high: '2.0', low: '0.5', close: '1.2' }, { open: '1.15', high: '1.6', low: '1.15', close: '1.5' }, { open: '1.3', high: '1.3', low: '1', close: '1' }],
  ema_8: [null, '1.2', '1.3'], ema_21: [null, null, null], ema_50: [null, null, null], ema_100: [null, null, null], sma_18: [null, null, null], hma_21: [null, null, '1.4'],
  vwap: null,
  moxy: [null, null, { momentum: '-0.25', signal: '-0.10', histogram: '-0.15' }],
  moxy_state: { momentum: 'BEAR', acceleration: 'DOWN', zero_line: 'BELOW' },
}

describe('the bars of the engine as the chart draws them', () => {
  const chart = chartOf(bars)

  it('keeps the order, the times of the bars and the lines of the engine', () => {
    expect(chart.bars[0]).toEqual({ t: 'a', o: 1, h: 2, l: 0.5, c: 1.5 })
    expect(chart.ha[1]).toEqual({ t: 'b', o: 1.15, h: 1.6, l: 1.15, c: 1.5 })
    expect(chart.ema['8']).toEqual([null, 1.2, 1.3])
    expect(chart.hma['21']).toEqual([null, null, 1.4])
  })

  it('has no VWAP where the engine has none, rather than a line at zero', () => {
    expect(chart.vwap).toEqual([null, null, null])
  })

  it('shades every bar that was not seen live', () => {
    expect(chart.origins).toEqual(['vendor_hist', 'vendor_hist', 'live'])
  })

  it('writes under the Moxy the last values of the engine, and nothing while it warms up', () => {
    expect(chart.moxy.state).toEqual({ mom: 'BEAR', accel: 'DOWN', zero: 'BELOW', mom_value: -0.25, hist_value: -0.15 })
    expect(chartOf({ ...bars, moxy_state: null }).moxy.state).toBeNull()
  })
})

describe('the chain', () => {
  it('finds the option of the engine at a strike of the ticket, by number and side', () => {
    expect(atStrike(chain, 6005, 'C')).toEqual({ contractId: 'c', label: 'SPX 6005 Call', option: option('c') })
    expect(atStrike(chain, 6005, 'P')).toBeNull()
    expect(atStrike(chain, 6010, 'C')).toBeNull()
    expect(atStrike(chain, null, 'C')).toBeNull()
    expect(atStrike(null, 6005, 'C')).toBeNull()
  })

  it('tints calls below the price and puts above it, and nothing without a price', () => {
    expect([inTheMoney('C', '6000', '6006.14'), inTheMoney('P', '6000', '6006.14'), inTheMoney('P', '6010', '6006.14')]).toEqual([true, false, true])
    expect(inTheMoney('C', '6000', null)).toBe(false)
  })

  it('counts an age on from when the answer arrived', () => {
    expect(ageNow(34000, 1000, 6000)).toBe(39000)
    expect(ageNow(34000, 6000, 1000)).toBe(34000)
    expect(ageNow(null, 1000, 6000)).toBeNull()
  })
})

describe('where the bars came from', () => {
  it('names the source, and explains the shading only where there is some', () => {
    expect(sourceLine('synthetic')).toBe('Source: invented sample data.')
    expect(sourceLine(null)).toBe('Source: not known.')
    expect(shadedNote(['live', 'live'])).toBeUndefined()
    for (const origin of ['vendor_hist', 'snapshot'] as const) expect(shadedNote([origin, 'live'])).toBe('Shaded bars are stored history; the others were seen live.')
  })
})

describe('the VIX ring', () => {
  it('writes the value and the band of the engine', () => {
    expect(vixRing({ value: '15.51', regime: '15_to_20' }, 'LIVE')).toEqual({ fraction: 15.51 / 40, tone: 'good', centre: '15.51', caption: 'VIX 15–20', title: 'VIX 15.51: between 15 and 20' })
  })

  it('goes grey and says so when the price of the VIX is not live', () => {
    expect(vixRing({ value: '15.51', regime: '15_to_20' }, 'STALE')).toMatchObject({ tone: 'muted', title: 'VIX 15.51: between 15 and 20. This price is not current.' })
  })

  it('is empty, never zero, without a reading', () => {
    expect(vixRing(null, null)).toEqual({ fraction: 0, tone: 'muted', centre: '—', caption: 'VIX', title: 'No VIX reading' })
  })
})
