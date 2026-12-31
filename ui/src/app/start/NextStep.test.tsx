// @vitest-environment jsdom
// The line of a page that has nothing to show because nothing is set up (REQ-UI-060, 28 F1a), over
// answers written for the test in the form of the contract.
import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { LoadedSession, Venues } from '@/contract/types'
import type { Transport } from '@/data/bridge'
import type * as VenuesModule from '@/data/venues'
import { PlayerContext, type Player } from '../player/context'
import type { PageKey } from '../route'
import { NextStep } from './NextStep'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const h = vi.hoisted((): { answer: unknown; asked: number } => ({ answer: undefined, asked: 0 }))
const transport: Transport = {
  invoke: () => {
    h.asked += 1
    return h.answer === undefined ? Promise.reject(new Error('not answered')) : Promise.resolve(h.answer)
  },
  channel: () => ({}),
  now: () => 0,
  randomBytes: (length) => new Uint8Array(length),
  after: () => () => undefined,
}
vi.mock('@/data/venues', async (original) => {
  const real = await original<typeof VenuesModule>()
  return { ...real, venuesEngine: () => real.venuesEngine(() => true, transport) }
})
const LOADED: LoadedSession = {
  session: 'sample-day', kind: 'SYNTHETIC', date: '20270310', start_capital: '25000.00', runs: 'SHIPPED',
  position: '2027-03-10T09:29:00.000-05:00', playing: false, over: false, broker_unwatched: false,
}
const NONE_LINKED: Venues = { venues: [{ id: 'ibkr', state: null, accounts: [] }, { id: 'tastytrade', state: null, accounts: [] }] }
let container: HTMLElement
let root: Root
beforeEach(() => {
  h.answer = NONE_LINKED
  h.asked = 0
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
})
const settle = () => new Promise((resolve) => { setTimeout(resolve) })
/** The player as far as the line reads it; null stands for a browser. */
const player = (known: boolean, loaded: Player['loaded']) => ({ known, loaded }) as Player
async function show(page: PageKey, seen: Player | null): Promise<void> {
  const view: ReactNode = <PlayerContext.Provider value={seen}><NextStep page={page} /></PlayerContext.Provider>
  act(() => { root.render(view) })
  for (let i = 0; i < 3; i += 1) await act(settle)
}
const line = () => container.querySelector('[aria-label="Not set up yet"]')
describe('the next step of a page with nothing set up', () => {
  it('says that no broker is linked and no day is played, and links to the sample day', async () => {
    await show('positions', player(true, null))
    expect(line()?.textContent).toBe('No broker is linked and no day is being played, so this page has nothing to show yet. Try a sample day')
    expect(line()?.querySelector('a')?.getAttribute('href')).toBe('#player')
  })
  it('stands on every page of 28 F1a and on no other', async () => {
    for (const page of ['dashboard', 'options-intelligence', 'positions', 'portfolio-risk', 'trade-center', 'review', 'manual-orders'] as const) {
      await show(page, player(true, null))
      expect(line(), page).not.toBeNull()
    }
    for (const page of ['config', 'wealth', 'spread-manager', 'player'] as const) {
      await show(page, player(true, null))
      expect(line(), page).toBeNull()
    }
  })
  it('counts the simulator as no broker', async () => {
    h.answer = { venues: [...NONE_LINKED.venues, { id: 'sim', state: 'READY', accounts: [] }] }
    await show('manual-orders', player(true, null))
    expect(line()).not.toBeNull()
  })
  it('says nothing while a broker is linked, whatever its state', async () => {
    h.answer = { venues: [{ id: 'ibkr', state: 'DOWN', accounts: [] }, { id: 'tastytrade', state: null, accounts: [] }] }
    await show('dashboard', player(true, null))
    expect(line()).toBeNull()
  })
  it('says nothing it does not know: no answer about the brokers, or none yet about the day', async () => {
    h.answer = undefined
    await show('dashboard', player(true, null))
    expect(line()).toBeNull()
    h.answer = NONE_LINKED
    await show('dashboard', player(false, null))
    expect(line()).toBeNull()
  })
  it('gives way to the banner while a day is loaded, and asks nothing then or in a browser', async () => {
    await show('dashboard', player(true, LOADED))
    expect(line()).toBeNull()
    await show('dashboard', null)
    expect(line()).toBeNull()
    expect(h.asked).toBe(0)
  })
})
