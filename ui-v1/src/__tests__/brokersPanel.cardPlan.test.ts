/**
 * Brokers page — each card shows exactly ONE primary action for its state.
 *
 * Before (2026-10-29): each broker card carried ✎ / Connect / Test / Remove,
 * and only "Test" actually brought Tastytrade live in the engine. The card's
 * decision is now one pure function, so the page cannot offer two competing
 * actions or a dead button.
 */
import { describe, expect, it } from 'vitest'
import { cardPlan, initialView, realMoneyTotal } from '../components/brokers/BrokersPanel'
import { formatMoney, type BrokerStatus } from '../services/brokersApi'

function st(over: Partial<BrokerStatus>): BrokerStatus {
  return {
    broker: 'tastytrade', label: 'Tastytrade', state: 'not_linked', backing: 'none',
    mode: 'paper', linked: false, account_id: '', account_label: '', net_liquidation: null, buying_power: null,
    currency: 'USD', roles: [], action: 'connect', detail: '', refusal: '', ...over,
  }
}

describe('cardPlan', () => {
  it('not set up + Live → the sign-in form, no second button', () => {
    expect(cardPlan(st({}), 'live', false)).toEqual({ showForm: true, primary: null })
  })

  it('not set up + Simulator → one "start simulator" action', () => {
    expect(cardPlan(st({}), 'paper', false)).toEqual({ showForm: false, primary: 'start_simulator' })
  })

  it('simulator running → nothing to do on the Simulator side', () => {
    const s = st({ state: 'connected', backing: 'simulator', linked: true })
    expect(cardPlan(s, 'paper', false)).toEqual({ showForm: false, primary: null })
  })

  it('real account connected → no action', () => {
    const s = st({ state: 'connected', backing: 'broker', mode: 'live', linked: true })
    expect(cardPlan(s, 'live', false)).toEqual({ showForm: false, primary: null })
  })

  it('linked but not connected → Connect', () => {
    const s = st({ state: 'not_connected', mode: 'live', linked: true })
    expect(cardPlan(s, 'live', false)).toEqual({ showForm: false, primary: 'connect' })
  })

  it('failed connect → Try again, with the form hidden', () => {
    const s = st({ state: 'error', mode: 'live', linked: true, detail: 'Check API token.' })
    expect(cardPlan(s, 'live', false)).toEqual({ showForm: false, primary: 'retry' })
  })

  it('sign-in expired → the sign-in form', () => {
    const s = st({ state: 'needs_signin', mode: 'live', linked: true })
    expect(cardPlan(s, 'live', false)).toEqual({ showForm: true, primary: null })
  })

  it('"Update sign-in" reveals the form on a connected card', () => {
    const s = st({ state: 'connected', backing: 'broker', mode: 'live', linked: true })
    expect(cardPlan(s, 'live', true).showForm).toBe(true)
  })

  it('support not installed → no form and no button that cannot help', () => {
    const s = st({ state: 'unavailable', mode: 'live', linked: true, action: 'none' })
    expect(cardPlan(s, 'live', false)).toEqual({ showForm: false, primary: null })
    expect(cardPlan(s, 'paper', false)).toEqual({ showForm: false, primary: 'start_simulator' })
  })

  it('IBKR never shows a credential form; disconnected → open IB Connection', () => {
    const ib = st({ broker: 'ibkr', label: 'Interactive Brokers', state: 'not_connected', linked: true })
    expect(cardPlan(ib, 'live', false)).toEqual({ showForm: false, primary: 'open_ib' })
    expect(cardPlan({ ...ib, state: 'connected', backing: 'broker' }, 'paper', false))
      .toEqual({ showForm: false, primary: null })
  })
})

describe('initialView — a new user lands on "connect my account", not the simulator', () => {
  it('broker never set up → the sign-in form is the first thing shown', () => {
    const s = st({})   // seeded mode is 'paper'
    expect(initialView(s)).toBe('live')
    expect(cardPlan(s, initialView(s), false).showForm).toBe(true)
  })

  it('an existing choice is respected', () => {
    expect(initialView(st({ state: 'connected', backing: 'simulator', linked: true }))).toBe('paper')
    expect(initialView(st({ state: 'not_connected', mode: 'paper', linked: true }))).toBe('paper')
    expect(initialView(st({ state: 'connected', backing: 'broker', mode: 'live', linked: true }))).toBe('live')
  })

  it('IBKR keeps its own mode', () => {
    expect(initialView(st({ broker: 'ibkr', mode: 'paper' }))).toBe('paper')
  })
})

describe('realMoneyTotal — never counts simulated or paper money', () => {
  it('sums only connected live accounts on a real broker', () => {
    const list = [
      st({ broker: 'ibkr', state: 'connected', backing: 'broker', mode: 'paper', net_liquidation: 224794 }),
      st({ broker: 'tastytrade', state: 'connected', backing: 'broker', mode: 'live', net_liquidation: 100 }),
      st({ broker: 'tradier', state: 'connected', backing: 'simulator', mode: 'paper', net_liquidation: 1_000_000 }),
      st({ broker: 'schwab', state: 'connected', backing: 'broker', mode: 'live', net_liquidation: 29 }),
    ]
    expect(realMoneyTotal(list)).toEqual({ total: 129, accounts: 2 })
  })

  it('an unknown balance is not counted as $0', () => {
    const list = [st({ broker: 'schwab', state: 'connected', backing: 'broker', mode: 'live', net_liquidation: null })]
    expect(realMoneyTotal(list)).toEqual({ total: null, accounts: 1 })
  })
})

describe('formatMoney', () => {
  it('unknown balance is a dash, never $0', () => {
    expect(formatMoney(null)).toBe('—')
    expect(formatMoney(0)).toBe('$0')
    expect(formatMoney(227100.49)).toBe('$227,100')
  })
})
