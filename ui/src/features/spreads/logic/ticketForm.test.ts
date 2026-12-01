import { describe, expect, it } from 'vitest'
import type { SpreadSetup } from '@/data/spreads'
import { enabledStructures, initialForm, nearest, sizeProblem, toRequest, USES, withSymbol } from './ticketForm'
const setup: SpreadSetup = {
  structures: [{ key: 'CREDIT_SPREAD', label: 'Credit spread', enabled: false }, { key: 'IRON_CONDOR', label: 'Iron condor', enabled: true }, { key: 'STRADDLE', label: 'Straddle', enabled: true }],
  venues: [{ id: 'tastytrade', label: 'Tastytrade', state: 'NOT_LINKED', linked: false, combo: true }, { id: 'ibkr', label: 'IBKR', state: 'READY', linked: true, combo: true }],
  instruments: [{ symbol: 'SPX', width_presets: [5, 10, 15, 20], multiplier: 100, currency: 'USD' }, { symbol: 'SPY', width_presets: [1, 2, 3, 4], multiplier: 100, currency: 'USD' }],
  defaults: { symbol: 'SPX', width: 5, delta: 0.3, price_mode: 'MID', take_profit_pct: 50, stop_loss_pct: 100 },
  wealth_plans: [{ plan: 'WM100K', active: false }, { plan: 'WM235K', active: true }],
  sizing: { amounts: [250, 500, 1000], quantities: [1, 2, 5], default_amount: 500 },
}
describe('spread ticket form', () => {
  it('offers only the structures the configuration enables', () => {
    expect(enabledStructures(setup)).toEqual(['IRON_CONDOR', 'STRADDLE'])
  })
  it('opens on the focused instrument, a linked broker, the first enabled structure, and the owner\'s own amount rather than the wealth plan', () => {
    expect(initialForm(setup)).toMatchObject({ symbol: 'SPX', venue: 'ibkr', structure: 'IRON_CONDOR', delta: 0.3, width: 5, shift: 0, priceMode: 'MID', sizeMode: 'AMOUNT', amount: '500', plan: 'WM235K' })
  })
  it('puts the width on a preset of the new instrument and clears any strike shift', () => {
    const f = withSymbol({ ...initialForm(setup), width: 10, shift: 2 }, setup, 'SPY')
    expect(f.width).toBe(4)
    expect(f.shift).toBe(0)
    expect(nearest([5, 10, 15, 20], 11)).toBe(10)
  })
  it('turns a complete form into a request that sizes from the amount', () => {
    const r = toRequest(initialForm(setup))
    expect(r).toMatchObject({ symbol: 'SPX', venue: 'ibkr', structure: 'IRON_CONDOR', qty_mode: 'AMOUNT', amount: 500, qty: 0, shift: 0, wealth_plan: 'WM235K' })
    expect(r).not.toHaveProperty('custom_net')
  })
  it('sizes from the wealth plan or from a typed number of spreads when asked', () => {
    const base = initialForm(setup)
    expect(toRequest({ ...base, sizeMode: 'AUTO' })).toMatchObject({ qty_mode: 'AUTO', amount: 0, qty: 0 })
    expect(toRequest({ ...base, sizeMode: 'MAN', qty: '3' })).toMatchObject({ qty_mode: 'MAN', qty: 3, amount: 0 })
  })
  it('asks nothing while a custom price, an amount or a quantity is not yet a number, and says what is wrong with the size', () => {
    const base = initialForm(setup)
    expect(toRequest({ ...base, priceMode: 'CUSTOM', customNet: '' })).toBeNull()
    expect(toRequest({ ...base, priceMode: 'CUSTOM', customNet: '1.2.3' })).toBeNull()
    expect(toRequest({ ...base, priceMode: 'CUSTOM', customNet: '1.25' })).toMatchObject({ custom_net: '1.25' })
    for (const amount of ['', '0', '-5', 'abc', '5%', '1.234']) expect(toRequest({ ...base, amount })).toBeNull()
    expect(toRequest({ ...base, amount: '1250.50' })).toMatchObject({ amount: 1250.5 })
    expect(toRequest({ ...base, sizeMode: 'MAN', qty: '0' })).toBeNull()
    expect(toRequest({ ...base, sizeMode: 'MAN', qty: '2.5' })).toBeNull()
    expect(sizeProblem({ ...base, amount: '' })).toContain('most you are willing to lose')
    expect(sizeProblem({ ...base, sizeMode: 'MAN', qty: 'x' })).toContain('whole number')
    expect(sizeProblem({ ...base, sizeMode: 'AUTO', amount: '' })).toBeNull()
  })
  it('says which choices each structure takes', () => {
    expect(USES.STRADDLE).toEqual({ right: false, delta: false, width: false })
    expect(USES.IRON_CONDOR.right).toBe(false)
    expect(USES.CREDIT_SPREAD.width).toBe(true)
  })
})
