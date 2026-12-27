import { describe, expect, it } from 'vitest'
import type { JournalEvent } from '@/contract/types'
import { eventDetail } from './words'

const event: JournalEvent = { event_id: 'a', at: '', event: 'OrderRejected', trade_id: null, order_id: null, facts: [], reject: null }

describe('how the figures of the player read', () => {
  it('writes money with its currency, a percentage with its sign and a reason in its words', () => {
    const facts: JournalEvent['facts'] = [
      { name: 'risk_limit', value: { kind: 'MONEY', value: { amount: '500.00', currency: 'USD' } } },
      { name: 'used', value: { kind: 'PERCENT', value: '12.5' } },
      { name: 'why', value: { kind: 'REASON', value: { reason_code: 'BUSY', message: 'busy now' } } },
      { name: 'lots', value: { kind: 'COUNT', value: 0 } },
    ]
    expect(eventDetail({ ...event, facts })).toBe('risk limit USD 500.00 · used 12.5% · why busy now · lots 0')
  })

  it('says why an order was refused', () => {
    expect(eventDetail({ ...event, reject: { venue_text: null, reason_code: 'BUSY', message: 'refused: busy' } })).toBe('refused: busy')
  })
})
