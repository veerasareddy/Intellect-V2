import { describe, expect, it } from 'vitest'
import type { Mode, Venue } from '@/contract/types'
import { routeFor, routeWords } from './route'

const mode = (environment: Mode['environment'], route: 'ACCOUNT' | 'SIM'): Mode => ({
  environment, dry_run: { paper: false, live: false }, manual_route: { paper: route, live: route }, kill_switch: false, automated_book: 'PAPER',
})
const venue = (id: Venue['id'], ...accounts: string[]): Venue => ({ id, state: 'READY', accounts: accounts.map((account) => ({ account, shown: `…${account.slice(-4)}` })) })
const SIM = venue('sim', 'sim:paper:RUN1')
const IBKR = venue('ibkr', 'ibkr:paper:DU111111')
const TASTY = venue('tastytrade', 'tt:paper:5WX22222')

describe('where an order goes', () => {
  it('takes the simulator’s account only on a simulated route, and a broker’s only otherwise', () => {
    expect(routeFor(mode('paper', 'SIM'), [IBKR, SIM], null)).toMatchObject({ account: 'sim:paper:RUN1', simulated: true, real: false, problem: null })
    expect(routeFor(mode('paper', 'ACCOUNT'), [SIM, IBKR], null)).toMatchObject({ account: 'ibkr:paper:DU111111', simulated: false, real: false })
    expect(routeFor(mode('live', 'ACCOUNT'), [IBKR], null)).toMatchObject({ real: true })
  })
  it('lets the owner pick between several, and keeps a pick only while the engine names it', () => {
    expect(routeFor(mode('paper', 'ACCOUNT'), [IBKR, TASTY], null)).toMatchObject({ account: null, problem: 'Choose the account your order goes to.' })
    expect(routeFor(mode('paper', 'ACCOUNT'), [IBKR, TASTY], 'tt:paper:5WX22222').account).toBe('tt:paper:5WX22222')
    expect(routeFor(mode('paper', 'ACCOUNT'), [IBKR], 'tt:paper:5WX22222').account).toBe('ibkr:paper:DU111111')
  })
  it('gives no account where none is known', () => {
    expect(routeFor(null, [IBKR], null)).toMatchObject({ account: null, problem: 'Intellect has not said where your orders go.' })
    expect(routeFor(mode('paper', 'ACCOUNT'), null, null)).toMatchObject({ account: null, problem: 'Which account your order would go to is not known.' })
    expect(routeFor(mode('paper', 'SIM'), [IBKR], null).problem).toContain('load a sample session')
    expect(routeFor(mode('paper', 'ACCOUNT'), [SIM], null).problem).toContain('No broker account is linked')
  })
  it('names the route by the engine’s short form, and says LIVE where it is real', () => {
    expect(routeWords(routeFor(mode('live', 'ACCOUNT'), [IBKR], null))).toBe('IBKR …1111 · LIVE')
    expect(routeWords(routeFor(mode('paper', 'SIM'), [SIM], null))).toBe('Simulator …RUN1')
    expect(routeWords(routeFor(null, null, null))).toBe('—')
  })
})
