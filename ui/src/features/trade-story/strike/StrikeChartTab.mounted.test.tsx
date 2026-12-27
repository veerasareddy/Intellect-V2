// @vitest-environment jsdom
// The Strike chart over answers written for the test, in the form of the contract.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Transport } from '@/data/bridge'
import type * as MarketModule from '@/data/market'
import type * as StrikesModule from '@/data/strikes'
import type { ChartBars, HistoryReadiness, InstrumentReadiness, Strikes } from '@/contract/types'
import { ShellContext, type Shell } from '@/shared/shell'
import { StrikeChartTab } from './StrikeChartTab'

interface Held { inside: boolean; answers: Record<string, unknown>; readonly sent: { command: string; request: unknown }[] }
const h = vi.hoisted((): Held => ({ inside: true, answers: {}, sent: [] }))

const transport: Transport = {
  invoke: (command, args) => {
    h.sent.push({ command, request: args.request })
    const answer = h.answers[command]
    return answer === undefined ? Promise.reject(new Error('not answered')) : Promise.resolve(answer)
  },
  channel: () => ({}),
  now: () => 0,
  randomBytes: (length) => new Uint8Array(length),
  after: () => () => undefined,
}
vi.mock('@/data/strikes', async (original) => {
  const real = await original<typeof StrikesModule>()
  return { ...real, strikesEngine: () => real.strikesEngine(() => h.inside, transport) }
})
vi.mock('@/data/market', async (original) => {
  const real = await original<typeof MarketModule>()
  return { ...real, marketEngine: () => real.marketEngine(() => h.inside, transport) }
})

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const strikes: Strikes = {
  symbol: 'SPX', currency: 'USD', zone: 'America/New_York', atm_strike: '6005', min_bars: 30, instruments: ['SPX', 'SPY', 'QQQ'],
  strikes: [
    { contract_id: 'c1', side: 'CALL', strike: '6000', state: 'LISTED_LATE', bars: 4 },
    { contract_id: 'c2', side: 'CALL', strike: '6005', state: 'COMPLETE', bars: 900 },
  ],
}
const bars: ChartBars = {
  symbol: 'SPX', contract_id: 'c2', tf: '2m', bars: [{ start: '2027-03-10T10:00:00-05:00', open: '1', high: '2', low: '1', close: '2' }], origins: ['vendor_hist'],
  heikin_ashi: [{ open: '1', high: '2', low: '1', close: '2' }], ema_8: [null], ema_21: [null], ema_50: [null], ema_100: [null], sma_18: [null], hma_21: [null],
  vwap: null, moxy: [null], moxy_state: null,
}
const ready = (source: InstrumentReadiness['source']): HistoryReadiness => ({
  instruments: [{
    symbol: 'SPX', ready_pct: null, gate_pct: '0.9', entries_open: false, complete: 1, fillable: 2, filling: [], gapped: [], listed_late: [], vendor_unavailable: [],
    unfilled: [], quiet: [], oldest_incomplete: null, source, last_topup: null, next_topup: null, vog_ready: 0, vog_min_bars: 30, moxy_ready: 0, moxy_min_bars: 50,
    full_history: 0, window_sessions: 5,
  }],
})

let root: Root
let container: HTMLDivElement

beforeEach(() => {
  h.inside = true
  h.sent.length = 0
  h.answers = { market_strikes: strikes, market_bars: bars, market_history_readiness: ready('synthetic') }
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
})

const settle = () => new Promise((resolve) => { setTimeout(resolve) })
const open = async (query = '') => {
  const shell: Shell = { current: 'trade-center', items: [], params: new URLSearchParams(query), go: () => undefined, username: 'o', signOut: () => undefined }
  act(() => { root.render(<ShellContext.Provider value={shell}><StrikeChartTab /></ShellContext.Provider>) })
  await act(settle)
  await act(settle)
}
const text = () => container.textContent
const asked = (command: string) => h.sent.filter((c) => c.command === command).map((c) => c.request)

describe('the Strike chart', () => {
  it('starts on the call at the money and asks for that contract’s bars alone', async () => {
    await open()
    expect(asked('market_strikes')).toContainEqual({ symbol: 'SPX' })
    expect(asked('market_bars')).toContainEqual({ contract_id: 'c2', tf: '2m', sessions: 5 })
    expect(text()).toContain('SIMULATED DATA')
    expect(text()).toContain('Complete history · 900 two-minute bars stored')
    expect(text()).toContain('Showing the latest 1 bars · 1 stored history (shaded) · 0 seen live · the call itself')
    expect(container.querySelector('select')?.textContent).toContain('6005 (at the money)')
  })

  it('opens on the contract of the address and says that a scanner skips it', async () => {
    h.answers.market_bars = { ...bars, contract_id: 'c1', bars: [], origins: [], heikin_ashi: [], moxy: [] }
    await open('contract=c1')
    expect(asked('market_bars')).toContainEqual({ contract_id: 'c1', tf: '2m', sessions: 5 })
    expect(text()).toContain('A scanner skips it until it is complete.')
    expect(text()).toContain('There are no bars of this option yet.')
  })

  it('does not show the bars of another contract', async () => {
    h.answers.market_bars = { ...bars, contract_id: 'other' }
    await open()
    expect(container.querySelector('[aria-label="Where the bars came from"]')).toBeNull()
    expect(container.querySelector('[role="alert"]')?.textContent).toContain('The chart could not be loaded')
  })

  it('names a real source instead of calling the figures simulated, and draws nothing before it knows', async () => {
    h.answers.market_history_readiness = ready('ibkr')
    await open()
    expect(text()).toContain('Source: IBKR')
    expect(text()).not.toContain('SIMULATED')
    act(() => { root.unmount() })
    root = createRoot(container)
    delete h.answers.market_history_readiness
    await open()
    expect(container.querySelector('select')).toBeNull()
    expect(text()).toContain('The source of the figures could not be loaded')
  })

  it('says that the strikes could not be loaded, or that there are none', async () => {
    delete h.answers.market_strikes
    await open()
    expect(container.querySelector('[role="alert"]')?.textContent).toContain('The strikes could not be loaded')
    act(() => { root.unmount() })
    root = createRoot(container)
    h.answers.market_strikes = { ...strikes, atm_strike: null, strikes: [] }
    await open()
    expect(text()).toContain('No SPX options are loaded')
  })

  it('keeps the pickers where a side has no strikes, and says which', async () => {
    await open()
    const put = [...container.querySelectorAll('button')].find((b) => b.textContent.startsWith('Put'))
    await act(async () => { put?.click(); await settle() })
    expect(text()).toContain('No SPX put options are loaded, so there is no chart.')
    expect(container.querySelector('select')).not.toBeNull()
    expect([...container.querySelectorAll('button')].some((b) => b.textContent.startsWith('Call'))).toBe(true)
  })

  it('asks for the app in a browser', async () => {
    h.inside = false
    await open()
    expect(h.sent).toEqual([])
    expect(text()).toContain('needs the Intellect app')
  })
})
