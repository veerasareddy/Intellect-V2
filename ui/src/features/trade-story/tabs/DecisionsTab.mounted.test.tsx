// @vitest-environment jsdom
// The Decisions tab on the engine's answers, read through the page's own strict readers. The answers
// here are written for the test, in the form of the contract; they are no recording.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Transport } from '@/data/bridge'
import type * as DecisionLogModule from '@/data/decisionLog'
import type * as MarketModule from '@/data/market'
import type { DecisionDetail, DecisionRow, MarketContext, ScannerRow, TapeRow } from '@/contract/types'
import { ShellContext, type Shell } from '@/shared/shell'
import { DecisionsTab } from './DecisionsTab'

interface Held { inside: boolean; answers: Record<string, unknown>; readonly sent: { command: string; request: unknown }[] }
const h = vi.hoisted((): Held => ({ inside: true, answers: {}, sent: [] }))

const transport: Transport = {
  invoke: (command, args) => {
    h.sent.push({ command, request: args.request })
    const answer = h.answers[command]
    return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer)
  },
  channel: () => ({}),
  now: () => 0,
  randomBytes: (length) => new Uint8Array(length),
  after: () => () => undefined,
}
vi.mock('@/data/decisionLog', async (original) => {
  const real = await original<typeof DecisionLogModule>()
  return { ...real, decisionLogEngine: () => real.decisionLogEngine(() => h.inside, transport) }
})
vi.mock('@/data/market', async (original) => {
  const real = await original<typeof MarketModule>()
  return { ...real, marketEngine: () => real.marketEngine(() => h.inside, transport) }
})

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
HTMLDialogElement.prototype.showModal = function showModal() { this.open = true }
HTMLDialogElement.prototype.close = function close() { this.open = false }

const context: MarketContext = {
  symbol: 'SPX', vix: { value: '21.4000', regime: '20_to_25' }, expected_move: null,
  moxy_calls: { momentum: 'BULL', acceleration: 'DOWN', zero_line: 'ABOVE' }, moxy_puts: null, strikes_ready: 0, strikes_total: 40,
}
const scanner: ScannerRow = {
  id: 'scn-1', name: 'SPX calls', state: 'ACTIVE', per_strike: true, instrument: 'SPX', direction: 'CALL', sentence: 'waits', trigger: 'EMA crosses EMA', time_frame: '2m',
  price_min: '0.5000', price_max: '3.0000', last_signal: null, cooling_until: '2027-03-10T11:50:00-05:00', signals_today: null,
}
const row = (id: string, more: Partial<DecisionRow>): DecisionRow => ({
  decision_id: id, at: '2027-03-10T10:22:00-05:00', book: 'PAPER', scanner: { id: 'scn-1', version: 1, name: 'SPX calls' },
  strategy: { id: 'str-1', version: 1, name: 'Day calls' }, instrument: 'SPX', side: 'CALL', contract_id: null, contract: null, outcome: 'NO_TRADE',
  ended_by: null, vog: null, bars: null, readings: null, trade_id: null, ...more,
})
const rows = [
  row('d1', { ended_by: { gate: 'vog', reason_code: 'VOG_NO_GO', message: 'The option did not pass its check.' }, vog: 'NO_GO', bars: 31 }),
  row('d2', { outcome: 'SUPPRESSED', ended_by: { gate: null, reason_code: 'SIGNAL_REPEATED', message: 'The same signal as before.' } }),
]
const tape: TapeRow = {
  at: '2027-03-10T10:22:00-05:00', scanner: { id: 'scn-1', version: 1, name: 'SPX calls' }, instrument: 'SPX', side: 'CALL', contract_id: null, contract: null, price: null, decision: null,
}
const detail: DecisionDetail = {
  ...row('d1', {}), ended_by: rows[0]?.ended_by ?? null,
  signal: [
    { path: [], group: 'ALL', result: 'FAIL' },
    { path: [0], on: 'OPTION', frame: '2m', type: 'CROSSES_ABOVE', result: 'PASS', reason: null, values: { close: '1.2500' } },
    { path: [1], on: 'UNDERLYING', frame: '5m', type: 'ABOVE', result: 'FAIL', reason: 'Too few bars.', values: {} },
  ],
  market: null,
  gates: [{ gate: 'vog', verdict: 'FAIL', values: { bars: 31, last: null }, conditions: [] }],
  trace: [{ stage: 'feed_rx', took_us: null }, { stage: 'rules', took_us: 12 }],
}

let root: Root
let container: HTMLDivElement
const go = vi.fn()
const shell: Shell = { current: 'trade-center', items: [], params: new URLSearchParams(), go, username: 'o', signOut: () => undefined }

beforeEach(() => {
  h.inside = true
  h.sent.length = 0
  h.answers = {
    market_context: context, scanners_list: { scanners: [scanner] }, signals_tape: { signals: [tape], more: false },
    decisions_list: { decisions: rows, more: false }, decisions_get: detail,
  }
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
  vi.clearAllMocks()
})

/** The trade the tab asked the page to open. */
const opened = vi.fn()

const open = async () => {
  act(() => { root.render(<ShellContext.Provider value={shell}><DecisionsTab onOpenTrade={opened} /></ShellContext.Provider>) })
  await act(async () => { await new Promise((resolve) => { setTimeout(resolve) }) })
}
const text = () => container.textContent
const click = async (name: string) => {
  const found = [...container.querySelectorAll('button')].find((b) => b.textContent === name)
  if (found === undefined) throw new Error(`no button ${name}`)
  await act(async () => { found.click(); await new Promise((resolve) => { setTimeout(resolve) }) })
}

describe('the Decisions tab', () => {
  it('shows each reason of a day without a trade in the engine’s words, and no code', async () => {
    await open()
    expect(text()).toContain('The option did not pass its check.')
    expect(text()).toContain('The same signal as before.')
    expect(text()).toContain('Before the first gate')
    expect(text()).toContain('VOG')
    expect(text()).not.toMatch(/VOG_NO_GO|SIGNAL_REPEATED|NO_TRADE|SUPPRESSED/)
    expect(h.sent.find((c) => c.command === 'decisions_list')?.request).toEqual({ instrument: 'SPX', outcome: null, before: null, limit: 200 })
    expect(h.sent.find((c) => c.command === 'signals_tape')?.request).toEqual({ limit: 200 })
  })

  it('writes what is not known as a dash and never as zero', async () => {
    await open()
    const strip = container.querySelector('[aria-label="Market context"]')?.textContent
    expect(strip).toContain('VIX 21.40 20 to 25')
    expect(strip).toContain('Expected move —')
    expect(strip).toContain('puts —')
    expect(strip).toContain('Options ready 0/40')
    const board = container.querySelector('table')?.textContent
    expect(board).toContain('until 11:50:00 ET')
    expect(board).toContain('0.50–3.00')
    expect(board).toMatch(/none yet—$/)
    expect(container.querySelector('[aria-label="Signal tape"]')?.textContent).toContain('——No strategy listens')
    // A signal that nobody heard has no decision to open.
    expect(container.querySelector('[aria-label="Signal tape"] button')).toBeNull()
  })

  it('opens a decision with its gates, what they compared and the time of each stage', async () => {
    await open()
    await click('SPX calls')
    await click('SPX calls')
    const scannerLink = go.mock.calls[0]
    expect(scannerLink).toEqual(['config', { section: 'studio', definition: 'scn-1' }])
    const log = [...container.querySelectorAll('table')][1]
    await act(async () => { log?.querySelector('button')?.click(); await new Promise((resolve) => { setTimeout(resolve) }) })
    const drawer = document.querySelector('dialog')?.textContent
    expect(drawer).toContain('The option did not pass its check.')
    expect(drawer).toContain('Last—')
    expect(drawer).toContain('Crosses above · option, 2mpass')
    expect(drawer).toContain('Above · underlying, 5mfail: Too few bars.')
    expect(drawer).toContain('Price received—Rules12 µs')
    expect(h.sent.find((c) => c.command === 'decisions_get')?.request).toEqual({ decision_id: 'd1' })
  })

  it('says what became of each heard signal, and shows a scanner that is not running as such', async () => {
    const heard = (id: string, outcome: DecisionRow['outcome'], ended: DecisionRow['ended_by']): TapeRow => ({
      ...tape, price: '1.2500', decision: { decision_id: id, strategy: { id: 'str-1', version: 1, name: 'Day calls' }, outcome, ended_by: ended },
    })
    h.answers.signals_tape = { signals: [heard('a', 'APPROVED', null), heard('b', 'NO_TRADE', rows[0]?.ended_by ?? null), { ...heard('c', 'APPROVED', null), instrument: 'SPY' }], more: false }
    h.answers.scanners_list = { scanners: [{ ...scanner, state: 'PAUSED', per_strike: false, price_min: null, price_max: null, cooling_until: null, signals_today: 0 }] }
    await open()
    const lines = [...container.querySelectorAll('[aria-label="Signal tape"] button')]
    expect(lines.map((b) => b.textContent)).toEqual([
      '10:22:00 ETSPX calls——1.25✓ Approved', '10:22:00 ETSPX calls——1.25✕ The option did not pass its check.',
    ])
    expect(lines.map((b) => b.getAttribute('data-ok'))).toEqual(['true', 'false'])
    expect(container.querySelector('tbody tr')?.textContent).toBe('SPX callsUNDERLYINGPAUSEDSPXCALLEMA crosses EMA2m—readynone yet0')
  })

  it('does not say that there are no signals where a cut tape holds none of the instrument', async () => {
    h.answers.signals_tape = { signals: [{ ...tape, instrument: 'SPY' }], more: true }
    await open()
    expect(text()).toContain('None of SPX among the newest 1 signals. There are older ones.')
    expect(text()).not.toContain('No signals yet today.')
  })

  it('filters the log by outcome, and asks and shows one instrument at a time', async () => {
    await open()
    await click('Suppressed1')
    expect(text()).not.toContain('The option did not pass its check.')
    expect(text()).toContain('The same signal as before.')
    h.answers.market_context = { ...context, symbol: 'SPY' }
    h.answers.decisions_list = { decisions: [], more: false }
    await click('SPY')
    expect(text()).toContain('Market context · SPY')
    expect(text()).toContain('No decisions match.')
    expect(text()).toContain('No signals yet today.')
    expect(text()).toContain('No scanner looks at this instrument.')
    expect(h.sent.filter((c) => c.command === 'decisions_list').at(-1)?.request).toMatchObject({ instrument: 'SPY' })
  })

  it('does not show an answer about another instrument under the chosen one', async () => {
    h.answers.market_context = { ...context, symbol: 'QQQ' }
    h.answers.decisions_list = { decisions: [row('q', { instrument: 'QQQ' })], more: false }
    await open()
    expect(text()).not.toContain('Market context · QQQ')
    expect(text()).toContain('The market context could not be loaded. The answer of Intellect did not fit what was asked.')
    expect(text()).toContain('Decisions could not be loaded. The answer of Intellect did not fit what was asked.')
  })

  it('writes one bound of a premium band beside a dash', async () => {
    h.answers.scanners_list = { scanners: [{ ...scanner, price_max: null }] }
    await open()
    expect(container.querySelector('tbody tr')?.textContent).toContain('0.50–—')
  })

  it('leads from a decision to the chart of its strike', async () => {
    h.answers.decisions_list = { decisions: [row('d3', { side: 'PUT', contract_id: 'contract-7', outcome: 'APPROVED', trade_id: 't-9' })], more: false }
    await open()
    await click('Chart')
    expect(go).toHaveBeenCalledWith('trade-center', { tab: 'strike', symbol: 'SPX', side: 'PUT', contract: 'contract-7' })
    await click('#t-9')
    expect(opened).toHaveBeenCalledWith('t-9')
  })

  it('says that the engine is not ready, in its words', async () => {
    h.answers.decisions_list = { reason_code: 'PLATFORM_NOT_READY', message: 'Intellect is still starting.', evidence: {} }
    await open()
    expect(text()).toContain('Decisions could not be loaded. Intellect refused to answer: Intellect is still starting.')
    expect(text()).not.toContain('No decisions match.')
  })

  it('says that nothing came, and lists no empty day, when the answer cannot be read', async () => {
    h.answers.decisions_list = new Error('ipc down')
    h.answers.scanners_list = { scanners: [{ ...scanner, more: true }] }
    await open()
    expect(text()).toContain('Data unavailable. Decisions could not be loaded.')
    expect(text()).toContain('Data unavailable. Scanners could not be loaded.')
  })

  it('shows no figure where there is no engine', async () => {
    h.inside = false
    await open()
    expect(text()).toContain('needs the Intellect app')
    expect(h.sent).toEqual([])
  })
})
