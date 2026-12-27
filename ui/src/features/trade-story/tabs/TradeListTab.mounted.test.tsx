// @vitest-environment jsdom
// The Story tab and the Trade List over answers written for the test, in the form of the contract.
import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Transport } from '@/data/bridge'
import type * as StatisticsModule from '@/data/statistics'
import type * as StudioModule from '@/data/studioEngine'
import type * as TradesModule from '@/data/trades'
import type { Statistics, Trade } from '@/contract/types'
import { StoryTab } from './StoryTab'
import { TradeListTab } from './TradeListTab'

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
vi.mock('@/data/trades', async (original) => {
  const real = await original<typeof TradesModule>()
  return { ...real, tradesEngine: () => real.tradesEngine(() => h.inside, transport) }
})
vi.mock('@/data/statistics', async (original) => {
  const real = await original<typeof StatisticsModule>()
  return { ...real, statisticsEngine: () => real.statisticsEngine(() => h.inside, transport) }
})
vi.mock('@/data/studioEngine', async (original) => {
  const real = await original<typeof StudioModule>()
  return { ...real, studioEngine: () => (h.inside ? { list: () => Promise.resolve({ kind: 'answer', data: { definitions: [] } }) } : null) }
})

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const usd = (amount: string) => ({ amount, currency: 'USD' })
const trade: Trade = {
  trade_id: 't-1', route: { manual_route: 'SIM' }, book: 'PAPER', origin: 'STRATEGY', strategy: { id: 's', version: 1, name: 'Opening drive' },
  scanner: null, decision_id: null, continues: null, config_version: 1, vix_at_entry: null, reconciling: false,
  opened: '2027-03-10T09:45:00-05:00', closed: null, qty: '2', entry_px: '3.1000', exit_px: null, exit_reason: null,
  hold_s: null, signal_to_fill_ms: null, net: null, return_on_premium_pct: null, receipt: null,
  contract: { contract_id: 'c', instrument: 'SPX', expiry: '20270310', strike: '6000', side: 'PUT' }, other_contract: null, state: 'OPEN',
}
const summed: Statistics = {
  provisional: 1, other_currency: 0,
  summary: {
    wins: 2, losses: 1, flat: 0, net: usd('120.5'), best: usd('90'), worst: usd('-40'), avg_hold_s: 300, win_streak: 2, loss_streak: 1,
    max_drawdown: usd('40'), from_peak: usd('0'), trades: 3, win_pct: '0.6667', expectancy: usd('40.17'), avg_win: null, avg_loss: null,
    profit_factor: null, risk_reward: null,
  },
  curve: [], strategies: [], scanners: [], results: [], exits: [], sides: [], entry_times: [], vix: { buckets: [], without_reading: 0 },
  blocked: { total: 0, reasons: [] }, execution: { brokers: [], fill_to_protection: null },
}

let root: Root
let container: HTMLDivElement

beforeEach(() => {
  h.inside = true
  h.sent.length = 0
  h.answers = {
    mode_get: { environment: 'paper', dry_run: { paper: false, live: true }, manual_route: { paper: 'SIM', live: 'ACCOUNT' }, kill_switch: false, automated_book: 'PAPER' },
    system_status: { data_state: 'READY', sessions: { now: '2027-03-10T10:00:00-05:00', instruments: [] } },stats_single: summed, trades_list: { trades: [trade], more: false }, trades_get: trade,
  }
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
})

const settle = () => new Promise((resolve) => { setTimeout(resolve) })
const open = async (page: ReactNode) => {
  act(() => { root.render(page) })
  await act(settle)
  await act(settle)
}
const text = () => container.textContent
const asked = (command: string) => h.sent.filter((c) => c.command === command).map((c) => c.request)
const change = async (label: string, value: string) => {
  const field = container.querySelector<HTMLInputElement | HTMLSelectElement>(`[aria-label="${label}"]`)
  if (field === null) throw new Error(`no field ${label}`)
  await act(async () => {
    // The prototype's setter, so that React sees the change.
    Reflect.set(Object.getPrototypeOf(field) as object, 'value', value, field)
    field.dispatchEvent(new Event(field instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }))
    await settle()
  })
}
const press = async (found: HTMLElement | null | undefined) => {
  if (!found) throw new Error('nothing to press')
  await act(async () => { found.click(); await settle() })
}

describe('the Story tab', () => {
  it('shows the engine’s figures of the book in force, names it, and says what they leave out', async () => {
    await open(<StoryTab onOpen={() => undefined} />)
    expect(text()).toContain('Book: Paper')
    expect(text()).toContain('1 with a provisional receipt: not in these figures.')
    expect(text()).not.toContain('another currency')
    expect(container.querySelector('[aria-label="Win rate 67%"]')).not.toBeNull()
    expect(asked('stats_single')).toEqual(expect.arrayContaining([{ book: 'PAPER', days: 1 }, { book: 'PAPER', days: 7 }, { book: 'PAPER', days: null }]))
  })

  it('counts the book the engine names, whatever the environment, and never another', async () => {
    h.answers.mode_get = { environment: 'paper', dry_run: { paper: false, live: true }, manual_route: { paper: 'SIM', live: 'ACCOUNT' }, kill_switch: false, automated_book: 'DRY' }
    await open(<StoryTab onOpen={() => undefined} />)
    expect(text()).toContain('Book: Dry run')
    expect(asked('stats_single').map((r) => (r as { book: string }).book)).toEqual(['DRY', 'DRY', 'DRY'])
  })

  it('moves the owner nowhere with an answer that comes after they have left', async () => {
    const onOpen = vi.fn()
    let late: (value: unknown) => void = () => undefined
    h.answers.trades_get = new Promise((resolve) => { late = resolve })
    await open(<StoryTab onOpen={onOpen} />)
    await change('Search trades', 't-1')
    await press(container.querySelector<HTMLButtonElement>('button[type="submit"]'))
    await open(<p>another page</p>)
    await act(async () => { late(trade); await settle() })
    expect(onOpen).not.toHaveBeenCalled()
  })

  it('colours the win rate by the half, from the engine’s share', async () => {
    const tones = async (share: string) => {
      h.answers.stats_single = { ...summed, summary: { ...summed.summary, win_pct: share } }
      await open(<TradeListTab key={share} onOpen={() => undefined} />)
      return [...container.querySelectorAll('[data-tone]')].find((e) => e.textContent.startsWith('Win Rate'))?.getAttribute('data-tone')
    }
    expect([await tones('0.5000'), await tones('0.4999')]).toEqual(['good', 'bad'])
  })

  it('says that a cut list shows only its newest', async () => {
    h.answers.trades_list = { trades: [trade], more: true }
    await open(<TradeListTab onOpen={() => undefined} />)
    expect(text()).toContain('The newest 1 are shown.')
  })

  it('writes no completed trades as a dash, not as zero', async () => {
    h.answers.stats_single = { ...summed, provisional: 0, summary: null }
    await open(<StoryTab onOpen={() => undefined} />)
    expect(text()).toContain('No completed trades')
    expect(container.querySelector('[aria-label="Win rate unknown"]')).not.toBeNull()
    expect(text()).not.toContain('$0')
  })

  it('says that the figures could not be loaded instead of showing any', async () => {
    delete h.answers.stats_single
    await open(<StoryTab onOpen={() => undefined} />)
    expect(container.querySelector('[role="alert"]')?.textContent).toContain('The figures could not be loaded')
    expect(text()).not.toContain('Today P&L')
  })

  it('opens the trade the engine finds by its id', async () => {
    const onOpen = vi.fn()
    await open(<StoryTab onOpen={onOpen} />)
    await change('Search trades', '#t-1')
    await press(container.querySelector<HTMLButtonElement>('button[type="submit"]'))
    expect(asked('trades_get')).toEqual([{ trade_id: 't-1' }])
    expect(onOpen).toHaveBeenCalledWith('t-1')
  })

  it('asks for the app in a browser', async () => {
    h.inside = false
    await open(<StoryTab onOpen={() => undefined} />)
    expect(h.sent).toEqual([])
    expect(text()).toContain('Story')
  })
})

describe('the Trade List', () => {
  const cells = () => [...container.querySelectorAll('tbody td')].map((c) => c.textContent)

  it('shows each trade as the engine sent it, with "—" for what it does not have', async () => {
    await open(<TradeListTab onOpen={() => undefined} />)
    // Scanner, exit, result and latency.
    expect(cells().slice(3)).toEqual(['Opening drive', '—', '3.10', '—', '—', '—', 'Active', 'Paper'])
  })

  it('asks the engine to filter, and hides only by the view', async () => {
    await open(<TradeListTab onOpen={() => undefined} />)
    await change('Direction', 'CALL')
    await change('Session date', '2027-03-09')
    expect(asked('trades_list').at(-1)).toMatchObject({ side: 'CALL', day: '20270309', result: null, book: null })
    await press([...container.querySelectorAll<HTMLButtonElement>('[role="tab"]')].find((b) => b.textContent.includes('Rejected')))
    expect(text()).toContain('No trade was given up for these filters.')
  })

  it('says why a trade was not traded, in the words of the engine', async () => {
    h.answers.trades_list = { trades: [{ ...trade, state: 'ABANDONED', not_sent: { reason_code: 'X_CODE', message: 'The risk limit refused it.' } }], more: false }
    await open(<TradeListTab onOpen={() => undefined} />)
    expect(text()).toContain('The risk limit refused it.')
    expect(text()).toContain('Not traded')
    expect(text()).not.toContain('X_CODE')
  })
})
