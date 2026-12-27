import { describe, expect, it } from 'vitest'
import type { ChartBars } from '@/contract/types'
import { chartOf } from './engineBars'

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
