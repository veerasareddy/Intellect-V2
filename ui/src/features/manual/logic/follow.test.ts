import { describe, expect, it } from 'vitest'
import { order, position } from '@/shared/positions/testData'
import { followOrder, type Placed } from './follow'

const base = order()
const placed: Placed = { orderId: base.order_id, tradeId: base.trade_id, ackMs: 12, summary: 'BUY SPX 6005 Call' }
const of = (over: Parameters<typeof order>[0]) => followOrder(placed, [order(over)], [], false)
const held = position({ trade_id: base.trade_id })

describe('followOrder', () => {
  it('keeps accepted, sent, working, partly filled and filled apart', () => {
    expect([of({ state: 'CREATED' }), of({ state: 'SUBMITTING' }), of({ state: 'ACKED' }), of({ state: 'PARTIAL', filled_qty: '1', qty: '3' }), of({ state: 'FILLED' })].map((f) => f.label))
      .toEqual(['ACCEPTED', 'SENT', 'WORKING', 'PARTIAL 1/3', 'FILLED'])
  })
  it('gives the reason of a refusal and of an order that was not sent', () => {
    expect(of({ state: 'REJECTED', reject: { reason_code: 'X', message: 'No buying power', venue_text: null } })).toMatchObject({ label: 'REFUSED', tone: 'bad', detail: 'No buying power' })
    expect(of({ state: 'NOT_SENT', not_sent: { reason_code: 'Y', message: 'The link was lost' } })).toMatchObject({ label: 'NOT SENT', detail: 'The link was lost' })
  })
  it('says nothing more than accepted while the engine has said nothing of the order', () => {
    expect(followOrder(placed, [], [], false).label).toBe('ACCEPTED')
    expect(followOrder({ ...placed, tradeId: 'other' }, [], [held], false).label).toBe('ACCEPTED')
  })
  it('is filled when the engine holds a position of the trade, and says what protects it', () => {
    const found = followOrder(placed, [], [held], false)
    expect(found).toMatchObject({ label: 'FILLED', tone: 'good' })
    expect(found.detail).toContain('Protection:')
  })
  it('says that old news may have changed', () => {
    expect(followOrder(placed, [order({ state: 'ACKED' })], [], true).detail).toContain('it may have changed')
  })
})
