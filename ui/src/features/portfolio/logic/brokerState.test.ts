import { describe, expect, it } from 'vitest'
import type { PortfolioAccount } from '@/data/portfolio'
import { showsFigures, stateWord } from './brokerState'
const account = (over: Partial<PortfolioAccount>): PortfolioAccount => ({
  venue: 'ibkr', label: 'IBKR', state: 'READY', linked: true, environment: 'paper', currency: 'USD', account: '••••4567', net_liq: 100, cash: 50,
  buying_power: 200, today_pnl: 1, all_time_pnl: 2, positions: 0, day_trades: null, ...over,
})
describe('broker state', () => {
  it('says the state in one word', () => {
    expect([stateWord('READY'), stateWord('NOT_LINKED'), stateWord('DOWN'), stateWord('PROTECTION_SWEEP')]).toEqual(['connected', 'not linked', 'offline', 'protection sweep'])
  })
  it('shows figures only for a connected account that reported them', () => {
    expect(showsFigures(account({}))).toBe(true)
    expect(showsFigures(account({ state: 'DOWN' }))).toBe(false)
    expect(showsFigures(account({ linked: false, state: 'NOT_LINKED', net_liq: null }))).toBe(false)
    expect(showsFigures(account({ net_liq: null }))).toBe(false)
  })
})
