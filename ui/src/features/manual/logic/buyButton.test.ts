import { describe, expect, it } from 'vitest'
import { preflight, TICKET } from '../testData'
import type { CheckState } from '../usePreflight'
import { buyState } from './buyButton'
import type { Built } from './request'

const built: Built = { ok: true, ticket: TICKET, choices: '' }
const ready = (over: Parameters<typeof preflight>[0] = {}): CheckState => ({ status: 'ready', ticket: TICKET, result: preflight(over), at: 0 })
const state = (over: Partial<Parameters<typeof buyState>[0]> = {}) => buyState({ built, state: ready(), old: false, contract: 'SPX 6005 Call', busy: false, ...over })

describe('buyState (REQ-UI-018)', () => {
  it('is enabled only when the engine says it can be sent, and says what it will do', () => {
    expect(state()).toEqual({ label: 'BUY 1 SPX 6005 Call @ 2.10', enabled: true, tone: 'ready' })
  })
  it('names the first failed check when blocked', () => {
    expect(state({ state: ready({ failed: 'The market is closed' }) })).toEqual({ label: 'Blocked: Market session', enabled: false, tone: 'blocked' })
  })
  it('never offers a button before an answer exists, on a failed check or on an old one', () => {
    expect(state({ state: { status: 'checking' } })).toMatchObject({ label: 'Checking…', enabled: false })
    expect(state({ state: { status: 'idle' } }).enabled).toBe(false)
    expect(state({ state: { status: 'failed', message: 'x' } })).toMatchObject({ label: 'Could not check the order', enabled: false })
    expect(state({ old: true })).toMatchObject({ label: 'The check is old', enabled: false })
  })
  it('asks for a contract, then for the rest of the ticket', () => {
    const bad: Built = { ok: false, reason: 'x' }
    expect(state({ built: bad, contract: null }).label).toBe('Choose a contract')
    expect(state({ built: bad }).label).toBe('Complete the ticket')
  })
  it('says Sending while an order is on its way', () => {
    expect(state({ busy: true })).toMatchObject({ label: 'Sending…', enabled: false })
  })
})
