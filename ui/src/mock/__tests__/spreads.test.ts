import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import type * as Commands from '../spreadCommands'
import type * as Wire from '../spreads'
import type * as Adapter from '../adapter'
// The mock adapter builds its engine from the page address when it loads. Give it one, and stop its timers
// so the engine only moves when a test moves it.
let engine: typeof Adapter.engine
let handleSpreads: typeof Commands.handleSpreads
let spreadsWire: typeof Wire.spreadsWire
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ engine } = await import('../adapter'))
  ;({ handleSpreads } = await import('../spreadCommands'))
  ;({ spreadsWire } = await import('../spreads'))
})
// Orders sent in the same simulated second count against the most-orders-per-second limit, so each test starts two seconds later.
beforeEach(() => { engine.stepSim(2000) })
type Obj = Record<string, unknown>
const call = (method: string, path: string, body?: Obj): { status?: number; body: Obj } => {
  const r = handleSpreads(method, path, new URLSearchParams(), body)
  if (!r) throw new Error(`no route for ${method} ${path}`)
  return { ...(r.status === undefined ? {} : { status: r.status }), body: r.body as Obj }
}
const ticket = (over: Obj = {}): Obj => ({ symbol: 'SPX', venue: 'ibkr', structure: 'CREDIT_SPREAD', right: 'P', delta: 0.3, width: 5, price_mode: 'MID', qty_mode: 'AUTO', ...over })
interface Pre { token: string; can_submit: boolean; blocking: { name: string } | null; checks: { name: string; result: string; label: string; detail: string }[]; legs: { side: string; contract_id: string; label: string }[]; resolved: Obj }
const pre = (over: Obj = {}): { status?: number; body: Pre } => call('POST', '/api/spreads/preflight', ticket(over)) as unknown as { status?: number; body: Pre }
describe('spreads page wire (REQ-UI-009)', () => {
  it('counts the open spreads it lists, each with its legs, and gives the setup the ticket needs', () => {
    const w = spreadsWire()
    expect(w.kpis.open).toBe(w.open.length)
    for (const o of w.open) expect(o.legs.length).toBeGreaterThanOrEqual(2)
    expect(w.setup.structures.map((s) => s.key)).toEqual(['CREDIT_SPREAD', 'DEBIT_SPREAD', 'IRON_CONDOR', 'STRADDLE', 'STRANGLE'])
    expect(w.setup.instruments.find((i) => i.symbol === 'SPX')?.width_presets).toEqual([5, 10, 15, 20])
  })
  it('answers GET /api/spreads and ignores paths that are not its own', () => {
    expect(call('GET', '/api/spreads').body.kpis).toBeDefined()
    expect(handleSpreads('GET', '/api/manual', new URLSearchParams(), undefined)).toBeUndefined()
  })
})
describe('spread pre-flight (REQ-UI-028)', () => {
  it('builds two legs for a put credit spread, sells the nearer one and says every check in words', () => {
    const r = pre()
    expect(r.status).toBeUndefined()
    expect(r.body.legs.map((l) => l.side)).toEqual(['SELL', 'BUY'])
    expect(r.body.checks.length).toBeGreaterThan(8)
    for (const c of r.body.checks) { expect(c.label).not.toBe(c.name); expect(c.detail.length).toBeGreaterThan(0) }
    expect(r.body.resolved.credit).toBe(true)
    expect(Number(r.body.resolved.qty)).toBeGreaterThanOrEqual(1)
  })
  it('builds four legs for an iron condor and two for a straddle', () => {
    expect(pre({ structure: 'IRON_CONDOR' }).body.legs).toHaveLength(4)
    expect(pre({ structure: 'STRADDLE' }).body.legs).toHaveLength(2)
  })
  it('refuses unknown input before the engine sees it', () => {
    expect(call('POST', '/api/spreads/preflight', ticket({ symbol: 'NOPE' })).status).toBe(400)
    expect(call('POST', '/api/spreads/preflight', ticket({ structure: 'BUTTERFLY' })).body.reason_code).toBe('UNKNOWN_STRUCTURE')
    expect(call('POST', '/api/spreads/preflight', ticket({ venue: 'nowhere' })).body.reason_code).toBe('UNKNOWN_VENUE')
    expect(call('POST', '/api/spreads/preflight', ticket({ delta: 0.9 })).body.reason_code).toBe('INVALID_DELTA')
    expect(call('POST', '/api/spreads/preflight', ticket({ width: 0 })).body.reason_code).toBe('INVALID_WIDTH')
    expect(call('POST', '/api/spreads/preflight', ticket({ price_mode: 'CUSTOM', custom_net: '-1' })).body.reason_code).toBe('INVALID_PRICE')
  })
  it('names a width the chain does not reach instead of inventing a strike', () => {
    const r = call('POST', '/api/spreads/preflight', ticket({ width: 100000 }))
    expect(r.status).toBe(422)
    expect(r.body.reason_code).toBe('STRIKE_NOT_IN_CHAIN')
  })
  it('blocks a custom net price above the width, and names the check', () => {
    const r = pre({ price_mode: 'CUSTOM', custom_net: '9.00' })
    expect(r.body.can_submit).toBe(false)
    expect(r.body.blocking?.name).toBe('price')
  })
})
describe('placing and closing a spread', () => {
  it('refuses to place without a pre-flight token', () => {
    const r = call('POST', '/api/spreads', ticket())
    expect(r.status).toBe(400)
    expect(r.body.reason_code).toBe('PREFLIGHT_TOKEN_REQUIRED')
  })
  it('refuses a token that belongs to another spread, and sends nothing', () => {
    const token = pre().body.token
    const before = spreadsWire().working.length + spreadsWire().open.length
    const r = call('POST', '/api/spreads', ticket({ structure: 'DEBIT_SPREAD', preflight_token: token }))
    expect(r.status).toBe(422)
    expect(r.body.reason_code).toBe('PREFLIGHT_TOKEN_INVALID')
    expect(spreadsWire().working.length + spreadsWire().open.length).toBe(before)
  })
  it('places the checked spread once, and the token cannot be used again', () => {
    const token = pre().body.token
    const placed = call('POST', '/api/spreads', ticket({ preflight_token: token }))
    expect(placed.status).toBe(202)
    expect(String(placed.body.trade_id)).toMatch(/^S/)
    expect(call('POST', '/api/spreads', ticket({ preflight_token: token })).body.reason_code).toBe('PREFLIGHT_TOKEN_INVALID')
  })
  it('closes an open spread, which then leaves the open list and appears in the history', () => {
    const open = spreadsWire().open.find((o) => o.state === 'OPEN')
    if (!open) throw new Error('the fresh engine has no open spread')
    const r = call('POST', `/api/spreads/${open.trade_id}/close`)
    expect(r.status).toBe(202)
    expect(spreadsWire().open.find((o) => o.trade_id === open.trade_id)?.state_text ?? 'Closing').toBe('Closing')
    for (let i = 0; i < 40; i++) engine.tick(500)
    expect(spreadsWire().open.some((o) => o.trade_id === open.trade_id)).toBe(false)
    expect(spreadsWire().history.some((h) => h.trade_id === open.trade_id)).toBe(true)
  })
  it('refuses to close a spread that does not exist', () => {
    const r = call('POST', '/api/spreads/S000000/close')
    expect(r.status).toBe(404)
    expect(r.body.reason_code).toBe('SPREAD_NOT_FOUND')
  })
})
const settle = (): void => { for (let i = 0; i < 6; i++) engine.tick(500) }
const resting = (net: string): string => {
  const token = pre({ price_mode: 'CUSTOM', custom_net: net }).body.token
  const placed = call('POST', '/api/spreads', ticket({ price_mode: 'CUSTOM', custom_net: net, preflight_token: token }))
  expect(placed.status).toBe(202)
  return String(placed.body.trade_id)
}
const workingOf = (id: string) => spreadsWire().working.find((w) => w.trade_id === id)
describe('changing a working order', () => {
  it('rests a credit that is above the market, shows where the market is, and fills after the price is lowered', () => {
    const id = resting('4.50')
    settle()
    const w = workingOf(id)
    expect(w).toMatchObject({ role: 'ENTRY', side: 'SELL', credit: true, net: 4.5 })
    expect(w?.market_net).toBeGreaterThan(0)
    expect(w?.natural_net).toBeLessThanOrEqual(w?.market_net ?? 0)
    expect(w?.tick).toBeGreaterThan(0)
    expect(w?.legs.length).toBe(2)
    const r = call('POST', `/api/spreads/orders/${w?.order_id}/modify`, { net: '1.00' })
    expect(r.status).toBe(202)
    settle()
    expect(workingOf(id)).toBeUndefined()
    expect(spreadsWire().open.some((o) => o.trade_id === id)).toBe(true)
  })
  it('refuses a net price above the width, and a price that is not a number', () => {
    const id = resting('4.50')
    const orderId = workingOf(id)?.order_id
    expect(call('POST', `/api/spreads/orders/${orderId}/modify`, { net: '9.00' }).body.reason_code).toBe('INVALID_SPREAD_PRICE')
    expect(call('POST', `/api/spreads/orders/${orderId}/modify`, { net: 'abc' }).body.reason_code).toBe('INVALID_PRICE')
    expect(call('POST', `/api/spreads/orders/${orderId}/modify`, { net: '0' }).body.reason_code).toBe('INVALID_PRICE')
    expect(workingOf(id)?.net).toBe(4.5)
  })
  it('cancels a working entry, and the spread never opens', () => {
    const id = resting('4.50')
    const orderId = workingOf(id)?.order_id
    expect(call('POST', `/api/spreads/orders/${orderId}/cancel`).status).toBe(202)
    settle()
    expect(workingOf(id)).toBeUndefined()
    expect(spreadsWire().open.some((o) => o.trade_id === id)).toBe(false)
    expect(call('POST', `/api/spreads/orders/${orderId}/cancel`).body.reason_code).toBe('ORDER_NOT_WORKING')
  })
})
describe('closing an open spread at a limit', () => {
  const firstOpen = () => { const o = spreadsWire().open.find((x) => x.state === 'OPEN' && x.book !== 'DRY'); if (!o) throw new Error('no open spread'); return o }
  it('keeps a close that is below the market working, can be cancelled, and the spread is open again', () => {
    const open = firstOpen()
    expect(call('POST', `/api/spreads/${open.trade_id}/close`, { limit: '0.05' }).status).toBe(202)
    settle()
    const w = workingOf(open.trade_id)
    expect(w).toMatchObject({ role: 'EXIT', side: 'BUY', net: 0.05 })
    expect(spreadsWire().open.find((o) => o.trade_id === open.trade_id)?.state_text).toBe('Closing')
    expect(call('POST', `/api/spreads/${open.trade_id}/close`).body.reason_code).toBe('SPREAD_ALREADY_CLOSING')
    expect(call('POST', `/api/spreads/orders/${w?.order_id}/cancel`).status).toBe(202)
    settle()
    expect(workingOf(open.trade_id)).toBeUndefined()
    expect(spreadsWire().open.find((o) => o.trade_id === open.trade_id)?.state_text).toBe('Open')
  })
  it('refuses a close price outside zero to the width, and a price that is not a number', () => {
    const open = firstOpen()
    expect(call('POST', `/api/spreads/${open.trade_id}/close`, { limit: 'x' }).body.reason_code).toBe('INVALID_PRICE')
    expect(call('POST', `/api/spreads/${open.trade_id}/close`, { limit: '50' }).body.reason_code).toBe('INVALID_SPREAD_CLOSE_PRICE')
    expect(spreadsWire().open.find((o) => o.trade_id === open.trade_id)?.state_text).toBe('Open')
  })
})
describe('adjusting the exit rules of an open spread', () => {
  const firstOpen = () => { const o = spreadsWire().open.find((x) => x.state === 'OPEN' && x.book !== 'DRY'); if (!o) throw new Error('no open spread'); return o }
  it('previews the levels and results without changing anything', () => {
    const open = firstOpen()
    const r = call('POST', `/api/spreads/${open.trade_id}/exits/preview`, { take_profit_pct: 25, stop_loss_pct: 50 })
    expect(r.body.take_profit_net).toBeCloseTo(open.entry_net * 0.75, 1)
    expect(r.body.stop_loss_net).toBeCloseTo(open.entry_net * 1.5, 1)
    expect(Number(r.body.take_profit_pnl)).toBeGreaterThan(0)
    expect(Number(r.body.stop_loss_pnl)).toBeLessThan(0)
    expect(firstOpen().exits.take_profit_pct).toBe(open.exits.take_profit_pct)
  })
  it('sets new rules, shows the new trigger levels, and records the change on the trade', () => {
    const open = firstOpen()
    expect(call('POST', `/api/spreads/${open.trade_id}/exits`, { take_profit_pct: 30, stop_loss_pct: 80 }).status).toBe(202)
    const now = firstOpen()
    expect(now.exits).toMatchObject({ take_profit_pct: 30, stop_loss_pct: 80, armed: true })
    expect(now.target_net).toBeCloseTo(open.entry_net * 0.7, 1)
    expect(now.stop_net).toBeCloseTo(open.entry_net * 1.8, 1)
  })
  it('refuses a share that makes no sense, and one that is not a number', () => {
    const open = firstOpen()
    expect(call('POST', `/api/spreads/${open.trade_id}/exits`, { take_profit_pct: 0, stop_loss_pct: 80 }).body.reason_code).toBe('INVALID_TAKE_PROFIT')
    expect(call('POST', `/api/spreads/${open.trade_id}/exits`, { take_profit_pct: 'a', stop_loss_pct: 80 }).body.reason_code).toBe('INVALID_EXITS')
  })
  it('shows the cushion of each short strike and the break-evens', () => {
    const open = firstOpen()
    const short = open.legs.find((l) => l.side === 'SELL')
    expect(short?.cushion_pts).not.toBeNull()
    expect(open.legs.find((l) => l.side === 'BUY')?.cushion_pts).toBeNull()
    expect(open.breakevens.length).toBeGreaterThan(0)
    expect(open.spot).toBeGreaterThan(0)
  })
})
describe('sizing and strike choices (REQ-UI-028)', () => {
  interface Resolved { qty: number; max_loss: number; max_loss_unit: number; left_over: number | null; payoff: { price: number; pnl: number }[]; capped: boolean }
  const resolved = (over: Obj = {}): Resolved => (pre(over).body.resolved as unknown as Resolved)
  it('sizes from the amount the owner chooses, rounding down, and shows what is left over', () => {
    const r = resolved({ qty_mode: 'AMOUNT', amount: 1000 })
    expect(r.qty).toBe(Math.floor(1000 / r.max_loss_unit))
    expect(r.max_loss).toBeCloseTo(r.qty * r.max_loss_unit, 2)
    expect(r.max_loss).toBeLessThanOrEqual(1000)
    expect(r.left_over).toBeCloseTo(1000 - r.max_loss, 2)
  })
  it('blocks an amount that does not cover one spread, naming the check and saying why in words', () => {
    const r = pre({ qty_mode: 'AMOUNT', amount: 10 })
    expect(r.body.can_submit).toBe(false)
    expect(r.body.blocking?.name).toBe('quantity')
    expect(r.body.checks.find((c) => c.name === 'quantity')?.detail).toContain('Raise the amount')
  })
  it('sends exactly the typed number of spreads', () => {
    expect(resolved({ qty_mode: 'MAN', qty: 3 }).qty).toBe(3)
  })
  it('returns the curve at expiry and the price now', () => {
    const r = pre()
    expect((r.body.resolved as unknown as { payoff: unknown[] }).payoff.length).toBe(4)
    expect((r.body as unknown as { spot: number }).spot).toBeGreaterThan(0)
  })
  it('moves the short strike one row at a time, away from the money or toward it', () => {
    const strike = (over: Obj): number => Number(pre(over).body.legs[0]?.label.split(' ')[1]?.replace(/[CP]$/, ''))
    const base = strike({})
    expect(strike({ shift: 1 })).toBeLessThan(base)
    expect(strike({ shift: -1 })).toBeGreaterThan(base)
    expect(strike({ right: 'C', shift: 1 })).toBeGreaterThan(strike({ right: 'C' }))
  })
  it('refuses a shift that leaves the chain, and one that is not a small whole number', () => {
    expect(call('POST', '/api/spreads/preflight', ticket({ shift: 50 })).body.reason_code).toBe('INVALID_SHIFT')
    expect(call('POST', '/api/spreads/preflight', ticket({ shift: 1.5 })).body.reason_code).toBe('INVALID_SHIFT')
    expect(call('POST', '/api/spreads/preflight', ticket({ amount: -5 })).body.reason_code).toBe('INVALID_AMOUNT')
  })
})
