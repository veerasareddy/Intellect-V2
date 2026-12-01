import { describe, expect, it } from 'vitest'
import type { PositionRow, WorkingOrder } from '@/data/positions'
import { followOrder, type Placed } from './follow'
const placed: Placed = { orderId: 'o1', tradeId: 'S1', ackMs: 12, summary: 'BUY 3 SPX 5950C' }
const order = (state: string, filled = 0): WorkingOrder => ({ order_id: 'o1', trade_id: 'S1', state, filled_qty: filled, qty: 3 }) as WorkingOrder
const position = { trade_id: 'S1', qty: 3, avg_cost: 2.1, policy: 'USER_MANAGED', entry_working: false, protection: { state: 'COVERED', required: 3, working: 3, target_px: 2.65 }, shield: null } as PositionRow
describe('followOrder', () => {
  it('is SENT until the venue acknowledges, then WORKING', () => {
    expect(followOrder(placed, [order('SUBMITTING')], []).label).toBe('SENT')
    expect(followOrder(placed, [order('ACKED')], []).label).toBe('WORKING')
  })
  it('says how much of a partial fill is done', () => {
    expect(followOrder(placed, [order('PARTIAL', 1)], []).label).toBe('PARTIAL 1/3')
  })
  it('is FILLED only when a position exists for the trade, and says what protects it', () => {
    const f = followOrder(placed, [], [position])
    expect(f).toMatchObject({ label: 'FILLED', tone: 'good' })
    expect(f.detail).toContain('3 filled at 2.10')
    expect(f.detail).toContain('Covered')
  })
  it('does not claim a fill when the order is gone and there is no position', () => {
    expect(followOrder(placed, [], [])).toMatchObject({ label: 'NOT WORKING', tone: 'warn' })
    expect(followOrder({ ...placed, tradeId: null }, [], [position]).label).toBe('NOT WORKING')
  })
})
