import { describe, expect, it } from 'vitest'
import type { Preflight, TicketRequest } from '@/data/manual'
import type { PreflightState } from '../usePreflight'
import { buyState } from './buyButton'
import type { Built } from './request'
const request: TicketRequest = { contract_id: 'c', order_type: 'LMT', limit_px: '2.1', qty_mode: 'AUTO', qty: 0, capital: 5000, target: { enabled: true, pct: 25 } }
const built: Built = { ok: true, price: '2.1', request, choices: '' }
const result = (over: Partial<Preflight> = {}): Preflight => ({
  token: 't', expires_in_ms: 10000, can_submit: true, blocking: null, checks: [], warnings: [], quote: { bid: 2, ask: 2.1, mid: 2.05, tick: 0.05 },
  resolved: { qty: 20, price: '2.10', cost: '4200.00', one_contract: '210.00', left_over: '0.00', capped: false, target_px: '2.65', target_gain: '1100.00', max_loss: '4200.00' }, ...over,
})
const ready = (over: Partial<Preflight> = {}, pending = false): PreflightState => ({ status: 'ready', request, result: result(over), at: 0, pending })
const input = (over: Partial<Parameters<typeof buyState>[0]> = {}) => ({ built, state: ready(), contract: 'SPX 5950C', busy: false, bid: 2, ...over })
describe('buyState (REQ-UI-018)', () => {
  it('is enabled only when every check passes, and says what it will do', () => {
    expect(buyState(input())).toEqual({ label: 'BUY 20 SPX 5950C @ 2.10', enabled: true, tone: 'ready' })
  })
  it('names the first failing check when blocked', () => {
    const s = buyState(input({ state: ready({ can_submit: false, blocking: { name: 'fat_finger', label: 'Price too far from the market', detail: '' } }) }))
    expect(s).toEqual({ label: 'Blocked: Price too far from the market', enabled: false, tone: 'blocked' })
  })
  it('keeps the button as it was while a newer answer is on its way, so live prices never make it blink', () => {
    expect(buyState(input({ state: ready({}, true) }))).toEqual({ label: 'BUY 20 SPX 5950C @ 2.10', enabled: true, tone: 'ready' })
  })
  it('waits while checking, and never offers a button before a result exists', () => {
    expect(buyState(input({ state: { status: 'checking' } }))).toMatchObject({ label: 'Checking…', enabled: false })
    expect(buyState(input({ state: { status: 'idle' } })).enabled).toBe(false)
  })
  it('says when the order could not be checked at all', () => {
    expect(buyState(input({ state: { status: 'failed', message: 'x' } }))).toMatchObject({ label: 'Could not check the order', enabled: false })
  })
  it('asks for a contract, then for the rest of the ticket', () => {
    const bad: Built = { ok: false, reason: 'x' }
    expect(buyState(input({ built: bad, contract: null })).label).toBe('Choose a contract')
    expect(buyState(input({ built: bad })).label).toBe('Complete the ticket')
  })
  it('says at market for a market order, and Sending while an order is going', () => {
    const market: Built = { ok: true, price: null, request: { ...request, order_type: 'MKT' }, choices: '' }
    expect(buyState(input({ built: market })).label).toBe('BUY 20 SPX 5950C at market')
    expect(buyState(input({ busy: true }))).toMatchObject({ label: 'Sending…', enabled: false })
  })
  it('waits for a quote when there is none', () => {
    expect(buyState(input({ bid: null }))).toMatchObject({ label: 'Waiting for a quote', enabled: false })
  })
})
