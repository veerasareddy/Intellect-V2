import { describe, expect, it } from 'vitest'
import type { Order } from '@/contract/types'
import { order, usd } from '../testData'
import { canCancel, isRefused, isWorking, listed, noModify, orderNotes } from './orders'

const at = (state: Order['state'], over: object = {}) => ({ ...order(), state, ...over })

describe('the working orders panel', () => {
  it('lists what can still fill and what was refused, and no finished order', () => {
    const open = ['CREATED', 'SUBMITTING', 'ACKED', 'PARTIAL', 'CANCEL_PENDING', 'REPLACE_PENDING', 'UNKNOWN', 'UNKNOWN_OWNER_ACKNOWLEDGED'] as const
    const refused = ['REJECTED', 'NOT_SENT'] as const
    const done = ['FILLED', 'CANCELLED', 'EXPIRED', 'NOT_ACCEPTED', 'OFF_PLATFORM_RESOLVED'] as const
    expect(listed([...open, ...refused, ...done].map((s) => at(s))).map((o) => o.state)).toEqual([...open, ...refused])
    expect(open.every((s) => isWorking(at(s)) && !isRefused(at(s)))).toBe(true)
    expect(refused.every((s) => isRefused(at(s)) && !isWorking(at(s)))).toBe(true)
  })

  it('cancels what the broker can still be asked to cancel', () => {
    expect(['CREATED', 'SUBMITTING', 'ACKED', 'PARTIAL', 'REPLACE_PENDING', 'UNKNOWN'].every((s) => canCancel(at(s as Order['state'])))).toBe(true)
    expect(canCancel(at('CANCEL_PENDING'))).toBe(false)
  })

  it('changes a price only of an acknowledged limit order that is no step of an exit', () => {
    expect(noModify(at('ACKED'))).toBeNull()
    expect(noModify(at('PARTIAL'))).toBeNull()
    expect(noModify(at('SUBMITTING'))).toContain('acknowledged')
    expect(noModify(at('ACKED', { limit_px: null }))).toContain('market order')
    expect(noModify(at('ACKED', { role: 'EXIT', reason: 'HARD_STOP' }))).toContain('running exit')
    expect(noModify(at('ACKED', { role: 'EXIT', reason: 'OWNER_LIMIT_EXIT' }))).toBeNull()
  })

  it('shows why an order was refused, and what an unknown one can still cost', () => {
    const rejected = at('REJECTED', { reject: { reason_code: 'X', message: 'Price outside the range', venue_text: 'Order price is invalid' }, venue_status: 'Inactive' })
    expect(orderNotes(rejected)).toEqual(['Refused by the broker: Price outside the range.', 'The broker said: “Order price is invalid”.'])
    expect(orderNotes(at('NOT_SENT', { venue_status: null, not_sent: { reason_code: 'K', message: 'The kill switch is on' } }))).toEqual(['Not sent: The kill switch is on.'])
    expect(orderNotes(at('UNKNOWN', { venue_status: null, worst_case: usd('940.00') }))).toEqual(['Nobody knows yet what happened to this order. It may still fill.', 'It can still cost up to $940.00.'])
    expect(orderNotes(at('ACKED'))).toEqual(['Broker status: Submitted'])
  })
})
