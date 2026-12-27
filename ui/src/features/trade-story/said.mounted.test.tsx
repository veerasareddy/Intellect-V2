// @vitest-environment jsdom
// What the figures, the list, a receipt and the gates say where something is missing or set aside.
import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Transport } from '@/data/bridge'
import type * as LogModule from '@/data/decisionLog'
import type * as RecordModule from '@/data/tradeRecord'
import type * as StatisticsModule from '@/data/statistics'
import type * as TradesModule from '@/data/trades'
import { StorySections } from './parts/StorySections'
import { TradeDetail } from './parts/TradeDetail'
import { StoryTab } from './tabs/StoryTab'
import { TradeListTab } from './tabs/TradeListTab'

type Reply = (request: Record<string, unknown>) => unknown
interface Held { answers: Record<string, Reply> }
const h = vi.hoisted((): Held => ({ answers: {} }))
const NEVER = Symbol('never')
const transport: Transport = {
  invoke: (command, args) => {
    const reply = h.answers[command]?.((args.request as { request?: Record<string, unknown> }).request ?? (args.request as Record<string, unknown>))
    if (reply === NEVER) return new Promise(() => undefined)
    return reply === undefined ? Promise.reject(new Error('not answered')) : Promise.resolve(reply)
  },
  channel: () => ({}), now: () => 0, randomBytes: (n) => new Uint8Array(n), after: () => () => undefined,
}
vi.mock('@/data/trades', async (o) => { const r = await o<typeof TradesModule>(); return { ...r, tradesEngine: () => r.tradesEngine(() => true, transport) } })
vi.mock('@/data/statistics', async (o) => { const r = await o<typeof StatisticsModule>(); return { ...r, statisticsEngine: () => r.statisticsEngine(() => true, transport) } })
vi.mock('@/data/tradeRecord', async (o) => { const r = await o<typeof RecordModule>(); return { ...r, tradeRecordEngine: () => r.tradeRecordEngine(() => true, transport) } })
vi.mock('@/data/decisionLog', async (o) => { const r = await o<typeof LogModule>(); return { ...r, decisionLogEngine: () => r.decisionLogEngine(() => true, transport) } })
vi.mock('@/data/studioEngine', () => ({ studioEngine: () => ({ list: () => Promise.resolve({ kind: 'answer', data: { definitions: [] } }) }) }))
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const usd = (amount: string) => ({ amount, currency: 'USD' })
const trade = {
  trade_id: '01a43053-7480-7059-a37d-3b22ccebe0a3', route: { manual_route: 'SIM' }, book: 'DRY', origin: 'MANUAL', strategy: null, scanner: null, decision_id: null,
  continues: null, config_version: 1, vix_at_entry: null, reconciling: true, opened: '2027-03-10T09:45:00-05:00', closed: null, qty: '2', entry_px: '3.10', exit_px: '3.50',
  exit_reason: null, hold_s: null, signal_to_fill_ms: null, net: usd('80'), return_on_premium_pct: null, receipt: { receipt_id: 'r-1', status: 'PROVISIONAL' },
  contract: { contract_id: 'c', instrument: 'SPX', expiry: '20270310', strike: '6000', side: 'PUT' }, other_contract: null, state: 'FLAT_PENDING_FINAL',
}
const stats = (more: object) => ({
  provisional: 0, other_currency: 0, summary: null, curve: [], strategies: [], scanners: [], results: [], exits: [], sides: [], entry_times: [],
  vix: { buckets: [], without_reading: 0 }, blocked: { total: 0, reasons: [] }, execution: { brokers: [], fill_to_protection: null }, ...more,
})
const figures = {
  lots: [], entry_vwap: '3.10', exit_vwap: '3.50', gross: usd('80'), fees: usd('1.30'), fees_estimated: usd('0'), net: usd('78.70'), premium: usd('620'),
  return_on_premium_pct: '0.13', gross_return_on_premium_pct: null, first_entry: '2027-03-10T09:45:00-05:00', last_exit: '2027-03-10T09:55:00-05:00', hold_s: 600,
}
const receipt = (status: string, more: object = {}) => ({ receipt_id: 'r-1', trade_id: trade.trade_id, revision: 2, figures, account: 'sim', book: 'DRY', strategy: null, config_version: 1, status, ...more })

let root: Root
let box: HTMLDivElement
beforeEach(() => {
  h.answers = {
    mode_get: () => ({ environment: 'paper', dry_run: { paper: false, live: true }, manual_route: { paper: 'SIM', live: 'ACCOUNT' }, kill_switch: false, automated_book: 'PAPER' }),
    system_status: () => ({ data_state: 'READY', sessions: { now: '2027-03-10T10:00:00-05:00', instruments: [] } }),
    stats_single: () => stats({}), trades_list: () => ({ trades: [trade], more: false }), trades_get: () => trade,
    trades_timeline: () => ({ events: [], config_receipt: null }), receipts_get: () => ({ revisions: [receipt('PROVISIONAL')] }),
  }
  box = document.createElement('div'); document.body.append(box); root = createRoot(box)
})
afterEach(() => { act(() => { root.unmount() }); box.remove() })
const settle = () => new Promise((r) => { setTimeout(r) })
const open = async (page: ReactNode) => {
  act(() => { root.render(page) })
  await act(settle); await act(settle)
}
const text = () => box.textContent
const none = () => text().split('No completed trades').length - 1

describe('a figure without an answer', () => {
  it('is being read, and does not say that there is nothing to count', async () => {
    h.answers.stats_single = () => NEVER
    await open(<TradeListTab onOpen={() => undefined} />)
    expect(none()).toBe(0)
    expect(text()).toContain('Loading…')
  })

  it('says that it could not be read, on the Story tab also for one span alone', async () => {
    h.answers.stats_single = (r) => (r.days === null ? stats({}) : { reason_code: 'NOT_READY', message: 'The engine is not ready.', evidence: {} })
    await open(<StoryTab onOpen={() => undefined} />)
    expect(text().split('Could not be read')).toHaveLength(3)
    expect(none()).toBe(1)
  })

  it('says on the list that the book cannot be read', async () => {
    delete h.answers.mode_get
    await open(<TradeListTab onOpen={() => undefined} />)
    expect(box.querySelector('[role="alert"]')?.textContent).toContain('The book in force could not be loaded')
    expect(text()).not.toContain('Loading…')
    expect(text().split('Could not be read')).toHaveLength(4)
  })
})

describe('the list', () => {
  it('says what its figures leave out', async () => {
    h.answers.stats_single = () => stats({ provisional: 1, other_currency: 2 })
    await open(<TradeListTab onOpen={() => undefined} />)
    expect(text()).toContain('1 with a provisional receipt: not in these figures.')
    expect(text()).toContain('2 in another currency: not in these figures.')
  })

  it('counts a closing trade as working, says that it is being checked and marks the dry run', async () => {
    await open(<TradeListTab onOpen={() => undefined} />)
    expect(text()).toContain('0 completed · 1 active')
    expect(box.querySelector('tbody')?.textContent).toContain('Being checked with the broker')
    expect(box.querySelector('tbody')?.textContent).toContain('🧪 DRY')
    expect(box.querySelector('tbody')?.textContent).toContain('#…ccebe0a3')
    expect(box.querySelector('tbody')?.textContent).toContain('$3.10')
    expect(box.querySelector('tbody button')?.getAttribute('aria-label')).toBe(`Open trade #…${trade.trade_id.slice(-8)} (${trade.trade_id})`)
  })

  it('says of a void receipt that it is not counted', async () => {
    h.answers.trades_list = () => ({ trades: [{ ...trade, receipt: { receipt_id: 'r-1', status: 'VOID' } }], more: false })
    await open(<TradeListTab onOpen={() => undefined} />)
    expect(box.querySelector('tbody')?.textContent).toContain('Void: not counted')
  })
})

describe('one trade', () => {
  const receiptPart = () => box.querySelector('section[aria-label="Receipt"]')?.textContent ?? ''

  it('says of a void receipt that it is not counted', async () => {
    h.answers.trades_get = () => ({ ...trade, receipt: { receipt_id: 'r-1', status: 'VOID' } })
    h.answers.receipts_get = () => ({ revisions: [receipt('VOID')] })
    await open(<StorySections tradeId={trade.trade_id} />)
    expect(receiptPart()).toContain('This receipt is void: it is not counted in any figure.')
    expect(box.querySelector('header')?.textContent).toContain('Void: not counted in any figure')
  })

  it('says what a revision changed, and only that', async () => {
    h.answers.receipts_get = () => ({ revisions: [receipt('REVISED', { before: { ...figures, net: usd('90') } })] })
    await open(<StorySections tradeId={trade.trade_id} />)
    expect(receiptPart()).toContain('+$78.70 (before: +$90.00)')
    expect(receiptPart().split('before:')).toHaveLength(2)
  })

  it('takes the keyboard when it is opened', async () => {
    await open(<TradeDetail tradeId={trade.trade_id} onBack={() => undefined} />)
    expect(document.activeElement?.textContent).toBe('← Back to Story')
  })

  it('folds the gates that ended nothing behind their count, and leaves the one that ended it open', async () => {
    const gate = (name: string, verdict: string) => ({ gate: name, verdict, values: {}, conditions: [] })
    h.answers.trades_get = () => ({ ...trade, decision_id: 'd-1' })
    h.answers.decisions_get = () => ({
      decision_id: 'd-1', at: '2027-03-10T09:44:59-05:00', book: 'DRY', scanner: null, strategy: null, instrument: 'SPX', side: 'PUT', contract_id: null, contract: null, outcome: 'NO_TRADE',
      ended_by: { gate: 'risk_rails', reason_code: 'X', message: 'Too much.' }, vog: null, bars: null, readings: null, trade_id: null, market: null, signal: [], trace: [],
      gates: [gate('session_window', 'PASS'), gate('signal_cooling', 'PASS'), gate('vog', 'SKIP'), gate('risk_rails', 'FAIL')],
    })
    await open(<StorySections tradeId={trade.trade_id} />)
    const folded = box.querySelector('[aria-label="Trade journey"] details')
    expect(folded?.querySelector('summary')?.textContent).toBe('2 checks passed · 1 check not used')
    expect(folded?.hasAttribute('open')).toBe(false)
    expect([...(folded?.querySelectorAll('h3') ?? [])].map((t) => t.textContent)).toHaveLength(3)
    const rails = [...box.querySelectorAll('[aria-label="Trade journey"] h3')].find((t) => t.textContent.includes('Risk rails'))
    expect(rails?.closest('details')).toBeNull()
  })
})
