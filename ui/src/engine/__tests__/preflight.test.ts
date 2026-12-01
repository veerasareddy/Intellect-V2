import { describe, expect, it } from 'vitest'
import { toPx } from '../contract/money'
import { instrument } from '../fixtures/instruments'
import { pctForGain, runPreflight, type PreflightContext, type PreflightInput } from '../preflight'
const ctx = (over: Partial<PreflightContext> = {}): PreflightContext => ({
  inst: instrument('SPX'), venueState: 'READY', killSwitch: false, feedQuality: 'LIVE', bid: toPx(2.05), ask: toPx(2.1), mid: toPx(2.075), buyingPower: toPx(100_000),
  openTrades: 0, countsAgainstPositions: true, maxQty: 50, maxPositions: 5, fatFingerPct: 0.2, entryRefusal: null, ...over,
})
const input = (over: Partial<PreflightInput> = {}): PreflightInput => ({ qtyMode: 'AUTO', qty: 0, capital: 4200, limit: toPx(2.1), targetPct: 0.25, ...over })
const result = (name: string, r: ReturnType<typeof runPreflight>): string | undefined => r.checks.find((c) => c.name === name)?.result
describe('manual pre-flight', () => {
  it('works out the quantity exactly: 4,200 at 2.10 with a multiplier of 100 buys 20, with nothing left over', () => {
    const r = runPreflight(input(), ctx())
    expect(r.resolved.qty).toBe(20)
    expect(r.resolved.cost).toBe(toPx(4200))
    expect(r.resolved.leftOver).toBe(0)
    expect(r.canSubmit).toBe(true)
  })
  it('rounds the quantity down so it never spends more than the capital', () => {
    const r = runPreflight(input({ capital: 4299 }), ctx())
    expect(r.resolved.qty).toBe(20)
    expect(r.resolved.cost).toBeLessThanOrEqual(toPx(4299))
    expect(r.resolved.leftOver).toBe(toPx(99))
  })
  it('refuses when the capital does not cover one contract, and names the check', () => {
    const r = runPreflight(input({ capital: 100 }), ctx())
    expect(r.canSubmit).toBe(false)
    expect(r.blocked[0]).toBe('quantity')
  })
  it('caps an automatic quantity at the per-contract maximum and warns that it did', () => {
    const r = runPreflight(input({ capital: 100_000 }), ctx())
    expect(r.resolved.qty).toBe(50)
    expect(r.resolved.capped).toBe(true)
    expect(result('capital', r)).toBe('WARN')
    expect(r.canSubmit).toBe(true)
  })
  it('uses the typed quantity in manual mode and fails when it costs more than the capital', () => {
    expect(runPreflight(input({ qtyMode: 'MAN', qty: 10 }), ctx()).canSubmit).toBe(true)
    const over = runPreflight(input({ qtyMode: 'MAN', qty: 30 }), ctx())
    expect(over.blocked).toEqual(['capital'])
  })
  it('refuses a quantity of zero or a fraction, and one above the maximum', () => {
    expect(runPreflight(input({ qtyMode: 'MAN', qty: 0 }), ctx()).blocked).toContain('quantity')
    expect(runPreflight(input({ qtyMode: 'MAN', qty: 51, capital: 1_000_000 }), ctx()).blocked).toContain('max_qty')
  })
  it('snaps a limit to the tick grid, warns, and prices the order at the snapped limit', () => {
    const r = runPreflight(input({ limit: toPx(2.13), qtyMode: 'MAN', qty: 1 }), ctx())
    expect(result('tick_grid', r)).toBe('WARN')
    expect(r.resolved.price).toBe(toPx(2.1))
  })
  it('refuses a limit far from the mid (fat finger)', () => {
    const r = runPreflight(input({ limit: toPx(3.5), qtyMode: 'MAN', qty: 1 }), ctx())
    expect(r.blocked).toContain('fat_finger')
  })
  it('prices a market order at the ask', () => {
    const r = runPreflight(input({ limit: null }), ctx())
    expect(r.resolved.price).toBe(toPx(2.1))
    expect(result('fat_finger', r)).toBe('PASS')
  })
  it('blocks on a stale feed, a missing quote, a kill switch, a venue that is not ready and a full book', () => {
    expect(runPreflight(input(), ctx({ feedQuality: 'STALE' })).blocked).toContain('feed_fresh')
    expect(runPreflight(input(), ctx({ bid: 0 })).blocked).toContain('quote_present')
    expect(runPreflight(input(), ctx({ killSwitch: true })).blocked).toContain('kill_switch')
    expect(runPreflight(input(), ctx({ venueState: 'DOWN' })).blocked).toContain('venue_ready')
    expect(runPreflight(input(), ctx({ openTrades: 5 })).blocked).toContain('max_positions')
    expect(runPreflight(input(), ctx({ openTrades: 5, countsAgainstPositions: false })).canSubmit).toBe(true)
  })
  it('blocks an order larger than the buying power', () => {
    expect(runPreflight(input(), ctx({ buyingPower: toPx(1000) })).blocked).toContain('buying_power')
  })
  it('puts the target on the tick grid, rounded up, with what it would earn', () => {
    const r = runPreflight(input({ qtyMode: 'MAN', qty: 10, targetPct: 0.25 }), ctx())
    expect(r.resolved.targetPx).toBe(toPx(2.65))
    expect(r.resolved.targetGain).toBe(toPx((2.65 - 2.1) * 10 * 100))
    expect(runPreflight(input({ targetPct: null }), ctx()).resolved.targetPx).toBeNull()
  })
  it('works the target price out from the dollars to make, on the tick grid, rounded up so it never earns less', () => {
    const r = runPreflight(input({ qtyMode: 'MAN', qty: 10, targetPct: null, targetGain: 1100 }), ctx())
    expect(r.resolved.targetPx).toBe(toPx(3.2))
    expect(r.resolved.targetGain).toBeGreaterThanOrEqual(toPx(1100))
    expect(runPreflight(input({ qtyMode: 'MAN', qty: 0, targetPct: null, targetGain: 1100 }), ctx()).resolved.targetPx).toBeNull()
  })
  it('turns dollars to make into the percent the engine keeps with the trade', () => {
    const pct = pctForGain(instrument('SPX'), toPx(2.1), 1000, 1100)
    expect(pct).toBeCloseTo(3.2 / 2.1 - 1, 6)
    expect(pctForGain(instrument('SPX'), toPx(2.1), 0, 1100)).toBeNull()
  })
  it('lists the checks in a fixed order so the first failure is the one named', () => {
    const names = runPreflight(input(), ctx()).checks.map((c) => c.name)
    expect(names).toEqual(['venue_ready', 'kill_switch', 'feed_fresh', 'quote_present', 'tick_grid', 'fat_finger', 'quantity', 'max_qty', 'capital', 'buying_power', 'max_positions', 'entry_limits'])
  })
})
