import { describe, expect, it } from 'vitest'
import type { Transport } from './bridge'
import { portfolioEngine } from './portfolioEngine'
import { recordTopics } from './recordTopics'

const standing = (answers: (request: unknown) => unknown): Transport => ({
  invoke: (_command, args) => Promise.resolve(answers(args.request)),
  channel: () => ({}),
  now: () => 0,
  randomBytes: (length) => new Uint8Array(length),
  after: () => () => undefined,
})

describe('the engine of the Portfolio page', () => {
  it('is not there in a browser', () => {
    expect(portfolioEngine(() => false)).toBeNull()
    expect(recordTopics(() => false)).toBeNull()
  })
  it('keeps the trades that are flat: not yet final and final, whatever "closed" says', async () => {
    const states = ['PLANNED', 'OPEN', 'EXITING', 'FLAT_ENTRY_WORKING', 'FLAT_PENDING_FINAL', 'EXPIRY_PENDING_SETTLEMENT', 'CLOSED_FINAL']
    const engine = portfolioEngine(() => true, standing(() => ({ trades: states.map((state) => ({ ...TRADE, trade_id: state, state })), more: false })))
    const reply = await engine?.closed()
    expect(reply?.kind === 'answer' && reply.data.map((t) => t.trade_id)).toEqual(['FLAT_PENDING_FINAL', 'CLOSED_FINAL'])
  })
  it('gives the refusal of a later page instead of half a list', async () => {
    const refusal = { reason_code: 'X', message: 'no', evidence: {} }
    let calls = 0
    const engine = portfolioEngine(() => true, standing(() => {
      calls += 1
      if (calls > 1) return refusal
      return { trades: [{ ...TRADE, trade_id: 'a' }], more: true }
    }))
    expect(await engine?.closed()).toEqual({ kind: 'refused', refusal })
  })
  it('ends at a page that says more and has no trade', async () => {
    const engine = portfolioEngine(() => true, standing(() => ({ trades: [], more: true })))
    expect(await engine?.closed()).toEqual({ kind: 'answer', data: [] })
  })
  it('refuses an answer that is not of the contract', async () => {
    const engine = portfolioEngine(() => true, standing(() => ({ cards: [{ venue: 'schwab', account: null }] })))
    expect((await engine?.summary())?.kind).toBe('bridge_error')
  })
})

const TRADE = {
  route: { manual_route: 'SIM' }, book: 'PAPER', origin: 'MANUAL', strategy: null, scanner: null, decision_id: null, continues: null, config_version: 1,
  vix_at_entry: null, reconciling: false, opened: null, closed: null, qty: '0', entry_px: null, exit_px: null, exit_reason: null, hold_s: null,
  signal_to_fill_ms: null, net: null, return_on_premium_pct: null, receipt: null, contract: null, other_contract: null, state: 'PLANNED',
}
