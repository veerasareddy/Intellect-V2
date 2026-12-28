// @vitest-environment jsdom
// The Analytics page over answers written for the test, in the form of the contract.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Statistics } from '@/contract/types'
import type { Transport } from '@/data/bridge'
import type * as StatisticsModule from '@/data/statistics'
import type * as TradesModule from '@/data/trades'
import { ShellContext } from '@/shared/shell'
import { AnalyticsPage } from './AnalyticsPage'

interface Held {
  inside: boolean; answers: Record<string, unknown>; readonly sent: { command: string; request: unknown }[]
  heard: { changed: (t: 'trades' | 'decisions' | 'mode') => void; lost: (t: 'trades' | 'decisions' | 'mode', why: string | null) => void } | null
}
const h = vi.hoisted((): Held => ({ inside: true, answers: {}, sent: [], heard: null }))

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
vi.mock('@/data/statistics', async (original) => {
  const real = await original<typeof StatisticsModule>()
  return { ...real, statisticsEngine: () => real.statisticsEngine(() => h.inside, transport) }
})
vi.mock('@/data/trades', async (original) => {
  const real = await original<typeof TradesModule>()
  return { ...real, tradesEngine: () => real.tradesEngine(() => h.inside, transport) }
})
vi.mock('@/data/storyTopics', () => ({ storyTopics: () => ({ follow: (heard: Held['heard']) => { h.heard = heard; return () => { h.heard = null } } }) }))

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const usd = (amount: string) => ({ amount, currency: 'USD' })
const figures = { trades: 6, win_pct: '0.5', expectancy: usd('10') }
const averages = { avg_win: usd('40'), avg_loss: null, profit_factor: null, risk_reward: null }
const full: Statistics = {
  provisional: 2, other_currency: 1,
  summary: {
    ...figures, ...averages, wins: 3, losses: 2, flat: 1, net: usd('60'), best: usd('90'), worst: usd('-40'), avg_hold_s: 300, win_streak: 2, loss_streak: 1,
    max_drawdown: usd('40'), from_peak: usd('15'),
  },
  curve: [{ trade_id: 'a', closed_ts_ns: 1, closed: 'x', total: '-10' }, { trade_id: 'b', closed_ts_ns: 2, closed: 'y', total: '60' }],
  strategies: [{ ...figures, ...averages, definition: { id: 's', version: 1, name: 'Opening drive' }, net: usd('60'), last_20_expectancy: usd('10') }],
  scanners: [{ ...figures, ...averages, trades: 4, definition: null, net: usd('-5'), last_20_expectancy: usd('-1') }],
  results: [{ of: 'WIN', trades: 3, share_pct: '0.5', avg_net: usd('40') }],
  exits: [{ of: 'HARD_STOP', trades: 2, share_pct: '0.3333', avg_net: usd('-40') }, { of: null, trades: 1, share_pct: '0.1667', avg_net: usd('0') }],
  sides: [{ of: 'CALL', trades: 6, share_pct: '1', avg_net: usd('10') }],
  entry_times: [{ time_zone: 'America/New_York', half_hours: [{ from: '11:30', ...figures }] }],
  vix: { buckets: [{ bucket: 'under_15', figures: null }, { bucket: '15_to_20', figures }], without_reading: 1 },
  blocked: { total: 4, reasons: [{ reason: { reason_code: 'VOG_NO_GO', message: 'The option scan said no' }, signals: 4, share_pct: '1' }] },
  execution: { brokers: [{ venue: 'sim', trades: 6, slippage: { entries: 5, avg_ticks: '-0.5' } }], fill_to_protection: { trades: 6, p50_ms: 120, p99_ms: 2400 } },
}
const nothing: Statistics = {
  ...full, provisional: 0, other_currency: 0, summary: null, curve: [], strategies: [], scanners: [], results: [], exits: [], sides: [], entry_times: [],
  vix: { buckets: [], without_reading: 0 }, blocked: { total: 0, reasons: [] }, execution: { brokers: [], fill_to_protection: null },
}
const mode = { environment: 'paper', dry_run: { paper: true, live: true }, manual_route: { paper: 'SIM', live: 'ACCOUNT' }, kill_switch: false, automated_book: 'DRY' }

let root: Root
let container: HTMLDivElement
const go = vi.fn()

beforeEach(() => {
  h.inside = true
  h.sent.length = 0
  h.answers = { mode_get: mode, stats_single: full }
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
  vi.useRealTimers()
})

const settle = () => new Promise((resolve) => { setTimeout(resolve) })
const open = async () => {
  act(() => { root.render(<ShellContext.Provider value={{ go } as never}><AnalyticsPage /></ShellContext.Provider>) })
  for (let i = 0; i < 4; i += 1) await act(settle)
}
const text = () => container.textContent
const asked = () => h.sent.filter((c) => c.command === 'stats_single').map((c) => c.request)
const region = (name: string) => container.querySelector(`[aria-label="${name}"]`)?.textContent ?? ''
const click = async (name: string) => {
  const found = [...container.querySelectorAll('button')].find((b) => b.textContent === name)
  await act(async () => { found?.click(); await settle() })
  await act(settle)
}

describe('Analytics on the engine', () => {
  it('says in a browser that it needs the app, and asks nothing', async () => {
    h.inside = false
    await open()
    expect(text()).toContain('needs the Intellect app')
    expect(h.sent).toEqual([])
  })
  it('says it is loading, and shows no figure, until the engine answers', async () => {
    h.answers.stats_single = new Promise(() => undefined)
    await open()
    expect(text()).toContain('Loading the statistics…')
    expect(container.querySelector('[aria-label="Headline statistics"]')).toBeNull()
  })
  it('says why the statistics could not be loaded', async () => {
    h.answers.stats_single = { reason_code: 'PLATFORM_NOT_READY', message: 'Intellect is not ready', evidence: {} }
    await open()
    expect(text()).toContain('The statistics could not be loaded. Intellect refused to answer: Intellect is not ready')
    expect(container.querySelector('[aria-label="Headline statistics"]')).toBeNull()
  })
  it('starts in the book that automated entries are made in, over all days, as Portfolio does', async () => {
    await open()
    expect(asked()).toEqual([{ book: 'DRY', days: null }])
    expect(text()).toContain('Counts final and revised receipts, in USD.')
    expect(text()).toContain('2 provisional trades are not counted yet.')
    expect(text()).toContain('1 trade in another currency is left out.')
    expect(text()).toContain('Dry-run trades are simulated')
  })
  it('asks for each range and book by name', async () => {
    await open()
    await click('Today')
    await click('7 days')
    await click('30 days')
    await click('All time')
    await click('Live')
    await click('Paper')
    expect(asked()).toEqual([
      { book: 'DRY', days: null }, { book: 'DRY', days: 1 }, { book: 'DRY', days: 7 }, { book: 'DRY', days: 30 }, { book: 'DRY', days: null },
      { book: 'LIVE', days: null }, { book: 'PAPER', days: null },
    ])
    expect(text()).not.toContain('Dry-run trades are simulated')
  })
  it('shows the headline figures of the engine, with their sample size', async () => {
    await open()
    const kpis = region('Headline statistics')
    expect(kpis).toContain('+$60.00Net P&L6 trades')
    expect(kpis).toContain('50.0%Win rate3 W · 2 L · 1 flat')
    expect(kpis).toContain('no lossesProfit factor')
    expect(kpis).toContain('+$10.00Expectancy')
    expect(kpis).toContain('5m 0sAverage hold')
    expect(kpis).toContain('-$40.00Max drawdown$15.00 below peak')
    expect(text()).toContain('Deepest fall-$40.00')
  })
  it('writes the share of each slice as the engine sent it', async () => {
    await open()
    expect(text()).toContain('Wins3 (50%)')
    expect(text()).toContain('Hard stop2 (33%)')
    expect(text()).toContain('CALL6 (100%)')
  })
  it('asks again when a decision is recorded', async () => {
    await open()
    await act(async () => { h.heard?.changed('decisions'); await settle() })
    expect(asked()).toHaveLength(2)
  })
  it('asks again when the date in New York changes, and not before', async () => {
    vi.useFakeTimers()
    vi.setSystemTime(new Date('2027-03-10T23:58:00-05:00'))
    act(() => { root.render(<ShellContext.Provider value={{ go } as never}><AnalyticsPage /></ShellContext.Provider>) })
    for (let i = 0; i < 4; i += 1) await act(() => vi.advanceTimersByTimeAsync(1))
    await act(() => vi.advanceTimersByTimeAsync(60_000))
    expect(asked()).toHaveLength(1)
    await act(() => vi.advanceTimersByTimeAsync(90_000))
    expect(asked()).toHaveLength(2)
  })
  it('marks a rate on fewer than five trades, and "at its peak" where nothing fell', async () => {
    h.answers.stats_single = { ...full, summary: full.summary && { ...full.summary, trades: 4, from_peak: usd('0'), max_drawdown: usd('0') } }
    await open()
    expect(region('Headline statistics')).toContain('1 flat · few trades')
    expect(region('Headline statistics')).toContain('Max drawdownat its peak')
  })
  it('shows "—", never zero, while no trade is counted', async () => {
    h.answers.stats_single = nothing
    await open()
    const kpis = region('Headline statistics')
    expect(kpis).toContain('—Net P&L0 trades')
    expect(kpis).toContain('—Win rate')
    expect(kpis).toContain('—Max drawdown')
    expect(text()).toContain('No counted trades in this range and book.')
    expect(text()).toContain('The curve starts with the first counted trade.')
    expect(text()).toContain('Longest win streak—')
    expect(text()).toContain('Counts final and revised receipts.')
  })
  it('shows each strategy and scanner, the curve, the risk and the wealth panel without a figure', async () => {
    await open()
    const rows = [...container.querySelectorAll('tbody tr')].map((r) => [...r.children].map((c) => c.textContent))
    expect(rows[0]).toEqual(['Opening drive', '6', '50.0%', '+$40.00', '—', '+$10.00', '+$10.00', 'no losses', '+$60.00'])
    expect(rows[1]).toEqual(['No strategy', '4', '50.0%*', '+$40.00', '—', '+$10.00', '-$1.00', 'no losses', '-$5.00'])
    expect(text()).toContain('+60.00 USD')
    expect(text()).toContain('2 counted trades')
    expect(text()).toContain('Longest win streak2 trades')
    expect(text()).toContain('Now below peak$15.00')
    const toneOf = (label: string) => [...container.querySelectorAll('span')].find((s) => s.textContent === label)?.nextElementSibling?.getAttribute('data-tone')
    expect([toneOf('Best trade'), toneOf('Worst trade')]).toEqual(['good', 'bad'])
    expect(text()).toContain('Intellect keeps no wealth plan yet')
    expect(text()).toContain('Book capital—Return on seed—This stage—Next target—')
    await click('Open Wealth →')
    expect(go).toHaveBeenCalledWith('wealth')
  })
  it('shows the times, the VIX, the ways of closing and what was blocked', async () => {
    await open()
    await click('Timing and context')
    expect(text()).toContain('Entry time, ET')
    expect(text()).toContain('11:30650.0%+$10.00')
    expect(text()).toContain('Under 150——')
    expect(text()).toContain('15 to 20650.0%+$10.00')
    expect(text()).toContain('1 trade has no VIX reading and is not in any row.')
    expect(text()).toContain('Hard stop233%-$40.00')
    expect(text()).toContain('Closed outside Intellect117%$0.00')
    expect(text()).toContain('The option scan said no VOG_NO_GO4100%')
    expect(text()).toContain('4 in range')
  })
  it('shows how well the orders were filled, and says the simulator is no measure', async () => {
    await open()
    await click('Execution')
    expect(text()).toContain('Simulator65−0.50 ticks')
    expect(text()).toContain('6120 ms2.4 s')
    expect(text()).toContain('not a measure of a real broker')
  })
  it('shows "—" for what was not measured, and no note about the simulator for a broker', async () => {
    h.answers.stats_single = { ...full, execution: { brokers: [{ venue: 'ibkr', trades: 2, slippage: null }], fill_to_protection: null } }
    await open()
    await click('Execution')
    expect(text()).toContain('IBKR2——')
    expect(text()).toContain('———')
    expect(text()).not.toContain('not a measure')
  })
  it('asks again when the engine says a trade changed, and marks the figures old when that fails or a topic is lost', async () => {
    await open()
    expect(text()).toContain('Analytics feed LIVE')
    await act(async () => { h.heard?.changed('trades'); await settle() })
    expect(asked()).toHaveLength(2)
    act(() => { h.heard?.lost('trades', 'Changes were missed on the way.') })
    expect(text()).toContain('Analytics feed STALE')
    expect(text()).toContain('Showing the last figures received. Changes were missed on the way.')
    act(() => { h.heard?.lost('trades', null) })
    expect(text()).toContain('Analytics feed LIVE')
    h.answers.stats_single = undefined
    await act(async () => { h.heard?.changed('trades'); await settle() })
    await act(settle)
    expect(region('Headline statistics')).toContain('+$60.00')
    expect(text()).toContain('Analytics feed STALE')
  })
})
