// @vitest-environment jsdom
// The study of a trade over answers written for the test, in the form of the contract.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Transport } from '@/data/bridge'
import type * as StudiesModule from '@/data/studies'
import type { ChartBars, Trade, TradeStudy } from '@/contract/types'
import { NewsContext } from '../news'
import { StudyButton } from './StudyButton'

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
vi.mock('@/data/studies', async (original) => {
  const real = await original<typeof StudiesModule>()
  return { ...real, studiesEngine: () => real.studiesEngine(() => h.inside, transport) }
})

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
HTMLDialogElement.prototype.showModal = function showModal() { this.open = true }
HTMLDialogElement.prototype.close = function close() { this.open = false }

const trade: Trade = {
  trade_id: 't-1', route: { manual_route: 'SIM' }, book: 'PAPER', origin: 'STRATEGY', strategy: null, scanner: { id: 's', version: 1, name: 'SPX calls' },
  decision_id: null, continues: null, config_version: 1, vix_at_entry: null, reconciling: false,
  opened: '2027-03-10T09:45:00-05:00', closed: '2027-03-10T09:55:00-05:00', qty: '2', entry_px: '3.1000', exit_px: '3.8000', exit_reason: 'MAX_HOLD',
  hold_s: 600, signal_to_fill_ms: 40, net: { amount: '138.00', currency: 'USD' }, return_on_premium_pct: '0.2226', receipt: null,
  contract: { contract_id: 'c', instrument: 'SPX', expiry: '20270310', strike: '6000.00', side: 'CALL' }, other_contract: null, state: 'CLOSED_FINAL',
}
const study: TradeStudy = { trade, vog: 'GO', shield: 'DAY', target_pct: '0.25', fills: [], currency: 'USD', time_zone: 'America/New_York', trigger: 'EMA crosses EMA', charts: null }

let root: Root
let container: HTMLDivElement

beforeEach(() => {
  h.inside = true
  h.sent.length = 0
  h.answers = { trades_study: study }
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
})

const settle = () => new Promise((resolve) => { setTimeout(resolve) })
const open = async () => {
  act(() => { root.render(<StudyButton tradeId="t-1" />) })
  await act(async () => { container.querySelector('button')?.click(); await settle() })
  await act(settle)
}
const text = () => container.textContent

describe('the study of a trade', () => {
  it('tells how the trade was taken and says that its bars are no longer kept', async () => {
    await open()
    expect(h.sent).toEqual([{ command: 'trades_study', request: { trade_id: 't-1' } }])
    expect(text()).toContain('SPX 6000 Call')
    expect(text()).toContain('SPX calls fired on EMA crosses EMA.')
    expect(text()).toContain('DAY shield, target +25%.')
    expect(text()).toContain('+$138.00 (22.3%)')
    expect(text()).toContain('The bars of this trade are no longer kept')
  })

  it('draws the two charts while the engine has the bars', async () => {
    const bars: ChartBars = {
      symbol: 'SPX', contract_id: null, tf: '15m', bars: [], origins: [], heikin_ashi: [], ema_8: [], ema_21: [], ema_50: [], ema_100: [], sma_18: [], hma_21: [],
      vwap: null, moxy: [], moxy_state: null,
    }
    h.answers.trades_study = { ...study, charts: { instrument: bars, option: { ...bars, tf: '2m', contract_id: 'c' } } }
    await open()
    expect(container.querySelector('[aria-label="SPX · 15m Heikin-Ashi with Hull MA 21"]')).not.toBeNull()
    expect(container.querySelector('[aria-label="SPX 6000 Call · 2m option chart"]')).not.toBeNull()
  })

  it('does not show the study of another trade', async () => {
    h.answers.trades_study = { ...study, trade: { ...trade, trade_id: 't-2' } }
    await open()
    expect(text()).toContain('could not be loaded')
    expect(text()).not.toContain('SPX 6000')
  })

  it('says that a study is old when it could not be asked for again', async () => {
    const news = { trades: 0, decisions: 0, scanners: 0, mode: 0, lost: null, retry: () => undefined }
    const at = (trades: number) => { act(() => { root.render(<NewsContext.Provider value={{ ...news, trades }}><StudyButton tradeId="t-1" /></NewsContext.Provider>) }) }
    at(0)
    await act(async () => { container.querySelector('button')?.click(); await settle() })
    expect(text()).not.toContain('seconds old')
    delete h.answers.trades_study
    at(1)
    await act(settle)
    expect(text()).toContain('SPX 6000 Call')
    expect(text()).toContain('seconds old')
  })

  it('gives the keyboard back to its button when the study is closed', async () => {
    await open()
    const close = [...container.querySelectorAll('dialog button')].at(0) as HTMLButtonElement
    await act(async () => { close.click(); await settle() })
    expect(container.querySelector('dialog')).toBeNull()
    expect(document.activeElement).toBe(container.querySelector('button'))
  })

  it('offers no study in a browser', () => {
    h.inside = false
    act(() => { root.render(<StudyButton tradeId="t-1" />) })
    expect(container.querySelector('button')).toBeNull()
  })
})
