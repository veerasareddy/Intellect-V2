import { describe, expect, it } from 'vitest'
import { DELTA_PRESETS, initialTicket, ticketReducer, type TicketDefaults } from './ticket'
const defaults: TicketDefaults = { delta: 0.3, capital: 5000, target_pct: 25, quick_mode: false }
describe('ticket state', () => {
  it('starts from the configuration: the nearest delta preset, the capital, the target, automatic quantity', () => {
    const t = initialTicket(defaults)
    expect(t).toMatchObject({ right: 'C', strike: null, delta: 0.3, entry: 'ASK', type: 'LMT', qtyMode: 'AUTO', capital: '5000', targetOn: true, targetPct: '25', targetBy: 'pct', quick: false })
    expect(initialTicket({ ...defaults, delta: 0.34 }).delta).toBe(0.3)
    expect(initialTicket({ ...defaults, delta: 0.46 }).delta).toBe(0.5)
    expect(DELTA_PRESETS).toEqual([0.1, 0.2, 0.3, 0.4, 0.5])
  })
  it('loads a clicked chain side: its right and its strike together', () => {
    const t = ticketReducer(initialTicket(defaults), { kind: 'load', right: 'P', strike: 5950 })
    expect(t).toMatchObject({ right: 'P', strike: 5950 })
  })
  it('loading a clicked bid or ask sets the entry price with it, and a click on the strike leaves the entry alone', () => {
    const base = ticketReducer(initialTicket(defaults), { kind: 'type', type: 'MKT' })
    expect(ticketReducer(base, { kind: 'load', right: 'C', strike: 5950, entry: 'ASK' })).toMatchObject({ right: 'C', strike: 5950, entry: 'ASK', type: 'LMT' })
    expect(ticketReducer(initialTicket(defaults), { kind: 'load', right: 'P', strike: 5940, entry: 'BID' })).toMatchObject({ entry: 'BID' })
    expect(ticketReducer(initialTicket({ ...defaults }), { kind: 'load', right: 'P', strike: 5940 })).toMatchObject({ entry: 'ASK' })
    expect(ticketReducer(base, { kind: 'load', right: 'P', strike: 5940 }).type).toBe('MKT')
  })
  it('a delta preset picks the strike it was given, or keeps the strike when there is none to pick', () => {
    const base = ticketReducer(initialTicket(defaults), { kind: 'strike', strike: 5900 })
    expect(ticketReducer(base, { kind: 'delta', delta: 0.4, strike: 5940 })).toMatchObject({ delta: 0.4, strike: 5940 })
    expect(ticketReducer(base, { kind: 'delta', delta: 0.2, strike: null })).toMatchObject({ delta: 0.2, strike: 5900 })
  })
  it('choosing a price turns a market order back into a limit order, and typing a quantity makes it manual', () => {
    const market = ticketReducer(initialTicket(defaults), { kind: 'type', type: 'MKT' })
    expect(ticketReducer(market, { kind: 'entry', entry: 'MID' })).toMatchObject({ type: 'LMT', entry: 'MID' })
    expect(ticketReducer(market, { kind: 'custom', text: '2.15' })).toMatchObject({ type: 'LMT', entry: 'CUSTOM', customPrice: '2.15' })
    expect(ticketReducer(initialTicket(defaults), { kind: 'qty', text: '7' })).toMatchObject({ qtyMode: 'MAN', qty: '7' })
  })
  it('sets the target by percent or by dollars, and the last one typed is the one in force', () => {
    const t = ticketReducer(initialTicket(defaults), { kind: 'targetUsd', text: '1100' })
    expect(t).toMatchObject({ targetBy: 'usd', targetUsd: '1100' })
    expect(ticketReducer(t, { kind: 'targetPct', text: '10' })).toMatchObject({ targetBy: 'pct', targetPct: '10' })
  })
  it('resets everything to the defaults', () => {
    const changed = ticketReducer(ticketReducer(initialTicket(defaults), { kind: 'load', right: 'P', strike: 5950 }), { kind: 'capital', text: '99' })
    expect(ticketReducer(changed, { kind: 'reset', defaults })).toEqual(initialTicket(defaults))
  })
})
