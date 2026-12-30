import { describe, expect, it } from 'vitest'
import { INITIAL_TICKET, ticketReducer } from './ticket'

describe('ticket state', () => {
  it('starts with nothing chosen for the owner: no strike, no delta, no target percent, one contract, quick mode off', () => {
    expect(INITIAL_TICKET).toMatchObject({ right: 'C', strike: null, delta: null, entry: 'ASK', qty: '1', targetOn: true, targetPct: '', quick: false })
  })
  it('loads a clicked chain side: right and strike together, and the price only where a price was clicked', () => {
    expect(ticketReducer(INITIAL_TICKET, { kind: 'load', right: 'P', strike: 5950, entry: 'BID' })).toMatchObject({ right: 'P', strike: 5950, entry: 'BID' })
    expect(ticketReducer(INITIAL_TICKET, { kind: 'load', right: 'P', strike: 5940 })).toMatchObject({ entry: 'ASK' })
  })
  it('a delta preset takes the strike it was given, or keeps the strike when there is none to take', () => {
    const base = ticketReducer(INITIAL_TICKET, { kind: 'strike', strike: 5900 })
    expect(ticketReducer(base, { kind: 'delta', delta: 0.4, strike: 5940 })).toMatchObject({ delta: 0.4, strike: 5940 })
    expect(ticketReducer(base, { kind: 'delta', delta: 0.2, strike: null })).toMatchObject({ delta: 0.2, strike: 5900 })
  })
  it('typing a price makes it the entry', () => {
    expect(ticketReducer(INITIAL_TICKET, { kind: 'custom', text: '2.15' })).toMatchObject({ entry: 'CUSTOM', customPrice: '2.15' })
  })
})
