import { describe, expect, it } from 'vitest'
import type { ChainOption, OptionChain } from '@/contract/types'
import { ageNow, atStrike, inTheMoney, shadedNote, sourceLine, vixRing } from './market'

const option = (contract_id: string): ChainOption => ({ contract_id, bid: '1.10', ask: '1.40', mid: '1.25', delta: '0.50', gamma: null, theta: null, vega: null, iv: '0.155', age_ms: 200, moxy: null })
const chain: OptionChain = { symbol: 'SPX', expiry: '20270310', spot: '6006.14', atm_strike: '6005.00', quality: 'LIVE', greeks_age_ms: 34000, strikes: [{ strike: '6005.00', call: option('c'), put: null }] }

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
