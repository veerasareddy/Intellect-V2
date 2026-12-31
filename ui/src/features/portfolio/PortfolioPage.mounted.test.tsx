// @vitest-environment jsdom
// The Portfolio page over answers written for the test, in the form of the contract.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Portfolio, Statistics, Trade } from '@/contract/types'
import type { Transport } from '@/data/bridge'
import type * as EngineModule from '@/data/portfolioEngine'
import type * as StatisticsModule from '@/data/statistics'
import type * as StudiesModule from '@/data/studies'
import type * as TradesModule from '@/data/trades'
import { downloadText } from '@/shared/download'
import { ShellContext } from '@/shared/shell'
import { PortfolioPage } from './PortfolioPage'

interface Held {
  inside: boolean; answers: Record<string, unknown>; readonly sent: { command: string; request: unknown }[]
  heard: { changed: (t: 'trades' | 'mode') => void; lost: (t: 'trades' | 'mode', why: string | null) => void } | null
}
const h = vi.hoisted((): Held => ({ inside: true, answers: {}, sent: [], heard: null }))

const transport: Transport = {
  invoke: (command, args) => {
    h.sent.push({ command, request: args.request })
    const answer = h.answers[command]
    if (typeof answer === 'function') return Promise.resolve((answer as (request: unknown) => unknown)(args.request))
    return answer === undefined ? Promise.reject(new Error('not answered')) : Promise.resolve(answer)
  },
  channel: () => ({}),
  now: () => 0,
  randomBytes: (length) => new Uint8Array(length),
  after: () => () => undefined,
}
vi.mock('@/data/portfolioEngine', async (original) => {
  const real = await original<typeof EngineModule>()
  return { ...real, portfolioEngine: () => real.portfolioEngine(() => h.inside, transport) }
})
vi.mock('@/data/statistics', async (original) => {
  const real = await original<typeof StatisticsModule>()
  return { ...real, statisticsEngine: () => real.statisticsEngine(() => h.inside, transport) }
})
vi.mock('@/data/trades', async (original) => {
  const real = await original<typeof TradesModule>()
  return { ...real, tradesEngine: () => real.tradesEngine(() => h.inside, transport) }
})
vi.mock('@/data/studies', async (original) => {
  const real = await original<typeof StudiesModule>()
  return { ...real, studiesEngine: () => real.studiesEngine(() => h.inside, transport) }
})
vi.mock('@/data/recordTopics', () => ({ recordTopics: () => (heard: Held['heard']) => { h.heard = heard; return () => { h.heard = null } } }))
vi.mock('@/shared/download', () => ({ downloadText: vi.fn() }))

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
// jsdom has no dialog of its own.
Object.assign(HTMLDialogElement.prototype, { showModal: vi.fn(), close: vi.fn() })

const usd = (amount: string) => ({ amount, currency: 'USD' })
const trade = (over: Partial<Trade> = {}): Trade => ({
  trade_id: 't-1', route: { manual_route: 'SIM' }, book: 'PAPER', origin: 'STRATEGY', strategy: { id: 's', version: 1, name: 'Opening drive' },
  scanner: null, decision_id: null, continues: null, config_version: 1, vix_at_entry: null, reconciling: false,
  opened: '2027-03-10T11:45:57-05:00', closed: '2027-03-10T11:55:42-05:00', qty: '1', entry_px: '4.70', exit_px: '5.90', exit_reason: 'FILL_PROTECTION',
  hold_s: 585, signal_to_fill_ms: null, net: usd('116.70211'), return_on_premium_pct: '0.2483', receipt: { receipt_id: 'r', status: 'FINAL' },
  contract: { contract_id: 'c', instrument: 'SPX', expiry: '20270310', strike: '6015.00', side: 'CALL' }, other_contract: null, state: 'CLOSED_FINAL', ...over,
} as Trade)
const stats: Statistics = {
  provisional: 1, other_currency: 0,
  summary: {
    wins: 3, losses: 1, flat: 0, net: usd('150'), best: usd('116.70211'), worst: usd('-40'), avg_hold_s: 300, win_streak: 2, loss_streak: 1,
    max_drawdown: usd('40'), from_peak: usd('0'), trades: 4, win_pct: '0.75', expectancy: usd('37.5'), avg_win: usd('63.33'), avg_loss: usd('-40'),
    profit_factor: '4.75', risk_reward: '1.58',
  },
  curve: [], strategies: [], scanners: [],
  results: [{ of: 'WIN', trades: 3, share_pct: '0.75', avg_net: usd('63.33') }, { of: 'LOSS', trades: 1, share_pct: '0.25', avg_net: usd('-40') }],
  exits: [], sides: [], entry_times: [], vix: { buckets: [], without_reading: 0 }, blocked: { total: 0, reasons: [] },
  execution: { brokers: [], fill_to_protection: null },
}
const account = { account: 'SIM ••••0001', balance: null, positions: 1, today_pnl: usd('12.5') }
const cards: Portfolio = { cards: [{ venue: 'sim', account }, { venue: 'ibkr', account: null }, { venue: 'tastytrade', account: null }] }
const venues = { venues: [{ id: 'ibkr', state: null, accounts: [] }, { id: 'tastytrade', state: null, accounts: [] }] }
const growth = { curves: [{ account: 'SIM ••••0001', currency: 'USD', points: [{ trade_id: 't-1', closed_ts_ns: 1, closed: '2027-03-10T11:55:42-05:00', total: '116.70211' }] }] }
const mode = (over: object = {}) => ({ environment: 'paper', dry_run: { paper: true, live: true }, manual_route: { paper: 'SIM', live: 'ACCOUNT' }, kill_switch: false, automated_book: 'DRY', ...over })

let root: Root
let container: HTMLDivElement
const go = vi.fn()

beforeEach(() => {
  h.inside = true
  h.sent.length = 0
  h.answers = { portfolio_summary: cards, venues_list: venues, portfolio_growth: growth, trades_list: { trades: [trade()], more: false }, mode_get: mode(), stats_single: stats }
  vi.mocked(downloadText).mockClear()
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
  act(() => { root.render(<ShellContext.Provider value={{ go } as never}><PortfolioPage /></ShellContext.Provider>) })
  for (let i = 0; i < 4; i += 1) await act(settle)
}
const text = () => container.textContent
const region = (name: string) => container.querySelector(`[aria-label="${name}"]`)?.textContent ?? ''
const asked = (command: string) => h.sent.filter((c) => c.command === command).map((c) => c.request)
const cells = () => [...container.querySelectorAll('tbody tr')].map((r) => [...r.querySelectorAll('td')].map((c) => c.textContent))
const click = async (name: string) => {
  const found = [...container.querySelectorAll('button')].find((b) => b.textContent === name || b.getAttribute('aria-label') === name)
  await act(async () => { found?.click(); await settle() })
}

describe('Portfolio on the engine', () => {
  it('says in a browser that it needs the app, and asks nothing', async () => {
    h.inside = false
    await open()
    expect(text()).toContain('needs the Intellect app')
    expect(h.sent).toEqual([])
  })
  it('says it is loading until the engine answers', async () => {
    h.answers = { portfolio_summary: () => new Promise(() => undefined), trades_list: () => new Promise(() => undefined) }
    await open()
    expect(text()).toContain('Loading The accounts')
    expect(text()).toContain('Loading The trade log')
    expect(text()).toContain('Connecting…')
    expect(container.querySelector('table')).toBeNull()
  })
  it('says which part could not be loaded, and why, and shows no figure for it', async () => {
    h.answers = { ...h.answers, portfolio_summary: { reason_code: 'PLATFORM_NOT_READY', message: 'Intellect is not ready', evidence: {} }, trades_list: undefined }
    await open()
    expect(text()).toContain('The accounts could not be loaded. Intellect refused to answer: Intellect is not ready')
    expect(text()).toContain('The trade log could not be loaded.')
    expect(container.querySelector('[aria-label="Simulator"]')).toBeNull()
  })
  it('shows the accounts as the engine sends them, with "—" for what it does not give', async () => {
    await open()
    const sim = region('Simulator')
    expect(sim).toContain('SIM ••••0001 · PAPER · simulated')
    expect(sim).toContain('Net Liquidation—')
    expect(sim).toContain('Buying Power—')
    expect(sim).toContain('Today P/L+$12.50')
    expect(sim).toContain('Positions1 open')
    expect(sim).toContain('Day Trades Left—')
    expect(sim).toContain('All-Time P/L—Intellect does not total this for an account yet.')
    expect(sim).toContain('The simulator has no balance of its own.')
    expect(region('IBKR, not linked')).toContain('not linked')
    expect(region('Tastytrade, not linked')).toContain('not linked')
  })
  it('shows the broker balances where the engine has them, and nothing of a broker that is not connected', async () => {
    const balance = { net_liquidation: usd('25000.4'), buying_power: usd('50000'), cash: usd('100.25'), day_trades_left: 1, at: null }
    h.answers.portfolio_summary = { cards: [{ venue: 'ibkr', account: { ...account, balance } }, { venue: 'tastytrade', account: { ...account, balance } }] }
    h.answers.venues_list = { venues: [{ id: 'ibkr', state: 'READY', accounts: [] }, { id: 'tastytrade', state: 'DOWN', accounts: [] }] }
    await open()
    expect(region('IBKR')).toContain('Net Liquidation$25,000')
    expect(region('IBKR')).toContain('Cash$100.25')
    expect(region('IBKR')).toContain('Day Trades Left1')
    expect(region('IBKR')).not.toContain('has not reported')
    expect(region('Tastytrade')).toContain('Not connected (offline)')
    expect(region('Tastytrade')).not.toContain('25,000')
    expect(text()).toContain('Broker Connected')
  })
  it('does not call the simulator a connected broker', async () => {
    h.answers.venues_list = { venues: [{ id: 'ibkr', state: 'DOWN', accounts: [] }, { id: 'sim', state: 'READY', accounts: [] }] }
    await open()
    expect(text()).toContain('Broker Offline')
    expect(text()).not.toContain('Broker Connected')
  })
  it('says that no broker is linked, as a fact and not as a broker offline, that automated entries are in Dry Run, and keeps Spreads to one line without figures', async () => {
    await open()
    expect(text()).toContain('No broker linked')
    expect(text()).not.toContain('Broker Offline')
    expect(text()).toContain('DRY RUN')
    expect(text()).toContain('SPREADS— open— closed— realizedIntellect does not count spreads yet.')
    await click('Open Spreads →')
    expect(go).toHaveBeenCalledWith('spread-manager')
  })
  it('shows no Dry Run chip when the engine says it is off', async () => {
    h.answers.mode_get = mode({ dry_run: { paper: false, live: true }, automated_book: 'PAPER' })
    await open()
    expect(text()).not.toContain('DRY RUN')
  })
  it('lists every closed trade with the state of its receipt, and no open one', async () => {
    h.answers.trades_list = {
      trades: [
        trade(), trade({ trade_id: 't-2', receipt: { receipt_id: 'r2', status: 'PROVISIONAL' } }),
        trade({ trade_id: 't-3', receipt: { receipt_id: 'r3', status: 'REVISED' }, book: 'DRY' }),
        trade({ trade_id: 't-4', receipt: { receipt_id: 'r4', status: 'VOID' }, net: null }),
        trade({ trade_id: 't-5', receipt: null }), trade({ trade_id: 'open', closed: null, state: 'OPEN' }),
      ],
      more: false,
    }
    await open()
    const rows = cells()
    expect(rows).toHaveLength(5)
    expect(rows.map((r) => r[13])).toEqual(['Final', 'Provisional', 'Revised', 'Void (not counted)', '—'])
    expect(rows[0]).toEqual(['#t-1Paper','SPX 6015 Call', 'Opening drive', expect.stringContaining('CALL'), '1', '$4.70', '$5.90', '+$116.70', '+24.8%',expect.any(String), '9m 45s', 'Simulator', expect.stringContaining('Target'), 'Final', ''])
    expect(rows[2]?.[0]).toContain('Dry run')
    expect(rows[3]?.[7]).toBe('—')
    expect(text()).toContain('TRADE LOG (5)')
  })
  it('asks for the older pages until the engine has no more', async () => {
    h.answers.trades_list = (request: { before: string | null }) => (request.before === null
      ? { trades: [trade()], more: true }
      : { trades: [trade({ trade_id: 't-0' })], more: false })
    await open()
    expect(asked('trades_list').map((r) => (r as { before: string | null }).before)).toEqual([null, 't-1'])
    expect(cells()).toHaveLength(2)
  })
  it('writes every closed trade to the file, as the engine wrote it', async () => {
    await open()
    await click('Export CSV')
    const [name, body] = vi.mocked(downloadText).mock.calls[0] ?? []
    expect(name).toMatch(/^portfolio_\d{4}-\d{2}-\d{2}\.csv$/)
    expect(body).toContain('t-1,SPX 6015 Call,Opening drive,CALL,1,4.70,5.90,116.70211,USD,0.2483,2027-03-10T11:45:57-05:00,2027-03-10T11:55:42-05:00,585,Simulator,FILL_PROTECTION,FINAL,PAPER')
  })
  it('lists a trade that is flat and not yet final, with "—" for what it does not have yet', async () => {
    h.answers.trades_list = {
      trades: [
        trade({ trade_id: 't-6', state: 'FLAT_PENDING_FINAL', closed: null, hold_s: null, net: null, return_on_premium_pct: null, receipt: { receipt_id: 'r6', status: 'PROVISIONAL' } }),
        trade({ trade_id: 'x', state: 'EXITING', closed: null }),
      ],
      more: false,
    }
    await open()
    const rows = cells()
    expect(rows).toHaveLength(1)
    expect([rows[0]?.[7], rows[0]?.[8], rows[0]?.[10], rows[0]?.[13]]).toEqual(['—', '—', '—', 'Provisional'])
  })
  it('writes a loss as a number in the file and keeps a formula a text', async () => {
    h.answers.trades_list = { trades: [trade({ net: usd('-40.00000'), return_on_premium_pct: '-0.1', strategy: { id: 's', version: 1, name: '=1+1' } })], more: false }
    await open()
    expect(cells()[0]?.[8]).toBe('−10.0%')
    await click('Export CSV')
    const body = vi.mocked(downloadText).mock.calls[0]?.[1]
    expect(body).toContain(",'=1+1,")
    expect(body).toContain(',-40.00000,USD,-0.1,')
  })
  it('asks for the broker states in the rhythm of the cards', async () => {
    vi.useFakeTimers()
    h.answers.venues_list = { venues: [{ id: 'ibkr', state: 'READY', accounts: [] }] }
    act(() => { root.render(<ShellContext.Provider value={{ go } as never}><PortfolioPage /></ShellContext.Provider>) })
    for (let i = 0; i < 4; i += 1) await act(() => vi.advanceTimersByTimeAsync(1))
    expect(text()).toContain('Broker Connected')
    h.answers.venues_list = { venues: [{ id: 'ibkr', state: 'DOWN', accounts: [] }] }
    await act(() => vi.advanceTimersByTimeAsync(5_100))
    expect(text()).toContain('Broker Offline')
  })
  it.each([
    ['stats_single', 'Intellect gave no answer'],
    ['mode_get', 'Intellect gave no answer'],
    ['portfolio_growth', 'Intellect gave no answer'],
  ])('says when the first question %s fails, and marks the page', async (command, words) => {
    h.answers[command] = undefined
    await open()
    expect(text()).toContain('Feed STALE')
    expect(region('Trade results and statistics')).toContain(words)
    expect(region('Trade results and statistics')).not.toContain('Loading')
  })
  it('shows the statistics of the book in force, over all days, with their sample size', async () => {
    await open()
    expect(asked('stats_single')).toEqual([{ book: 'DRY', days: null }])
    const panel = region('Trade results and statistics')
    expect(panel).toContain('TRADE STATS · Dry run book')
    expect(panel).toContain('Win Rate75.0%')
    expect(panel).toContain('Profit Factor4.75')
    expect(panel).toContain('Wins / Losses3 / 1')
    expect(panel).toContain('Avg Winner+$63.33')
    expect(panel).toContain('Avg Loser-$40.00')
    expect(panel).toContain('Total P/L+$150.00')
    expect([...container.querySelectorAll('[aria-label="Trade results and statistics"] dd')].slice(3, 5).map((d) => d.getAttribute('data-tone'))).toEqual(['good', 'bad'])
    expect(panel).toContain('4 counted trades. 1 with a provisional receipt: not in these figures.')
    expect(panel).toContain('TRADE RESULTS · SIM ••••0001')
    expect(panel).toContain('Dry-run trades are simulated and are not in it.')
    const bar = container.querySelector('[aria-label="3 wins, 0 flat, 1 losses"]')
    expect([...(bar?.querySelectorAll<HTMLElement>('[data-kind]') ?? [])].map((s) => s.style.getPropertyValue('--share'))).toEqual(['75%', '0%', '25%'])
  })
  it('keeps no study that names another trade than the one asked for', async () => {
    h.answers.trades_study = { trade: trade({ trade_id: 't-2' }), vog: null, shield: null, target_pct: null, currency: 'USD', time_zone: 'America/New_York', trigger: null, charts: null, fills: [] }
    await open()
    await click('Study trade t-1: how it was taken')
    await act(settle)
    expect(document.body.textContent).toContain('This trade’s study could not be loaded. The answer of Intellect did not fit what was asked.')
  })
  it('says the figures are old when the accounts have not been answered for a while', async () => {
    vi.useFakeTimers()
    act(() => { root.render(<ShellContext.Provider value={{ go } as never}><PortfolioPage /></ShellContext.Provider>) })
    for (let i = 0; i < 4; i += 1) await act(() => vi.advanceTimersByTimeAsync(1))
    expect(text()).toContain('Feed LIVE')
    h.answers.portfolio_summary = () => new Promise(() => undefined)
    await act(() => vi.advanceTimersByTimeAsync(30_000))
    expect(text()).toContain('Feed STALE')
  })
  it('shows "—" and no bar while no trade is counted, and no curve while none has closed', async () => {
    h.answers.stats_single = { ...stats, provisional: 0, summary: null, results: [] }
    h.answers.portfolio_growth = { curves: [] }
    h.answers.trades_list = { trades: [], more: false }
    await open()
    const panel = region('Trade results and statistics')
    expect(panel).toContain('Win Rate—')
    expect(panel).toContain('Total P/L—')
    expect(panel).toContain('No counted trades yet.')
    expect(panel).toContain('there is no curve')
    expect(text()).toContain('No closed trades yet')
    expect(text()).not.toContain('Export CSV')
  })
  it('asks again when the engine says a trade changed, and marks what it shows as old when a topic is lost', async () => {
    await open()
    expect(text()).toContain('Feed LIVE')
    h.answers.trades_list = { trades: [trade(), trade({ trade_id: 't-9' })], more: false }
    await act(async () => { h.heard?.changed('trades'); await settle() })
    await act(settle)
    expect(cells()).toHaveLength(2)
    act(() => { h.heard?.lost('trades', 'Changes were missed on the way.') })
    expect(text()).toContain('Feed STALE')
    expect(text()).toContain('Changes were missed on the way. What is shown may be out of date.')
  })
  it('marks what it keeps as old when a question fails', async () => {
    await open()
    h.answers.trades_list = undefined
    await act(async () => { h.heard?.changed('trades'); await settle() })
    await act(settle)
    expect(cells()).toHaveLength(1)
    expect(text()).toContain('Feed STALE')
  })
  it('opens the study of a trade from the engine and names it', async () => {
    h.answers.trades_study = {
      trade: trade(), vog: 'GO', shield: null, target_pct: '0.25', currency: 'USD', time_zone: 'America/New_York', trigger: null, charts: null,
      fills: [{ at: '2027-03-10T11:45:57-05:00', side: 'BUY', qty: '1', px: '4.70', instrument_px: null }],
    }
    await open()
    await click('Study trade t-1: how it was taken')
    await act(settle)
    expect(asked('trades_study')).toEqual([{ trade_id: 't-1' }])
    expect(document.body.textContent).toContain('SPX 6015 Call')
  })
})
