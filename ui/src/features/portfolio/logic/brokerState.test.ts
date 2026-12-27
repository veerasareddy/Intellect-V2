import { describe, expect, it } from 'vitest'
import { connection, dayTradesTone, showsFigures, stateWord } from './brokerState'

describe('what a broker card says', () => {
  it('names the state in words', () => {
    expect([stateWord('ibkr', 'READY'), stateWord('ibkr', 'DOWN'), stateWord('ibkr', 'DISCONNECTED'), stateWord('ibkr', 'PROTECTION_SWEEP')]).toEqual(['connected', 'offline', 'offline', 'protection sweep'])
    expect(stateWord('ibkr', null)).toBe('state unknown')
    expect(stateWord('sim', null)).toBe('simulated')
  })
  it('shows figures only while the account is connected, and always for the simulator', () => {
    expect(showsFigures('ibkr', 'READY')).toBe(true)
    expect(showsFigures('ibkr', 'DEGRADED')).toBe(false)
    expect(showsFigures('ibkr', null)).toBe(false)
    expect(showsFigures('sim', null)).toBe(true)
  })
  it('warns when few day trades are left and stops when none is', () => {
    expect([dayTradesTone(null), dayTradesTone(0), dayTradesTone(1), dayTradesTone(2)]).toEqual(['none', 'bad', 'warn', 'good'])
  })
  it('is connected when one broker is', () => {
    expect(connection([])).toBe('offline')
    expect(connection([{ id: 'ibkr', state: null, accounts: [] }, { id: 'tastytrade', state: 'READY', accounts: [] }])).toBe('connected')
  })
})
