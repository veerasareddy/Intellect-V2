import { describe, expect, it } from 'vitest'
import { orderStatus } from './orderStatus'
describe('order status (REQ-UI-048)', () => {
  it('is SENT until the venue acknowledges, and never says placed or working before', () => {
    expect(orderStatus('CREATED', 0, 5).label).toBe('SENT')
    expect(orderStatus('SUBMITTING', 0, 5).label).toBe('SENT')
  })
  it('is WORKING after the acknowledgement, and PARTIAL with the fill count', () => {
    expect(orderStatus('ACKED', 0, 5).label).toBe('WORKING')
    expect(orderStatus('PARTIAL', 2, 5).label).toBe('PARTIAL 2/5')
  })
  it('shows a pending change or cancel, an unknown order, and a fill only on that state', () => {
    expect(orderStatus('REPLACE_PENDING', 0, 5).label).toBe('CHANGING')
    expect(orderStatus('CANCEL_PENDING', 0, 5).label).toBe('CANCELLING')
    expect(orderStatus('UNKNOWN', 0, 5).tone).toBe('bad')
    expect(orderStatus('FILLED', 5, 5).label).toBe('FILLED')
    expect(orderStatus('ACKED', 5, 5).label).not.toBe('FILLED')
  })
  it('shows a state it does not know in words', () => {
    expect(orderStatus('ABANDONED_UNKNOWN', 0, 5).label).toBe('ABANDONED UNKNOWN')
  })
})
