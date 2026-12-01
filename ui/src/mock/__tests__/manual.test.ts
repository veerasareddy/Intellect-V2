import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { toPx } from '@engine/contract/money'
import { tickFor } from '@engine/contract/tick'
import { instrument } from '@engine/fixtures/instruments'
import type * as Commands from '../manualCommands'
import type * as Positions from '../positions'
import type * as Adapter from '../adapter'
// The mock adapter builds its engine from the page address when it loads. Give it one, and stop its timers
// so the engine only moves when a test moves it.
let engine: typeof Adapter.engine
let handleManual: typeof Commands.handleManual
let positionsWire: typeof Positions.positionsWire
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ engine } = await import('../adapter'))
  ;({ handleManual } = await import('../manualCommands'))
  ;({ positionsWire } = await import('../positions'))
})
const none = new URLSearchParams()
// Orders sent in the same simulated second count against the most-orders-per-second limit, so each test starts two seconds later.
beforeEach(() => { engine.stepSim(2000) })
type Obj = Record<string, unknown>
const call = (method: string, path: string, body?: Obj, query = none): { status?: number; body: Obj } => {
  const r = handleManual(method, path, query, body)
  if (!r) throw new Error(`no route for ${method} ${path}`)
  return { ...(r.status === undefined ? {} : { status: r.status }), body: r.body as Obj }
}
interface Row { strike: number; atm: boolean; call: { contract_id: string; bid: number; ask: number; tick: number; entry_prices: { key: string; price: number }[] }; put: { contract_id: string } }
const page = (symbol?: string): Obj => call('GET', '/api/manual', undefined, symbol ? new URLSearchParams({ symbol }) : none).body
const rows = (): Row[] => (page().chain as { rows: Row[] }).rows
const atm = (): Row => {
  const all = rows()
  const found = all.find((r) => r.atm) ?? all[0]
  if (!found) throw new Error('the chain has no rows')
  return found
}
const ticket = (over: Obj = {}): Obj => ({ contract_id: atm().call.contract_id, order_type: 'LMT', limit_px: String(atm().call.ask), qty_mode: 'MAN', qty: 1, capital: 100000, target: { enabled: true, pct: 25 }, ...over })
describe('manual page wire (REQ-UI-015, REQ-UI-016)', () => {
  it('lists the tradeable instruments in order, with exactly one selected, and the chain of the selected one', () => {
    const w = page() as { instruments: { symbol: string; selected: boolean }[]; symbol: string; chain: { rows: Row[] } }
    expect(w.instruments.map((i) => i.symbol).slice(0, 2)).toEqual(['SPX', 'SPY'])
    expect(w.instruments.filter((i) => i.selected).map((i) => i.symbol)).toEqual([w.symbol])
    expect(w.chain.rows.length).toBeGreaterThan(5)
    expect(w.chain.rows.filter((r) => r.atm)).toHaveLength(1)
  })
  it('offers entry prices on the tick grid of their own price, never above the ask, and never below one tick', () => {
    const symbol = String(page().symbol)
    for (const r of rows()) for (const side of [r.call]) {
      for (const e of side.entry_prices) {
        const px = toPx(e.price)
        expect(e.price).toBeLessThanOrEqual(side.ask + 1e-9)
        expect(e.price).toBeGreaterThanOrEqual(side.tick - 1e-9)
        expect(px % tickFor(instrument(symbol), px)).toBe(0)
      }
      expect(side.entry_prices[0]?.key).toBe('ASK')
      expect(new Set(side.entry_prices.map((e) => e.price)).size).toBe(side.entry_prices.length)
    }
  })
  it('says what the VIX is, which regime it is in, and what the trend decision is and why', () => {
    const rules = page().rules as { vix: { value: number; tier: string; label: string }; trend: { direction: string; bull_score: number; bear_score: number; conditions: { name: string; lean: string }[]; basis: string } }
    expect(rules.vix.value).toBeGreaterThan(0)
    expect(['CALM', 'NORMAL', 'ELEVATED', 'HIGH', 'EXTREME']).toContain(rules.vix.tier)
    expect(['STRONG_UP', 'LEAN_UP', 'CHOP', 'LEAN_DOWN', 'STRONG_DOWN']).toContain(rules.trend.direction)
    expect(rules.trend.conditions.length).toBe(4)
    expect(rules.trend.bull_score).toBe(rules.trend.conditions.filter((c) => c.lean === 'bull').length)
    expect(rules.trend.bear_score).toBe(rules.trend.conditions.filter((c) => c.lean === 'bear').length)
    expect(rules.trend.basis).toContain('not in the simulated feed')
  })
  it('lists every broker, and which one supplies prices and which takes orders for the instrument', () => {
    const venues = page().venues as { id: string; label: string; linked: boolean; data: boolean; exec: boolean }[]
    expect(venues.length).toBeGreaterThanOrEqual(3)
    expect(venues.filter((v) => v.exec)).toHaveLength(1)
    expect(venues.filter((v) => v.data)).toHaveLength(1)
    expect(venues.some((v) => !v.linked)).toBe(true)
  })
  it('names the manual route and says whether it is real money', () => {
    const route = page().route as { destination: string; real_money: boolean; account: string }
    expect(route.destination).toContain(route.account)
    expect(typeof route.real_money).toBe('boolean')
  })
  it('carries the ticket defaults from the configuration', () => {
    const d = page().defaults as { delta: number; capital: number; target_pct: number; arm_window_s: number }
    expect(d.delta).toBe(0.3)
    expect(d.capital).toBe(5000)
    expect(d.target_pct).toBe(25)
  })
  it('falls back to the focused instrument for an unknown symbol, and reports history readiness', () => {
    expect(page('NOPE').symbol).toBe(page().symbol)
    const r = page().readiness as { state: string; ready: number; total: number }
    expect(['READY', 'FILLING']).toContain(r.state)
    expect(r.ready).toBeLessThanOrEqual(r.total)
  })
  it('draws the lines the rules use: Heikin-Ashi, EMAs, SMA 18 and Moxy, each lined up with the bars and blank while warming up', () => {
    const w = page()
    const b = call('GET', '/api/manual/bars', undefined, new URLSearchParams({ symbol: String(w.symbol), timeframe: '5m' })).body as { bars: unknown[]; ha: unknown[]; ema: Record<string, (number | null)[]>; sma18: (number | null)[]; moxy: { points: unknown[]; state: { mom: string } | null }; volume_available: boolean; frames: string[] }
    expect(b.ha).toHaveLength(b.bars.length)
    for (const n of ['8', '21', '50', '100']) expect(b.ema[n]).toHaveLength(b.bars.length)
    expect(b.sma18).toHaveLength(b.bars.length)
    expect(b.moxy.points).toHaveLength(b.bars.length)
    expect(b.ema['8']?.[0]).toBeNull()
    expect(b.ema['8']?.[b.bars.length - 1]).not.toBeNull()
    expect(b.volume_available).toBe(true)
    expect(b.frames).toEqual(['1m', '2m', '5m', '10m', '15m'])
  })
  it('draws VWAP from the volume of the simulated feed: one value for every bar, none above the highest high or below the lowest low, and it says the volume is simulated', () => {
    const w = page()
    const b = call('GET', '/api/manual/bars', undefined, new URLSearchParams({ symbol: String(w.symbol), timeframe: '5m' })).body as unknown as { bars: { h: number; l: number }[]; vwap: (number | null)[]; volume_note: string }
    expect(b.vwap).toHaveLength(b.bars.length)
    const values = b.vwap.filter((v): v is number => v !== null)
    expect(values.length).toBeGreaterThan(10)
    expect(Math.min(...values)).toBeGreaterThanOrEqual(Math.min(...b.bars.map((x) => x.l)))
    expect(Math.max(...values)).toBeLessThanOrEqual(Math.max(...b.bars.map((x) => x.h)))
    expect(b.volume_note).toContain('simulated')
  })
  it('lets the owner pick any connected broker for a manual order, starts at the order broker from Config, and sends the order to the one picked', () => {
    const route = (broker?: string): { venue_id: string; choices: { id: string; is_default: boolean }[] } => (call('GET', '/api/manual', undefined, new URLSearchParams(broker === undefined ? {} : { broker })).body as { route: { venue_id: string; choices: { id: string; is_default: boolean }[] } }).route
    expect(route().venue_id).toBe(engine.executionVenue)
    expect(route().choices.map((c) => c.id)).toEqual(['ibkr', 'tastytrade'])
    expect(route().choices.filter((c) => c.is_default).map((c) => c.id)).toEqual([engine.executionVenue])
    expect(route('tastytrade').venue_id).toBe('tastytrade')
    expect(route('schwab').venue_id).toBe(engine.executionVenue)
    const chain = page().chain as { rows: { call: { contract_id: string; ask: number } }[] }
    const row = chain.rows[Math.floor(chain.rows.length / 2)]
    const body = { contract_id: row?.call.contract_id ?? '', order_type: 'LMT', limit_px: String(row?.call.ask ?? 0), qty_mode: 'MAN', qty: 1, capital: 5000, target: { enabled: false, pct: 0 }, broker: 'tastytrade' }
    const pf = call('POST', '/api/orders/preflight', body).body as { token: string }
    const before = [engine.accounts.get('tastytrade')?.trades.size, engine.accounts.get('ibkr')?.trades.size]
    const placed = call('POST', '/api/orders', { ...body, preflight_token: pf.token })
    expect(placed.status).toBe(202)
    expect([engine.accounts.get('tastytrade')?.trades.size, engine.accounts.get('ibkr')?.trades.size]).toEqual([(before[0] ?? 0) + 1, before[1]])
  })
  it('lists only the instruments Config watches, and says which ones have orders switched off', () => {
    const list = (): { symbol: string; orders_allowed: boolean }[] => (page().instruments as { symbol: string; orders_allowed: boolean }[])
    expect(list().map((i) => i.symbol)).toContain('SPY')
    engine.config.applyChanges({ 'instrument.SPY.enabled': false, 'instrument.QQQ.tradeable': false }, engine.market.now, 'test', Object.keys(engine.wealth.ladders))
    expect(list().map((i) => i.symbol)).not.toContain('SPY')
    expect(list().find((i) => i.symbol === 'QQQ')?.orders_allowed).toBe(false)
    expect(list().find((i) => i.symbol === 'SPX')?.orders_allowed).toBe(true)
    engine.config.applyChanges({ 'instrument.SPY.enabled': true, 'instrument.QQQ.tradeable': true }, engine.market.now, 'test back', Object.keys(engine.wealth.ladders))
  })
  it('refuses a timeframe the key does not have: a contract has 2m, 5m and 15m, and falls back to 2m', () => {
    const c = call('GET', '/api/manual/bars', undefined, new URLSearchParams({ symbol: String(page().symbol), contract_id: atm().call.contract_id, timeframe: '10m' })).body as { timeframe: string; frames: string[] }
    expect(c.timeframe).toBe('2m')
    expect(c.frames).toEqual(['2m', '5m', '15m'])
  })
  it('serves bars for the underlying, and for one contract, and nothing for a mismatched pair', () => {
    const w = page()
    const u = call('GET', '/api/manual/bars', undefined, new URLSearchParams({ symbol: String(w.symbol), timeframe: '5m' })).body as { bars: unknown[]; known: boolean }
    expect(u.known).toBe(true)
    expect(u.bars.length).toBeGreaterThan(10)
    const c = call('GET', '/api/manual/bars', undefined, new URLSearchParams({ symbol: String(w.symbol), contract_id: atm().call.contract_id })).body as { timeframe: string }
    expect(c.timeframe).toBe('2m')
    expect((call('GET', '/api/manual/bars', undefined, new URLSearchParams({ symbol: 'SPY', contract_id: atm().call.contract_id })).body as { bars: unknown[] }).bars).toEqual([])
  })
})
describe('manual pre-flight and placing (REQ-UI-018, REQ-API-006)', () => {
  it('runs every check with a plain-words title and says which one blocks first', () => {
    const r = call('POST', '/api/orders/preflight', ticket({ qty: 0 })).body as { checks: { name: string; label: string; detail: string }[]; blocking: { name: string; label: string } | null; can_submit: boolean }
    expect(r.checks.length).toBeGreaterThanOrEqual(10)
    for (const c of r.checks) { expect(c.label).not.toBe(c.name); expect(c.label.length).toBeGreaterThan(3) }
    expect(r.can_submit).toBe(false)
    expect(r.blocking?.name).toBe('quantity')
  })
  it('prices the target from dollars to make as well as from a percent, and both land on the tick grid', () => {
    const byPct = call('POST', '/api/orders/preflight', ticket({ qty_mode: 'MAN', qty: 4, target: { enabled: true, pct: 25 } })).body as { resolved: { target_px: string; target_gain: string } }
    const byUsd = call('POST', '/api/orders/preflight', ticket({ qty_mode: 'MAN', qty: 4, target: { enabled: true, pct: 0, gain: 500 } })).body as { resolved: { target_px: string; target_gain: string } }
    expect(Number(byUsd.resolved.target_gain)).toBeGreaterThanOrEqual(500)
    expect(Number(byUsd.resolved.target_gain)).toBeLessThan(500 + 4 * 100 * 0.1 + 1e-6)
    expect(Number(byPct.resolved.target_px)).toBeGreaterThan(atm().call.ask)
  })
  it('sizes automatically from the capital, exactly, and shows the target and the most it can lose', () => {
    const ask = atm().call.ask
    const r = call('POST', '/api/orders/preflight', ticket({ qty_mode: 'AUTO', capital: 5000 })).body as { resolved: { qty: number; cost: string; max_loss: string; target_px: string } }
    expect(r.resolved.qty).toBe(Math.floor(5000 / (ask * 100)))
    expect(Number(r.resolved.cost)).toBeLessThanOrEqual(5000)
    expect(r.resolved.max_loss).toBe(r.resolved.cost)
    expect(Number(r.resolved.target_px)).toBeGreaterThan(ask)
  })
  it('refuses a bad limit price before the engine sees it', () => {
    const r = call('POST', '/api/orders/preflight', ticket({ limit_px: 'abc' }))
    expect(r.status).toBe(400)
    expect(r.body.reason_code).toBe('INVALID_PRICE')
    expect(call('POST', '/api/orders/preflight', ticket({ contract_id: '' })).body.reason_code).toBe('CONTRACT_REQUIRED')
  })
  it('places an order only with the token it was checked with, and a token works once', () => {
    const t = ticket()
    const pf = call('POST', '/api/orders/preflight', t).body as { token: string; can_submit: boolean }
    expect(pf.can_submit).toBe(true)
    const refused = call('POST', '/api/orders', { ...t, qty: 2, preflight_token: pf.token })
    expect(refused.status).toBe(422)
    expect(refused.body.reason_code).toBe('PREFLIGHT_TOKEN_INVALID')
    const pf2 = call('POST', '/api/orders/preflight', t).body as { token: string }
    const ok = call('POST', '/api/orders', { ...t, preflight_token: pf2.token })
    expect(ok.status).toBe(202)
    expect(ok.body.order_id).toBeTruthy()
    expect(ok.body.trade_id).toMatch(/^S/)
    expect(call('POST', '/api/orders', { ...t, preflight_token: pf2.token }).body.reason_code).toBe('PREFLIGHT_TOKEN_INVALID')
  })
  it('lets quick mode skip the token but never the gates', () => {
    const quick = call('POST', '/api/orders', { ...ticket(), quick: true })
    // Either it was accepted, or a gate (here the position limit, filled by earlier tests) said no: never a missing-token refusal.
    expect(quick.body.reason_code === undefined || quick.body.reason_code === 'RISK_MAX_POSITIONS').toBe(true)
    const refused = call('POST', '/api/orders', { ...ticket({ limit_px: '99.00' }), quick: true })
    expect(refused.status).toBe(422)
    expect(['RISK_FAT_FINGER', 'RISK_MAX_POSITIONS']).toContain(refused.body.reason_code)
    expect(refused.body.reason_code).not.toBe('PREFLIGHT_TOKEN_INVALID')
  })
  it('names the contract and the instrument of every position and order, so the strip can match a chain row', () => {
    const w = positionsWire()
    for (const row of [...w.positions, ...w.orders]) {
      expect(row.contract_id).toContain(row.symbol)
      expect(row.symbol).toMatch(/^[A-Z]+$/)
    }
  })
})
describe('instrument switch (REQ-UI-022)', () => {
  it('refuses an unknown instrument', () => {
    expect(call('PUT', '/api/market/focus', { symbol: 'NOPE' }).status).toBe(404)
  })
  it('names the exposure that conflicts and switches only when confirmed', () => {
    const from = String(page().symbol)
    const to = ['SPX', 'SPY', 'ES'].find((s) => s !== from) ?? 'SPY'
    const r = call('PUT', '/api/market/focus', { symbol: to })
    if (r.status === 409) {
      expect(r.body.reason_code).toBe('SWITCH_CONFLICT')
      expect(JSON.stringify(r.body.evidence)).toContain('previous')
      expect(call('PUT', '/api/market/focus', { symbol: to, confirm: true }).body.symbol).toBe(to)
    } else expect(r.body.symbol).toBe(to)
    expect(page().symbol).toBe(to)
  })
})
