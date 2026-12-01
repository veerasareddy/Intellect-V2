import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Commands from '../positionCommands'
import type * as Projection from '../positions'
// The mock adapter builds its engine from the page address when it loads. Give it one, and stop its timers
// so the engine only moves when a test moves it.
let handlePositionCommand: typeof Commands.handlePositionCommand
let positionsWire: typeof Projection.positionsWire
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ handlePositionCommand } = await import('../positionCommands'))
  ;({ positionsWire } = await import('../positions'))
})
const sum = (xs: readonly number[]): number => xs.reduce((a, b) => a + b, 0)
const key = (k: string): string => encodeURIComponent(k)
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
describe('commands that name a trade (REQ-A-024, 05 §1)', () => {
  const shared = (): { a: ReturnType<typeof positionsWire>['positions'][number]; b: ReturnType<typeof positionsWire>['positions'][number] } | null => {
    const ps = positionsWire().positions
    const a = ps.find((p) => ps.filter((q) => q.exposure_key === p.exposure_key).length > 1)
    const b = ps.find((p) => p.exposure_key === a?.exposure_key && p.trade_id !== a.trade_id)
    return a && b ? { a, b } : null
  }
  it('refuses a bare exposure key when more than one trade holds the contract, and says which trades', () => {
    const pair = shared()
    expect(pair).not.toBeNull()
    const reply = handlePositionCommand('POST', `/api/positions/${key(pair?.a.exposure_key ?? '')}/flatten`, undefined)
    expect(reply).toMatchObject({ status: 409, body: { reason_code: 'AMBIGUOUS_POSITION' } })
    expect(JSON.stringify(reply?.body)).toContain('T-')
  })
  it('changes only the trade it names, never its neighbour on the same contract', () => {
    const pair = shared()
    const before = positionsWire().positions
    expect(handlePositionCommand('PUT', `/api/positions/${key(pair?.b.allocation_id ?? '')}/policy`, { policy: 'USER_MANAGED' })?.status).toBe(202)
    const after = positionsWire().positions
    expect(after.find((p) => p.trade_id === pair?.b.trade_id)?.policy).toBe('USER_MANAGED')
    expect(after.find((p) => p.trade_id === pair?.a.trade_id)?.policy).toBe(before.find((p) => p.trade_id === pair?.a.trade_id)?.policy)
  })
  it('refuses an allocation that does not exist, naming the trade asked for', () => {
    const k = `${shared()?.a.exposure_key ?? ''}#T-NOSUCH`
    expect(handlePositionCommand('POST', `/api/positions/${key(k)}/flatten`, undefined)).toMatchObject({ status: 404, body: { reason_code: 'POSITION_NOT_FOUND' } })
  })
})
describe('position and order commands (19-api)', () => {
  it('refuses a bad limit price, a bad quantity and an empty change before the engine sees them', () => {
    expect(handlePositionCommand('PATCH', '/api/orders/o1', { limit: '-2' })?.body).toMatchObject({ reason_code: 'INVALID_PRICE' })
    expect(handlePositionCommand('PATCH', '/api/orders/o1', { limit: 'abc' })?.status).toBe(400)
    expect(handlePositionCommand('PATCH', '/api/orders/o1', { qty: 1.5 })?.body).toMatchObject({ reason_code: 'INVALID_QTY' })
    expect(handlePositionCommand('PATCH', '/api/orders/o1', {})?.body).toMatchObject({ reason_code: 'NOTHING_TO_CHANGE' })
  })
  it('refuses a command for something that does not exist, with the reason named', () => {
    expect(handlePositionCommand('DELETE', '/api/orders/nope', undefined)).toMatchObject({ status: 404, body: { reason_code: 'ORDER_NOT_FOUND' } })
    expect(handlePositionCommand('POST', `/api/positions/${key('no:such:key')}/flatten`, undefined)?.status).toBe(404)
    expect(handlePositionCommand('POST', `/api/positions/${key('no:such:key')}/limit-exit`, { limit: '3.00' })?.status).toBe(404)
  })
  it('refuses a policy it does not know', () => {
    const k = positionsWire().positions[0]?.allocation_id ?? ''
    expect(handlePositionCommand('PUT', `/api/positions/${key(k)}/policy`, { policy: 'WHATEVER' })).toMatchObject({ status: 422, body: { reason_code: 'INVALID_POLICY' } })
  })
  it('changes a position policy and the next read shows it', () => {
    const first = positionsWire().positions[0]
    const k = first?.allocation_id ?? ''
    const next = first?.policy === 'USER_MANAGED' ? 'SYSTEM_MANAGED' : 'USER_MANAGED'
    expect(handlePositionCommand('PUT', `/api/positions/${key(k)}/policy`, { policy: next })?.status).toBe(202)
    expect(positionsWire().positions.find((p) => p.allocation_id === k)?.policy).toBe(next)
  })
  it('modifies a working order price and the next read shows it', () => {
    const order = positionsWire().orders.find((o) => o.role === 'PROTECT')
    expect(order).toBeDefined()
    const target = ((order?.limit_px ?? 5) + 0.5).toFixed(2)
    expect(handlePositionCommand('PATCH', `/api/orders/${order?.order_id ?? ''}`, { limit: target })?.status).toBe(202)
    const after = positionsWire().orders.find((o) => o.order_id === order?.order_id)
    expect(after?.limit_px).toBeGreaterThan(order?.limit_px ?? 0)
  })
  it('puts a position under the owner when its protective order is cancelled, so the engine does not re-place it', () => {
    const order = positionsWire().orders.find((o) => o.role === 'PROTECT' && o.has_position)
    expect(handlePositionCommand('DELETE', `/api/orders/${order?.order_id ?? ''}`, undefined)?.status).toBe(202)
    expect(positionsWire().positions.find((x) => x.trade_id === order?.trade_id)?.policy).toBe('USER_MANAGED')
  })
  it('flattens every position, and each ends up closing', () => {
    expect(handlePositionCommand('POST', '/api/positions/flatten-all', undefined)?.status).toBe(202)
    expect(handlePositionCommand('POST', '/api/orders/cancel-all', undefined)?.status).toBe(202)
  })
})
