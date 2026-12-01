import { describe, expect, it } from 'vitest'
import type { Catalogue, ScannerGroup } from '@/data/studio'
import { families, usedFamilies } from './families'
const rule = (type: string, category: string) => ({ type, category })
const catalogue = { rules: [rule('ema_cross', 'EMA, SMA, Hull, VWAP'), rule('ha_candles', 'Heikin-Ashi and candles'), rule('rsi_level', 'RSI'), rule('moxy_zero', 'Veera Moxy'), rule('odd', 'Something new'), rule('macd_cross', 'MACD')] } as unknown as Catalogue
const cond = (type: string) => ({ type, on: 'SPX', frame: '5m', params: {} })
describe('the indicator families', () => {
  it('come in the owner\'s order with short names, and a family not known yet follows with its own name', () => {
    expect(families(catalogue).map((f) => f.label)).toEqual(['Heikin-Ashi', 'EMA / SMA', 'MACD', 'RSI', 'Veera Moxy', 'Something new'])
  })
  it('are named once each, in the order a scanner first uses them, including inside a group', () => {
    const root: ScannerGroup = { op: 'ALL', items: [cond('moxy_zero'), { op: 'ANY', items: [cond('ema_cross'), cond('moxy_zero'), cond('ha_candles')] }, cond('ema_cross')] }
    expect(usedFamilies(root, catalogue)).toEqual(['Veera Moxy', 'EMA / SMA', 'Heikin-Ashi'])
    expect(usedFamilies({ op: 'ALL', items: [] }, catalogue)).toEqual([])
    expect(usedFamilies({ op: 'ALL', items: [cond('unknown')] }, catalogue)).toEqual([])
  })
})
