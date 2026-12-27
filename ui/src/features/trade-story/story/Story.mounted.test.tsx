// @vitest-environment jsdom
// The view of one trade over answers written for the test, in the form of the contract.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Transport } from '@/data/bridge'
import type * as LogModule from '@/data/decisionLog'
import type * as RecordModule from '@/data/tradeRecord'
import type * as TradesModule from '@/data/trades'
import type { DecisionDetail, Fact, JournalEvent, Receipt, Trade } from '@/contract/types'
import { StorySections } from '../parts/StorySections'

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
vi.mock('@/data/tradeRecord', async (original) => {
  const real = await original<typeof RecordModule>()
  return { ...real, tradeRecordEngine: () => real.tradeRecordEngine(() => h.inside, transport) }
})
vi.mock('@/data/decisionLog', async (original) => {
  const real = await original<typeof LogModule>()
  return { ...real, decisionLogEngine: () => real.decisionLogEngine(() => h.inside, transport) }
})

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const usd = (amount: string) => ({ amount, currency: 'USD' })
const trade: Trade = {
  trade_id: 't-1', route: { manual_route: 'SIM' }, book: 'DRY', origin: 'STRATEGY', strategy: { id: 's', version: 1, name: 'Opening drive' },
  scanner: null, decision_id: 'd-1', continues: null, config_version: 1, vix_at_entry: null, reconciling: false,
  opened: '2027-03-10T09:45:00-05:00', closed: null, qty: '2', entry_px: '3.1000', exit_px: null, exit_reason: null,
  hold_s: null, signal_to_fill_ms: 1250, net: null, return_on_premium_pct: null, receipt: { receipt_id: 'r-1', status: 'PROVISIONAL' },
  contract: { contract_id: 'c', instrument: 'SPX', expiry: '20270310', strike: '6000', side: 'PUT' }, other_contract: null, state: 'OPEN',
}
const decision: DecisionDetail = {
  decision_id: 'd-1', at: '2027-03-10T09:44:59.000-05:00', book: 'DRY', scanner: { id: 'sc', version: 1, name: 'EMA cross' },
  strategy: { id: 's', version: 1, name: 'Opening drive' }, instrument: 'SPX', side: 'PUT', contract_id: 'c', outcome: 'APPROVED',
  ended_by: null, vog: 'GO', bars: 30, trade_id: 't-1', signal: [], readings: null,
  contract: { contract_id: 'c', instrument: 'SPX', expiry: '20270310', strike: '6000', side: 'PUT' },
  market: { at: '2027-03-10T09:44:59.000-05:00', underlying: '6006.00', atm_strike: null, bid: '3.00', ask: '3.20', greeks: null, vix: '15.54', atm_iv: '0.1551', iv_rank: null, expected_move: '20.5', put_call: null, net_gex: null, max_pain: null },
  gates: [{ gate: 'sizing', verdict: 'PASS', values: { quantity: 2, contract: 'c-internal' }, conditions: [] }],
  trace: [{ stage: 'rules', took_us: 40 }, { stage: 'vog', took_us: null }],
}
const event = (at: string, name: string, order: string | null, facts: Fact[] = []): JournalEvent =>
  ({ event_id: `${name}-${at}`, at, event: name, trade_id: 't-1', order_id: order, facts, reject: null })
const word = (name: string, value: string): Fact => ({ name, value: { kind: 'TEXT', value } })
const events: JournalEvent[] = [
  event('2027-03-10T09:45:00.000-05:00', 'TradePlanned', null, [word('book', 'DRY')]),
  event('2027-03-10T09:45:00.100-05:00', 'OrderCreated', 'o-1', [word('role', 'ENTRY'), word('contract', 'c-internal'), { name: 'limit_px', value: { kind: 'PRICE', value: '3.1500' } }]),
  event('2027-03-10T09:45:00.400-05:00', 'ExecutionConfirmed', 'o-1', [{ name: 'qty', value: { kind: 'QTY', value: '2' } }, { name: 'px', value: { kind: 'PRICE', value: '3.1000' } }]),
  event('2027-03-10T09:45:00.500-05:00', 'OrderCreated', 'o-2', [word('role', 'PROTECT')]),
  { ...event('2027-03-10T09:45:00.600-05:00', 'OrderRejected', 'o-2'), reject: { reason_code: 'X_CODE', message: 'The broker refused the stop.', venue_text: null } },
]
const figures = {
  lots: [], entry_vwap: '3.10', exit_vwap: null, gross: usd('0'), fees: usd('1.30'), fees_estimated: usd('1.30'), net: usd('-1.30'),
  premium: usd('620'), return_on_premium_pct: null, gross_return_on_premium_pct: null, first_entry: '2027-03-10T09:45:00-05:00',
  last_exit: '2027-03-10T09:45:00-05:00', hold_s: 0,
}
const receipt: Receipt = { receipt_id: 'r-1', trade_id: 't-1', revision: 1, figures, account: 'sim', book: 'DRY', strategy: null, config_version: 1, status: 'PROVISIONAL' }

const configReceipt = {
  config_version: 1, config_hash: 'h', waiting: ['lane.x.vog.min_bars'],
  resolved: { 'lane.spx_oss_2m.target_pct': { value: '0.25', source: 'a' }, 'lane.spx_oss_2m.per_trade_risk_pct': { value: null, source: 'b' } },
  adjustments: [{ field: 'qty', configured: '1.06', applied: 1, reason: { reason_code: 'QTY_ROUNDED_DOWN', message: 'So its size was rounded down to 1.' } }],
}

let root: Root
let container: HTMLDivElement

beforeEach(() => {
  h.inside = true
  h.sent.length = 0
  h.answers = { trades_get: trade, trades_timeline: { events, config_receipt: configReceipt }, decisions_get: decision, receipts_get: { revisions: [receipt] } }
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
  act(() => { root.render(<StorySections tradeId="t-1" />) })
  await act(settle)
  await act(settle)
}
const text = () => container.textContent
const region = (name: string) => container.querySelector(`section[aria-label="${name}"]`)?.textContent ?? ''
const titles = () => [...container.querySelectorAll('[aria-label="Trade journey"] h3')].map((t) => t.textContent.replace(/^\S+ /, ''))
const steps = () => [...container.querySelectorAll('[aria-label="Trade steps"] > li')].map((li) => li.textContent)

describe('the story of a trade', () => {
  it('tells the trade from the signal to the receipt, with its orders and its protection', async () => {
    await open()
    expect(titles()).toEqual(['Scanner signal', 'Sizing', 'Trade planned', 'Entry order', 'Protection order', 'Receipt'])
    expect(region('Entry order')).toContain('2 at $3.10')
    expect(region('Protection order')).toContain('The broker refused the stop.')
    expect(region('Receipt')).toContain('provisional: its figures may still change')
    expect(text()).not.toContain('X_CODE')
    expect(text()).not.toContain('c-internal')
  })

  it('puts every event under the heading of its kind, in the order of the journal', async () => {
    await open()
    const phases = [...container.querySelectorAll('[aria-label="Trade steps"] > li')].map((li) => li.querySelector('[title]:not([title^="Time"])')?.getAttribute('title'))
    expect(phases).toEqual(['The signal', 'The plan', 'Entry', 'Entry', 'Protection', 'Protection'])
    expect(steps()[0]).toContain('Signal from EMA cross')
  })

  it('shows the timed stages the engine traced and leaves the others out', async () => {
    await open()
    const rows = [...container.querySelectorAll('[aria-label="Latency by stage"] li')].map((li) => li.textContent)
    expect(rows).toEqual(['Rules40 µs'])
    expect(text()).toContain('1.25 s')
  })

  it('asks for no decision and no receipt where the trade has none, and says why it has no signal', async () => {
    h.answers.trades_get = { ...trade, origin: 'MANUAL', decision_id: null, receipt: null }
    await open()
    expect(h.sent.map((c) => c.command)).not.toContain('decisions_get')
    expect(h.sent.map((c) => c.command)).not.toContain('receipts_get')
    expect(text()).toContain('not decided by the engine')
    expect(titles()).toEqual(['Trade planned', 'Entry order', 'Protection order'])
  })

  const table = (name: string) => [...container.querySelectorAll(`table[aria-label="${name}"] tbody tr`)].map((r) => [...r.children].map((c) => c.textContent))

  it('shows the market at the decision as the engine read it, with "—" for what it has not', async () => {
    await open()
    const market = [...container.querySelectorAll('section, div')].find((e) => e.querySelector(':scope > h2')?.textContent === 'Market at the decision') ?? container
    expect(market.textContent).toContain('VIX15.54')
    expect(market.textContent).toContain('ATM IV15.5%')
    expect(market.textContent).toContain('Put/call—')
    expect(market.textContent).toContain('Delta—')
  })

  it('shows what was configured, what the engine changed, what was executed and observed', async () => {
    await open()
    expect(table('Configured')).toEqual([['Target', '25.0%'], ['Risk per trade', '—']])
    expect(table('Changed by the engine')).toEqual([['Quantity', '1.06', '1', 'So its size was rounded down to 1.']])
    expect(text()).toContain('Waiting to take effect: VOG fewest bars needed')
    expect(table('Observed at the gates')).toEqual([['Sizing', 'passed', 'Quantity 2']])
    expect(text()).toContain('Entry price$3.10')
    expect(text()).toContain('Exit price—')
  })

  it('says so where a trade has no configuration receipt and no market', async () => {
    h.answers.trades_get = { ...trade, origin: 'MANUAL', decision_id: null, receipt: null }
    h.answers.trades_timeline = { events, config_receipt: null }
    await open()
    expect(text()).toContain('No configuration receipt')
    expect(text()).toContain('no market was recorded')
    expect(table('Observed at the gates')).toEqual([])
  })

  it('shows no half story when a part cannot be read', async () => {
    delete h.answers.decisions_get
    await open()
    expect(container.querySelector('[role="alert"]')?.textContent).toContain('The trade story could not be loaded')
    expect(container.querySelector('[aria-label="Trade journey"]')).toBeNull()
  })

  it('keeps no answer about another trade', async () => {
    h.answers.trades_get = { ...trade, trade_id: 't-2' }
    await open()
    expect(container.querySelector('[role="alert"]')?.textContent).toContain('did not fit')
  })

  it('says in the opened story that the trade is being checked, and who manages it', async () => {
    await open()
    expect(text()).not.toContain('Being checked with the broker')
    expect(text()).not.toContain('You manage this trade now.')
    h.answers.trades_get = { ...trade, reconciling: true }
    h.answers.trades_timeline = { events: [...events, event('2027-03-10T09:45:00.200-05:00', 'OrderAcked', 'o-1'), event('2027-03-10T09:46:00.000-05:00', 'AllocationChanged', null, [word('policy', 'USER_MANAGED')])], config_receipt: null }
    act(() => { root.unmount() })
    root = createRoot(container)
    await open()
    expect(text()).toContain('Being checked with the broker')
    expect(text()).toContain('You manage this trade now.')
    expect([...container.querySelectorAll('[aria-label="Time between the records"] li')].map((li) => li.textContent)).toContain('Entry order to acknowledged100 ms')
  })

  it('says on top of the story that the option expired worthless', async () => {
    h.answers.trades_timeline = { events: [...events, event('2027-03-10T16:00:00.000-05:00', 'ExecutionConfirmed', 'o-2', [word('outcome', 'WORTHLESS')])], config_receipt: null }
    h.answers.trades_get = { ...trade, closed: '2027-03-10T16:00:00-05:00', state: 'CLOSED_FINAL' }
    await open()
    expect(container.querySelector('[class*="result"]')?.textContent).toBe('Expired worthless')
  })

  it('asks for the app in a browser', async () => {
    h.inside = false
    await open()
    expect(h.sent).toEqual([])
    expect(text()).toContain('Trade story')
  })
})
