// @vitest-environment jsdom
// The page follows the topics and asks again only when one of them tells of a change.
import { act, StrictMode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Transport } from '@/data/bridge'
import type * as StatisticsModule from '@/data/statistics'
import type * as TopicsModule from '@/data/storyTopics'
import type * as TradesModule from '@/data/trades'
import { ShellContext, type Shell } from '@/shared/shell'
import { TradeStoryPage } from './TradeStoryPage'

interface Held { answers: Record<string, unknown>; refuse: boolean; readonly channels: Map<string, unknown>; readonly sent: { command: string; request: unknown }[] }
const h = vi.hoisted((): Held => ({ answers: {}, refuse: false, channels: new Map(), sent: [] }))

const transport: Transport = {
  invoke: (command, args) => {
    h.sent.push({ command, request: args.request })
    if (command === 'subscribe') (args.request as { topics: string[] }).topics.forEach((topic) => { h.channels.set(topic, args.channel) })
    if (command === 'subscribe') return Promise.resolve(h.refuse ? { reason_code: 'NOT_READY', message: 'The engine is not ready.', evidence: {} } : null)
    if (command === 'unsubscribe' || command === 'resync') return Promise.resolve(null)
    const held = h.answers[command]
    const answer = typeof held === 'function' ? (held as (request: unknown) => unknown)(args.request) : held
    return answer === undefined ? Promise.reject(new Error('not answered')) : Promise.resolve(answer)
  },
  channel: (onMessage) => onMessage,
  now: () => 0,
  randomBytes: (length) => new Uint8Array(length),
  after: () => () => undefined,
}
vi.mock('@/data/trades', async (original) => {
  const real = await original<typeof TradesModule>()
  return { ...real, tradesEngine: () => real.tradesEngine(() => true, transport) }
})
vi.mock('@/data/statistics', async (original) => {
  const real = await original<typeof StatisticsModule>()
  return { ...real, statisticsEngine: () => real.statisticsEngine(() => true, transport) }
})
vi.mock('@/data/storyTopics', async (original) => {
  const real = await original<typeof TopicsModule>()
  return { ...real, storyTopics: () => real.storyTopics(() => true, transport) }
})
vi.mock('@/data/studioEngine', () => ({ studioEngine: () => ({ list: () => Promise.resolve({ kind: 'answer', data: { definitions: [] } }) }) }))

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const TOPICS = [['trades', 'decisions', 'scanners'], ['mode']]
const message = (topic: string, kind: string, seq: number, data: unknown) => ({ v: 1, topic, kind, seq, ts_ns: 1, data })
const snapshot = message('trades', 'snapshot', 0, { trades: [], more: false })
const mode = { environment: 'paper', dry_run: { paper: false, live: true }, manual_route: { paper: 'SIM', live: 'ACCOUNT' }, kill_switch: false, automated_book: 'PAPER' }
const usd = (amount: string) => ({ amount, currency: 'USD' })
const trade = {
  trade_id: 't-1', route: { manual_route: 'SIM' }, book: 'PAPER', origin: 'MANUAL', strategy: null, scanner: null, decision_id: null, continues: null,
  config_version: 1, vix_at_entry: null, reconciling: false, opened: null, closed: null, qty: '1', entry_px: null, exit_px: null, exit_reason: null,
  hold_s: null, signal_to_fill_ms: null, net: usd('1'), return_on_premium_pct: null, receipt: null, contract: null, other_contract: 'X', state: 'PLANNED',
}

let root: Root
let container: HTMLDivElement

beforeEach(() => {
  vi.useFakeTimers()
  h.sent.length = 0
  h.refuse = false
  h.answers = {
    mode_get: { environment: 'paper', dry_run: { paper: false, live: true }, manual_route: { paper: 'SIM', live: 'ACCOUNT' }, kill_switch: false, automated_book: 'PAPER' },
    stats_single: { provisional: 0, other_currency: 0, summary: null, curve: [], strategies: [], scanners: [], results: [], exits: [], sides: [], entry_times: [], vix: { buckets: [], without_reading: 0 }, blocked: { total: 0, reasons: [] }, execution: { brokers: [], fill_to_protection: null } },
  }
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
  vi.useRealTimers()
})

const settle = () => act(async () => { await vi.advanceTimersByTimeAsync(1) })
const wait = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms) })
const shell: Shell = { current: 'trade-center', items: [], params: new URLSearchParams(), go: () => undefined }
const open = async (strict = false) => {
  const page = <ShellContext.Provider value={shell}><TradeStoryPage /></ShellContext.Provider>
  act(() => { root.render(strict ? <StrictMode>{page}</StrictMode> : page) })
  await settle()
  await settle()
}
const asked = (command: string) => h.sent.filter((c) => c.command === command).length
const hear = async (one: ReturnType<typeof message>) => {
  await act(async () => { (h.channels.get(one.topic) as (message: unknown) => void)(one); await vi.advanceTimersByTimeAsync(1) })
  await settle()
}

describe('the topics of Trade Story', () => {
  it('subscribes once to the four topics, also where the page is mounted twice, and ends them when left', async () => {
    await open(true)
    const told = (op: string) => h.sent.filter((c) => c.command === op).map((c) => c.request)
    expect(told('subscribe')).toEqual(TOPICS.map((topics) => ({ op: 'subscribe', topics })))
    expect(asked('unsubscribe')).toBe(0)
    act(() => { root.render(<p>gone</p>) })
    await settle()
    expect(told('unsubscribe')).toEqual(expect.arrayContaining(TOPICS.map((topics) => ({ op: 'unsubscribe', topics }))))
    expect(asked('unsubscribe')).toBe(2)
  })

  it('asks nothing while nothing changes, and again when a topic tells of a change', async () => {
    await open()
    await hear(snapshot)
    const before = h.sent.length
    await wait(600_000)
    expect(h.sent.length).toBe(before)
    const figures = asked('stats_single')
    const modes = asked('mode_get')
    await hear(message('trades', 'delta', 1, trade))
    expect(asked('stats_single')).toBe(figures + 3)
    // The book in force has a topic of its own: a trade's change says nothing of it.
    expect(asked('mode_get')).toBe(modes)
    await hear(message('mode', 'snapshot', 0, mode))
    expect(asked('mode_get')).toBe(modes + 1)
  })

  it('says that what is shown may be old while the topics cannot be had, and follows them anew on demand', async () => {
    h.refuse = true
    await open()
    expect(container.textContent).toContain('what is shown may be old. The engine is not ready.')
    h.refuse = false
    await act(async () => { [...container.querySelectorAll('button')].find((b) => b.textContent === 'Try again')?.click(); await vi.advanceTimersByTimeAsync(1) })
    await settle()
    expect(asked('subscribe')).toBe(4)
    await hear(snapshot)
    expect(container.textContent).not.toContain('may be old')
  })

  it('says it of a missed change, until a new snapshot stands', async () => {
    await open()
    await hear(snapshot)
    await hear(message('trades', 'delta', 7, trade))
    expect(container.textContent).toContain('Changes were missed on the way.')
    expect(h.sent.find((c) => c.command === 'resync')?.request).toEqual({ op: 'resync', topic: 'trades' })
    await hear(message('trades', 'snapshot', 8, { trades: [], more: false }))
    expect(container.textContent).not.toContain('may be old')
  })

  it('gives each message to the topic it names', async () => {
    await open()
    await hear(message('scanners', 'snapshot', 0, { scanners: [] }))
    await hear(message('scanners', 'delta', 5, { scanners: [] }))
    expect(h.sent.find((c) => c.command === 'resync')?.request).toEqual({ op: 'resync', topic: 'scanners' })
  })

  it('tries a question that failed a few times and then waits for a change', async () => {
    delete h.answers.mode_get
    await open()
    await wait(600_000)
    expect(asked('mode_get')).toBe(4)
    await hear(message('mode', 'snapshot', 0, mode))
    expect(asked('mode_get')).toBe(5)
  })
})

describe('figures side by side, and the way back to the list', () => {
  const sleeve = () => h.answers.stats_single

  it('says that a day’s figures are old when only their question fails', async () => {
    await open()
    await hear(snapshot)
    await hear(message('mode', 'snapshot', 0, mode))
    expect(container.textContent).not.toContain('seconds old')
    const answer = sleeve()
    h.answers.stats_single = (request: { days: number | null }) => (request.days === 1 ? undefined : answer)
    await hear(message('trades', 'delta', 1, trade))
    expect(container.textContent).toContain('seconds old')
  })

  it('asks the book anew when the mode changes, and counts its figures', async () => {
    await open()
    await hear(message('mode', 'snapshot', 0, mode))
    h.answers.mode_get = { ...mode, automated_book: 'LIVE' }
    await hear(message('mode', 'delta', 1, { ...mode, automated_book: 'LIVE' }))
    expect(container.textContent).toContain('Book: Live')
  })

  it('counts no pill while there is no list', async () => {
    const at: Shell = { ...shell, params: new URLSearchParams({ tab: 'trades' }) }
    act(() => { root.render(<ShellContext.Provider value={at}><TradeStoryPage /></ShellContext.Provider>) })
    await settle()
    expect([...container.querySelectorAll('[role="tablist"][aria-label="View"] [role="tab"]')].map((t) => t.textContent.slice(-1))).toEqual(['—', '—', '—', '—'])
  })

  it('gives the keyboard back to the trade that was opened from the list, and leaves the filters as they were', async () => {
    h.answers.system_status = { data_state: 'READY', sessions: { now: '2027-03-10T10:00:00-05:00', instruments: [] } }
    h.answers.trades_list = { trades: [trade], more: false }
    const go = vi.fn()
    const at = (params: Record<string, string>) => {
      const value: Shell = { ...shell, go, params: new URLSearchParams(params) }
      act(() => { root.render(<ShellContext.Provider value={value}><TradeStoryPage /></ShellContext.Provider>) })
    }
    at({ tab: 'trades' })
    await settle()
    await settle()
    const button = () => container.querySelector<HTMLButtonElement>('tbody button')
    const side = () => container.querySelector<HTMLSelectElement>('[aria-label="Direction"]')
    await act(async () => {
      Reflect.set(HTMLSelectElement.prototype, 'value', 'CALL', side())
      side()?.dispatchEvent(new Event('change', { bubbles: true }))
      await vi.advanceTimersByTimeAsync(1)
    })
    await settle()
    act(() => { button()?.click() })
    expect(go).toHaveBeenCalledWith('trade-center', { tab: 'story', trade: 't-1', from: 'trades' })
    at({ tab: 'story', trade: 't-1', from: 'trades' })
    await settle()
    const back = [...container.querySelectorAll('button')].find((b) => b.textContent === '← Back to Trade List')
    act(() => { back?.click() })
    expect(go).toHaveBeenLastCalledWith('trade-center', { tab: 'trades' })
    at({ tab: 'trades' })
    await settle()
    await settle()
    expect(side()?.value).toBe('CALL')
    expect(document.activeElement).toBe(button())
  })
})
