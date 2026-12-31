import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Projection from '../positions'
// The mock adapter builds its engine from the page address when it loads. Give it one, and stop its timers
// so the engine only moves when a test moves it.
let positionsWire: typeof Projection.positionsWire
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ positionsWire } = await import('../positions'))
})
const sum = (xs: readonly number[]): number => xs.reduce((a, b) => a + b, 0)
describe('positions wire (REQ-UI-026)', () => {
  const wire = (): ReturnType<typeof Projection.positionsWire> => positionsWire()
  it('lists single-leg positions only, and every working order as its own list', () => {
    expect(wire().positions.length).toBeGreaterThan(0)
    for (const p of wire().positions) {
      expect(p.side).toBe('LONG')
      expect(p.book).not.toBe('DRY')
    }
    for (const o of wire().orders) expect(['FILLED', 'CANCELLED', 'REJECTED', 'EXPIRED']).not.toContain(o.state)
  })
  it('makes every headline number the sum of the rows beneath it', () => {
    const { summary: s, positions: ps } = wire()
    expect(s.positions).toBe(ps.length)
    expect(s.net_pnl).toBeCloseTo(sum(ps.map((p) => p.pnl)), 4)
    expect(s.deployed).toBeCloseTo(sum(ps.map((p) => p.avg_cost * p.qty * p.multiplier)), 4)
    expect(s.value_now).toBeCloseTo(sum(ps.map((p) => p.bid * p.qty * p.multiplier)), 4)
    // Each position's P&L is rounded to the cent, so the total can differ from value minus cost by half a cent per position.
    expect(Math.abs(s.value_now - s.deployed - s.net_pnl)).toBeLessThanOrEqual(0.005 * ps.length)
    expect(ps.every((p) => p.pnl_basis === 'bid')).toBe(true)
    expect(s.working_orders).toBe(wire().orders.length)
    expect(s.contracts).toBe(sum(ps.map((p) => p.qty)))
    expect(s.avg_hold_s).not.toBeNull()
    expect(s.avg_hold_s ?? -1).toBeGreaterThanOrEqual(0)
  })
  it('works out what the targets are worth, how far each is, and the reward against the risk', () => {
    const { summary: s, positions: ps } = wire()
    expect(s.if_targets_fill).toBeCloseTo(sum(ps.map((p) => p.target?.if_fills ?? 0)), 4)
    for (const p of ps) {
      if (!p.target) continue
      expect(p.target.if_fills).toBeCloseTo((p.target.px - p.avg_cost) * p.qty * p.multiplier, 4)
      expect(p.target.to_go).toBeCloseTo(p.target.px - p.bid, 6)
      expect(p.target.progress_pct).toBeGreaterThanOrEqual(0)
      expect(p.target.progress_pct).toBeLessThanOrEqual(100)
    }
    expect(s.max_risk).toBe(s.deployed)
    if (s.reward_to_risk !== null) expect(s.reward_to_risk).toBeCloseTo(s.if_targets_fill / s.max_risk, 6)
  })
  it('counts a position as covered only when the engine says its protection is covered', () => {
    expect(wire().summary.covered).toBe(wire().positions.filter((p) => p.protection.state === 'COVERED').length)
  })
  it('masks the account number and names the route of every position', () => {
    for (const p of wire().positions) expect(p.route.account).toMatch(/^••••\d{4}$/)
  })
})
describe('working orders (REQ-UI-026)', () => {
  it('gives each order its own context: trade, contract, currency, quote and route, so it can be acted on alone', () => {
    for (const o of positionsWire().orders) {
      expect(o.trade_id).toMatch(/^S/)
      expect(o.contract).not.toBe('')
      expect(o.currency).toHaveLength(3)
      expect(o.route.account).toMatch(/^••••\d{4}$/)
    }
  })
  it('shows an entry order that has not filled, which has no position yet, instead of hiding it', async () => {
    const { engine } = await import('../adapter')
    const contract = engine.contract('SPX', 5900, 'C')
    const bid = engine.market.quote(contract)?.bid ?? 0
    const placed = engine.command('place_order', { quick: true, contract, qty: 2, limit: String(Math.max(0.05, bid / 1e6 - 3)), venue: 'ibkr', type: 'LMT' })
    expect(placed.ok).toBe(true)
    const wire = positionsWire()
    const resting = wire.orders.find((o) => o.role === 'ENTRY' && !o.has_position)
    expect(resting).toBeDefined()
    expect(resting?.side).toBe('BUY')
    expect(wire.summary.working_orders).toBe(wire.orders.length)
    expect(wire.positions.some((p) => p.trade_id === resting?.trade_id)).toBe(false)
  })
})
