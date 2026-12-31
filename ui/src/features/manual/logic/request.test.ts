import { describe, expect, it } from 'vitest'
import { option, TICKET } from '../testData'
import { buildTicket, share } from './request'
import { INITIAL_TICKET, ticketReducer, type Ticket, type TicketAction } from './ticket'

const SIM = TICKET.account
const chosen = (...actions: TicketAction[]): Ticket => actions.reduce(ticketReducer, ticketReducer(INITIAL_TICKET, { kind: 'targetPct', text: '25' }))
const built = (t = chosen(), o = option({ contract_id: 'C6005' }), account: string | null = SIM) => buildTicket(t, o, account)
const reason = (b: ReturnType<typeof built>): string => (b.ok ? '' : b.reason)

describe('buildTicket', () => {
  it('builds a limit order with the price of the chain word for word and the target as a share', () => {
    expect(built()).toMatchObject({ ok: true, ticket: TICKET })
    expect(built(chosen({ kind: 'entry', entry: 'MID' }))).toMatchObject({ ticket: { limit_px: '2.05' } })
    expect(built(chosen({ kind: 'custom', text: ' 2.15 ' }))).toMatchObject({ ticket: { type: 'LMT', limit_px: '2.15' } })
  })

  it('never builds an order without a limit price', () => {
    expect(reason(built(chosen(), option({ ask: null })))).toBe('The contract has no ask price now.')
    for (const bad of ['', 'abc', '-1', '0', '1.23456']) expect(built(chosen({ kind: 'custom', text: bad })).ok).toBe(false)
  })

  it('needs a contract, a whole quantity and an account', () => {
    expect(reason(buildTicket(chosen(), null, SIM))).toBe('Choose a contract.')
    for (const bad of ['', '0', '1.5', 'x']) expect(built(chosen({ kind: 'qty', text: bad })).ok).toBe(false)
    expect(reason(built(chosen(), option(), null))).toBe('There is no account to order on.')
  })

  it('chooses no target for the owner: on without a percent is not built, off sends none', () => {
    expect(reason(built(INITIAL_TICKET))).toBe('Choose a profit target, or switch TRG off.')
    expect(built(ticketReducer(INITIAL_TICKET, { kind: 'target', on: false }))).toMatchObject({ ok: true, ticket: { target: { enabled: false, pct: '0' } } })
  })

  it('keeps the same choices when only the price of the market moves, and changes them for every choice of the owner', () => {
    const choices = (t = chosen(), o = option(), account = SIM): string | null => { const b = built(t, o, account); return b.ok ? b.choices : null }
    expect(choices(chosen(), option({ ask: '2.25' }))).toBe(choices())
    const changes: TicketAction[] = [{ kind: 'entry', entry: 'MID' }, { kind: 'custom', text: '2.10' }, { kind: 'qty', text: '2' }, { kind: 'targetPct', text: '10' }, { kind: 'target', on: false }]
    for (const change of changes) expect(choices(chosen(change))).not.toBe(choices())
    expect(choices(chosen(), option({ contract_id: 'C6010' }))).not.toBe(choices())
    expect(choices(chosen(), option(), 'sim:paper:RUN2')).not.toBe(choices())
  })
})

describe('share', () => {
  it('writes a percent as a share by moving the point, without arithmetic in floats', () => {
    expect(['25', '5', '50', '100', '150', '12.5', '0.5', ' 7 '].map(share)).toEqual(['0.25', '0.05', '0.5', '1', '1.5', '0.125', '0.005', '0.07'])
    expect(['', '0', '0.0', '-1', 'x', '1,5', '.5'].map(share)).toEqual([null, null, null, null, null, null, '0.005'])
  })
})
