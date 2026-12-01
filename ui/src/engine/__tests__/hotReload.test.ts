import { describe, expect, it } from 'vitest'
import { MockEngine } from '../engine'
// REQ-CFG-011: a saved setting is the one in force at the next use, with no restart. Each test saves a setting and then uses the
// engine the way the owner would, to show the next order, preflight or spread sees the new value and nothing is cached from before.
const fresh = (): MockEngine => new MockEngine({ scenario: 'DRY_RUN_PIPELINE' })
const save = (e: MockEngine, changes: Record<string, string | number | boolean>): void => {
  const r = e.config.applyChanges(changes, e.market.now, 'hot reload test', Object.keys(e.wealth.ladders))
  if (!r.ok) throw new Error(JSON.stringify(r.errors))
}
const code = (r: { ok: boolean; reason_code?: string }): string => (r.ok ? 'OK' : (r.reason_code ?? ''))
const preflight = (e: MockEngine, qty: number, limitFactor = 1): { can_submit: boolean; blocked: string[] } => {
  const o = e.byDelta('SPX', 'C', 0.3)
  const r = e.command('preflight_order', { venue: 'ibkr', contract: o.contract, qty, limit: ((o.mid * limitFactor) / 1e6).toFixed(2) })
  if (!r.ok) throw new Error(r.reason_code)
  return r.data as unknown as { can_submit: boolean; blocked: string[] }
}
describe('a saved setting is used by the next order, with no restart (REQ-CFG-011)', () => {
  it('Most positions open at once: lowering it refuses the next entry, raising it lets the next one in', () => {
    const e = fresh()
    save(e, { 'risk.max_open_positions': 1 })
    expect(code(e.manualBuy('SPX', 'C', 0.3, 1))).toBe('OK')
    expect(code(e.manualBuy('SPX', 'C', 0.3, 1))).toBe('RISK_MAX_POSITIONS')
    save(e, { 'risk.max_open_positions': 3 })
    expect(code(e.manualBuy('SPX', 'C', 0.3, 1))).toBe('OK')
  })
  it('Most contracts in one order: the next preflight and the next order both use the new limit', () => {
    const e = fresh()
    expect(preflight(e, 50).blocked).not.toContain('max_qty')
    save(e, { 'risk.max_qty_per_contract': 10 })
    expect(preflight(e, 50).blocked).toContain('max_qty')
    expect(code(e.manualBuy('SPX', 'C', 0.3, 50))).toBe('RISK_MAX_QTY')
    save(e, { 'risk.max_qty_per_contract': 100 })
    expect(preflight(e, 50).blocked).not.toContain('max_qty')
  })
  it('Price check against the market: a price that passed is refused after the band is narrowed', () => {
    const e = fresh()
    save(e, { 'risk.fat_finger_pct': 0.5 })
    expect(preflight(e, 1, 1.3).blocked).not.toContain('fat_finger')
    save(e, { 'risk.fat_finger_pct': 0.05 })
    expect(preflight(e, 1, 1.3).blocked).toContain('fat_finger')
  })
  it('a spread already open keeps the take-profit it was opened with, and the next one gets the new value (REQ-CFG-005)', () => {
    const e = fresh()
    const first = e.creditSpread('SPX', 'P', 1)
    expect(first.ok).toBe(true)
    const old = e.config.num('spread.take_profit_pct')
    const next = old === 0.5 ? 0.7 : 0.5
    save(e, { 'spread.take_profit_pct': next })
    const second = e.creditSpread('SPX', 'C', 1)
    expect(second.ok).toBe(true)
    const tp = (id: string | undefined): number | undefined => e.accounts.get('ibkr')?.trades.get(id ?? '')?.spread?.tpPct
    expect(tp(first.ok ? first.tradeId : undefined)).toBe(old)
    expect(tp(second.ok ? second.tradeId : undefined)).toBe(next)
  })
  it('Send all orders to: the next order goes to the new broker, and a trade already open stays where it was sent (REQ-A-019)', () => {
    const e = fresh()
    const first = e.manualBuy('SPX', 'C', 0.3, 1)
    e.command('venue_connect', { venue: 'tradier', environment: 'paper', fields: { token: 'abcdefghij1234' } })
    save(e, { 'routing.execution_venue': 'tradier' })
    e.stepSim(2000)
    const second = e.manualBuy('SPX', 'P', 0.3, 1)
    const where = (id: string | undefined): string | undefined => e.findTrade((t) => t.id === id)?.t.venue
    expect([where(first.ok ? first.tradeId : undefined), where(second.ok ? second.tradeId : undefined)]).toEqual(['ibkr', 'tradier'])
    const placed = e.command('preflight_order', { contract: e.byDelta('SPX', 'C', 0.3).contract, qty: 1, limit: '1.00' })
    expect(placed.ok).toBe(true)
    expect(e.venuesView().find((v) => v.venue === 'tradier')?.roles).toEqual(['EXEC'])
  })
  it('Get all prices from: the venue roles follow the saved choice, for every instrument', () => {
    const e = fresh()
    expect(e.venuesView().find((v) => v.venue === 'tastytrade')?.roles).toEqual(['DATA'])
    save(e, { 'routing.data_venue': 'ibkr' })
    expect(e.venuesView().find((v) => v.venue === 'ibkr')?.roles).toEqual(['DATA', 'EXEC'])
    expect(e.venuesView().find((v) => v.venue === 'tastytrade')?.roles).toEqual([])
  })
  it('Allow orders on an instrument: switching it off refuses the next entry and names the setting, and pre-flight says the same', () => {
    const e = fresh()
    save(e, { 'instrument.SPX.tradeable': false })
    const refused = e.manualBuy('SPX', 'C', 0.3, 1)
    expect(code(refused)).toBe('INSTRUMENT_NOT_TRADEABLE')
    expect(refused.ok ? '' : refused.message).toContain('Allow orders on SPX')
    expect(preflight(e, 1).blocked).toContain('entry_limits')
    save(e, { 'instrument.SPX.tradeable': true })
    expect(preflight(e, 1).blocked).not.toContain('entry_limits')
    expect(code(e.manualBuy('SPX', 'C', 0.3, 1))).toBe('OK')
  })
  it('Watch an instrument: switching it off refuses new entries on it', () => {
    const e = fresh()
    save(e, { 'instrument.SPY.enabled': false })
    expect(code(e.manualBuy('SPY', 'C', 0.3, 1))).toBe('INSTRUMENT_NOT_WATCHED')
  })
  it('Stop trading after a loss of: once the day is that far down new entries stop, a spread too, and raising the limit lets them in', () => {
    const e = fresh()
    e.accounts.get('ibkr')?.ledger.push({ id: 'L1', ts: e.market.now, kind: 'SELL', tradeId: null, lines: [{ code: 'PNL:REALIZED', dr: 1_200_000_000, cr: 0 }] })
    const refused = e.manualBuy('SPX', 'C', 0.3, 1)
    expect(code(refused)).toBe('RISK_DAILY_LOSS')
    expect(code(e.creditSpread('SPX', 'P', 1))).toBe('RISK_DAILY_LOSS')
    expect(preflight(e, 1).blocked).toContain('entry_limits')
    save(e, { 'risk.max_daily_loss_owner': 2000 })
    expect(code(e.manualBuy('SPX', 'C', 0.3, 1))).toBe('OK')
  })
  it('Most orders per second: the next order in the same second is refused, and goes through a second later', () => {
    const e = fresh()
    save(e, { 'risk.max_open_positions': 20, 'risk.max_orders_per_second': 2 })
    expect([1, 2, 3].map(() => code(e.manualBuy('SPX', 'C', 0.3, 1)))).toEqual(['OK', 'OK', 'RISK_ORDER_RATE'])
    e.stepSim(1100)
    expect(code(e.manualBuy('SPX', 'C', 0.3, 1))).toBe('OK')
  })
  it('Call a feed stale after, and Oldest quote an order may use: a frozen feed is stale at the saved time, and an old quote blocks pre-flight', () => {
    const e = fresh()
    e.market.freeze('SPX', true)
    e.stepSim(5000)
    expect(e.market.underlying('SPX')?.quality).toBe('LIVE')
    expect(preflight(e, 1).blocked).toContain('feed_fresh')
    save(e, { 'md.exec_quote_max_age_ms': 15000 })
    expect(preflight(e, 1).blocked).not.toContain('feed_fresh')
    save(e, { 'market.feed_stale_s': 6, 'market.feed_down_s': 20 })
    e.stepSim(2000)
    expect(e.market.underlying('SPX')?.quality).toBe('STALE')
    e.stepSim(16000)
    expect(e.market.underlying('SPX')?.quality).toBe('DOWN')
  })
  it('Scan an instrument: a strategy signal on an instrument that is not scanned is held back with its reason, and the others still pass', () => {
    const e = fresh()
    expect(e.signalBlocked('SPX')).toBeNull()
    save(e, { 'instrument.SPX.scannable': false })
    expect(e.signalBlocked('SPX')).toBe('INSTRUMENT_NOT_SCANNED')
    expect(e.signalBlocked('SPY')).toBeNull()
    save(e, { 'instrument.SPX.scannable': true })
    expect(e.signalBlocked('SPX')).toBeNull()
  })
  it('Protect trading hours from restarts: a restart inside trading hours is refused until the owner turns the protection off', () => {
    const e = new MockEngine({ scenario: 'STALE_FEED_BLOCKS_ENTRY' })
    const restart = (): string => { const r = e.command('restart', {}); return r.ok ? 'OK' : r.reason_code }
    expect(restart()).toBe('RTH_RESTART_BLOCKED')
    save(e, { 'mode.rth_restart_blackout': false })
    expect(restart()).toBe('OK')
  })
})
