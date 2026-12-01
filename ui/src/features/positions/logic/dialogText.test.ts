import { describe, expect, it } from 'vitest'
import type { PositionRow, WorkingOrder } from '@/data/positions'
import type { Action } from '../actions'
import { confirmationFor, dialogText } from './dialogText'
const row = { trade_id: 'S2PLG9E', contract: 'SPX 5970C', qty: 30 } as PositionRow
const order = (role: WorkingOrder['role']): WorkingOrder => ({ order_id: 'o1', trade_id: 'S2PLG9E', role, side: 'SELL', qty: 30 }) as WorkingOrder
const text = (a: Action, real = false) => dialogText(a, real, 3, 2)
describe('dialog words', () => {
  it('says what a market exit does, and that the ladder replaces the protection', () => {
    expect(text({ kind: 'market-exit', row }).message).toContain('Sell all 30 contracts of SPX 5970C')
    expect(text({ kind: 'market-exit', row }).danger).toBe(true)
  })
  it('begins with REAL ORDER for a live account, and only then', () => {
    expect(text({ kind: 'market-exit', row }, true).message.startsWith('REAL ORDER.')).toBe(true)
    expect(text({ kind: 'market-exit', row }, false).message.startsWith('REAL ORDER')).toBe(false)
    expect(text({ kind: 'flatten-all' }, true).message.startsWith('REAL ORDER.')).toBe(true)
  })
  it('counts what close-all and cancel-all will touch', () => {
    expect(text({ kind: 'flatten-all' }).message).toContain('all 3 open positions')
    expect(text({ kind: 'cancel-all' }).message).toContain('all 2 working orders')
  })
  it('warns that cancelling a protective target hands the position to the owner', () => {
    const t = text({ kind: 'cancel', order: order('PROTECT') })
    expect(t.title).toBe('Cancel the protective target?')
    expect(t.message).toContain('S2PLG9E will have no protective order')
    expect(t.message).toContain('moves to "You manage"')
    expect(t.danger).toBe(true)
    expect(text({ kind: 'cancel', order: order('EXIT') }).danger).toBe(false)
  })
  it('explains what taking over a position stops', () => {
    expect(text({ kind: 'policy', row, to: 'USER_MANAGED' }).message).toContain('The shield and automatic protection stop')
  })
  it('has no confirmation for a price form, or when nothing is open', () => {
    expect(confirmationFor({ kind: 'limit-exit', row }, false, 3, 2)).toBeNull()
    expect(confirmationFor({ kind: 'modify', order: order('PROTECT') }, false, 3, 2)).toBeNull()
    expect(confirmationFor(null, false, 3, 2)).toBeNull()
    expect(confirmationFor({ kind: 'flatten-all' }, false, 3, 2)?.title).toBe('Close every position?')
  })
})
