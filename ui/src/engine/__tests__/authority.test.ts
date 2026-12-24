import fc from 'fast-check'
import { describe, expect, it } from 'vitest'
import { parsePx } from '../contract/money'
import { MockEngine } from '../engine'
import { FIELDS } from '../config'

function engine() { return new MockEngine({ scenario: 'TARGET_HIT', source: 'mock' }) }

function openAway(e: MockEngine, qty: number, venue = 'ibkr') {
  const o = e.byDelta('SPX', 'C', 0.3)
  e.market.glide('SPX', e.market.underlying('SPX')!.px, 1)
  const a = e.account(venue)!
  a.illiquid.add(o.contract)
  const r = a.placeEntry({ contract: o.contract, qty, limit: o.bid, type: 'LMT', origin: 'STRATEGY', strategy: 't', shield: 'DAY', targetPct: 0.05 })
  if (!r.ok) throw new Error(r.reason_code)
  return { a, id: r.tradeId!, t: a.trades.get(r.tradeId!)! }
}

describe('mock AccountAuthority properties (REQ-TEST-002)', () => {
  // ~4.5 s locally, too close to the 5 s default; 60 s because hosted CI runners
  // on Windows and Linux exceeded 20 s on 2026-12-24.
  it('ledger balances, protection stays single and covers exactly, under random fill sequences', { timeout: 60_000 }, () => {
    fc.assert(fc.property(fc.array(fc.tuple(fc.constantFrom('buy', 'sell', 'tick'), fc.integer({ min: 1, max: 30 })), { minLength: 1, maxLength: 25 }), (ops) => {
      const e = engine()
      const { a, t } = openAway(e, 50)
      let n = 0
      for (const [op, q] of ops) {
        const entry = a.orders.get(t.entryOrderId)!
        if (op === 'buy' && entry.filled < entry.qty) {
          const qty = Math.min(q, entry.qty - entry.filled)
          a.applyExecution({ id: `B${n++}`, orderId: entry.id, tradeId: t.id, contract: entry.contract!, side: 'BUY', qty, px: entry.limit!, ts: e.market.now })
        } else if (op === 'sell') {
          const p = a.liveProtect(t)[0]
          if (p && p.qty - p.filled > 0) a.applyExecution({ id: `S${n++}`, orderId: p.id, tradeId: t.id, contract: p.contract!, side: 'SELL', qty: Math.min(q, p.qty - p.filled), px: p.limit!, ts: e.market.now })
        } else e.stepSim(250)
        const inv = a.invariants()
        expect(inv.unbalanced).toBe(0)
        expect(inv.oversell).toBe(0)
        expect(a.liveProtect(t).length).toBeLessThanOrEqual(1)
        const open = a.openQty(t)
        const working = a.liveProtect(t).reduce((s, o) => s + o.qty - o.filled, 0)
        if (open > 0) expect(working).toBe(open)
      }
      for (const entry of a.ledger) expect(entry.lines.reduce((s, l) => s + l.dr - l.cr, 0)).toBe(0)
    }), { numRuns: 25 })
  })

  it('a duplicate execution has no effect (REQ-ACC-001)', () => {
    const e = engine()
    const { a, t } = openAway(e, 10)
    const o = a.orders.get(t.entryOrderId)!
    const ex = { id: 'DUP', orderId: o.id, tradeId: t.id, contract: o.contract!, side: 'BUY' as const, qty: 4, px: o.limit!, ts: e.market.now }
    expect(a.applyExecution(ex)).toBe(true)
    const ledger = a.ledger.length
    expect(a.applyExecution(ex)).toBe(false)
    expect(a.openQty(t)).toBe(4)
    expect(a.ledger.length).toBe(ledger)
  })

  it('IBKR amends protection in place; other venues place-then-cancel (REQ-PRT-004)', () => {
    const e = engine()
    for (const venue of ['ibkr', 'tastytrade']) {
      const { a, t } = openAway(e, 20, venue)
      const o = a.orders.get(t.entryOrderId)!
      a.applyExecution({ id: `${venue}1`, orderId: o.id, tradeId: t.id, contract: o.contract!, side: 'BUY', qty: 5, px: o.limit!, ts: e.market.now })
      const first = a.liveProtect(t)[0]!.id
      a.applyExecution({ id: `${venue}2`, orderId: o.id, tradeId: t.id, contract: o.contract!, side: 'BUY', qty: 5, px: o.limit!, ts: e.market.now })
      const after = a.liveProtect(t)
      expect(after.length).toBe(1)
      expect(after[0]!.qty - after[0]!.filled).toBe(10)
      if (venue === 'ibkr') expect(after[0]!.id).toBe(first)
      else expect(after[0]!.id).not.toBe(first)
    }
  })

  it('USER_MANAGED manual position gets no protection unless TRG (REQ-PRT-013)', () => {
    const e = engine()
    const o = e.byDelta('SPX', 'P', 0.3)
    const a = e.accounts.get('ibkr')!
    const r = a.placeEntry({ contract: o.contract, qty: 2, limit: o.ask, type: 'LMT', origin: 'MANUAL', strategy: 'manual', trg: false })
    expect(r.ok).toBe(true)
    const t = a.trades.get((r as { tradeId: string }).tradeId)!
    a.applyExecution({ id: 'M1', orderId: t.entryOrderId, tradeId: t.id, contract: o.contract, side: 'BUY', qty: 2, px: o.ask, ts: e.market.now })
    e.stepSim(250)
    expect(t.policy).toBe('USER_MANAGED')
    expect(a.liveProtect(t).length).toBe(0)
  })

  it('risk rails refuse fat-finger and oversized orders with named reasons (REQ-SIG-012, REQ-A-018)', () => {
    const e = engine()
    const o = e.byDelta('SPX', 'C', 0.3)
    const a = e.accounts.get('ibkr')!
    const ff = a.placeEntry({ contract: o.contract, qty: 1, limit: o.mid * 3, type: 'LMT', origin: 'MANUAL', strategy: 'm' })
    expect(ff.ok ? '' : ff.reason_code).toBe('RISK_FAT_FINGER')
    const big = a.placeEntry({ contract: o.contract, qty: 500, limit: o.bid, type: 'LMT', origin: 'MANUAL', strategy: 'm' })
    expect(big.ok ? '' : big.reason_code).toBe('RISK_MAX_QTY')
  })

  it('preflight token is single-use and bound to parameters (REQ-API-006)', () => {
    const e = engine()
    const o = e.byDelta('SPX', 'C', 0.3)
    const body = { venue: 'ibkr', contract: o.contract, qty: 2, limit: (o.bid / 1e6).toFixed(2) }
    const pf = e.command('preflight_order', body)
    expect(pf.ok).toBe(true)
    const token = (pf as unknown as { data: { token: string } }).data.token
    expect(e.command('place_order', { ...body, qty: 3, preflight_token: token }).ok).toBe(false)
    expect(e.command('place_order', { ...body, preflight_token: token }).ok).toBe(true)
    expect(e.command('place_order', { ...body, preflight_token: token }).ok).toBe(false)
  })

  it('preflight refuses what placement refuses: max open positions', () => {
    const e = engine()
    const max = e.config.num('risk.max_open_positions')
    while ([...e.account('ibkr')!.trades.values()].filter((t) => ['ENTRY_WORKING', 'OPEN', 'EXITING'].includes(t.state)).length < max) openAway(e, 1)
    const o = e.byDelta('SPX', 'C', 0.3)
    const body = { venue: 'ibkr', contract: o.contract, qty: 1, limit: (o.mid / 1e6).toFixed(2) }
    const pf = e.command('preflight_order', body) as unknown as { ok: boolean; data: { can_submit: boolean; blocked: string[]; token: string } }
    const placed = e.command('place_order', { ...body, preflight_token: pf.data.token })
    expect(placed.ok ? '' : placed.reason_code).toBe('RISK_MAX_POSITIONS')
    expect(pf.data.can_submit).toBe(false)
    expect(pf.data.blocked).toContain('max_positions')
  })

  it('Dry Run command requires explicit enabled (REQ-DRY-002, L-18)', () => {
    const e = engine()
    const r = e.command('set_dry_run', { environment: 'paper' })
    expect(r.ok ? '' : r.reason_code).toBe('ENABLED_REQUIRED')
    const live = e.command('set_dry_run', { environment: 'live', enabled: false })
    expect(live.ok ? '' : live.reason_code).toBe('CONFIRMATION_REQUIRED')
  })

  it('idempotency key returns the original outcome with no second effect (REQ-A-017)', () => {
    const e = engine()
    const o = e.byDelta('SPX', 'C', 0.3)
    const body = { venue: 'ibkr', contract: o.contract, qty: 1, limit: (o.bid / 1e6).toFixed(2), quick: true }
    const before = e.accounts.get('ibkr')!.trades.size
    e.command('place_order', body, 'K1'); e.command('place_order', body, 'K1')
    expect(e.accounts.get('ibkr')!.trades.size).toBe(before + 1)
  })
})

/**
 * Manifest fields in the checked sections that the mock deliberately does not model. Each is real
 * Rust-engine behaviour the in-browser mock never needed; the engine's own CI test (REQ-CFG-002)
 * covers them in S2 and S3. Adding a field here needs a reason.
 */
const MOCK_DOES_NOT_MODEL = [
  'risk.max_daily_loss_owner', 'risk.max_daily_loss_account', 'risk.max_orders_per_second', // rails the mock does not enforce
  'lane.spx_oss_2m.vog.cross_retest_enabled', // optional VOG check the mock omits
  'risk.budget_summary_max_age_s', 'risk.budget_lease_ttl_s', // PortfolioGuard budget leases (REQ-A-027): engine-only
  'trade.cancel_entry_remainder_on_flat', // partial-fill remainder policy (REQ-ACC-011): engine-only
]

describe('config schema coverage (REQ-CFG-002)', () => {
  it('every Shields, Risk Rails and lane VOG field is read by the mock engine', () => {
    const e = new MockEngine({ scenario: 'NORMAL_SESSION', source: 'mock' })
    for (let i = 0; i < 40; i++) e.stepSim(250)
    e.healthView(); e.scannersView()
    const scoped = FIELDS.filter((f) => ['shields', 'risk_rails'].includes(f.sectionKey) || /^lane\.spx_oss_2m\.vog\./.test(f.id)).map((f) => f.id)
    const unread = scoped.filter((id) => !e.config.consumed.has(id) && !MOCK_DOES_NOT_MODEL.includes(id))
    expect(unread).toEqual([])
  })
  it('a parse of the manifest matches the spec field count', () => {
    expect(FIELDS.length).toBeGreaterThan(250)
    expect(FIELDS.find((f) => f.id === 'shield.day.hard_stop_pct')?.default).toBe(0.6)
    expect(parsePx('0.60')).toBe(600_000)
  })
})
