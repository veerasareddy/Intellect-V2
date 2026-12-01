import { describe, expect, it } from 'vitest'
import { toPx } from '../contract/money'
import { instrument } from '../fixtures/instruments'
import { breakevens, runSpreadPreflight, type LegQuote, type SpreadContext, type SpreadInput } from '../spreadPreflight'
const leg = (side: 'BUY' | 'SELL', right: 'C' | 'P', strike: number, bid: number, ask: number): LegQuote => ({ contract: `SPXW:SPX:20261112:${String(strike)}:${right}`, side, ratio: 1, right, strike: toPx(strike), bid: toPx(bid), ask: toPx(ask), mid: toPx((bid + ask) / 2) })
// The 14 §10 example: SPX 5-wide put credit spread, 1.20 credit at the mid.
const putCredit = [leg('SELL', 'P', 5850, 1.45, 1.55), leg('BUY', 'P', 5845, 0.25, 0.35)]
const ctx = (over: Partial<SpreadContext> = {}): SpreadContext => ({
  inst: instrument('SPX'), venueState: 'READY', combo: true, killSwitch: false, feedQuality: 'LIVE', entryRefusal: null, buyingPower: toPx(100_000), maxQty: 50, planKnown: true, takeProfitPct: 0.5, stopLossPct: 1, ...over,
})
const input = (over: Partial<SpreadInput> = {}): SpreadInput => ({ structure: 'CREDIT_SPREAD', legs: putCredit, width: toPx(5), priceMode: 'MID', customNet: null, qtyMode: 'AUTO', qty: 0, planCapital: 5000, amount: 0, ...over })
const result = (name: string, r: ReturnType<typeof runSpreadPreflight>): string | undefined => r.checks.find((c) => c.name === name)?.result
describe('spread pre-flight (REQ-UI-028, 14 §10)', () => {
  it('works the spec example out exactly: 1.20 credit, 5 wide, 5,000 plan capital → 13 units, 380 at risk each', () => {
    const r = runSpreadPreflight(input(), ctx())
    expect(r.resolved.net).toBe(toPx(1.2))
    expect(r.resolved.maxLossUnit).toBe(toPx(380))
    expect(r.resolved.qty).toBe(13)
    expect(r.resolved.maxLoss).toBe(toPx(4940))
    expect(r.resolved.maxProfit).toBe(toPx(1560))
    expect(r.canSubmit).toBe(true)
  })
  it('sizes down, never up: the risk never goes over the plan capital', () => {
    const r = runSpreadPreflight(input({ planCapital: 4999 }), ctx())
    expect(r.resolved.qty).toBe(13)
    expect(r.resolved.maxLoss).toBeLessThanOrEqual(toPx(4999))
    expect(runSpreadPreflight(input({ planCapital: 379 }), ctx()).blocked).toContain('quantity')
  })
  it('prices at the natural price (what the legs would really trade at), the mid, or the owner\'s own price on the grid', () => {
    expect(runSpreadPreflight(input({ priceMode: 'NATURAL' }), ctx()).resolved.net).toBe(toPx(1.1))
    expect(runSpreadPreflight(input({ priceMode: 'CUSTOM', customNet: toPx(1.27) }), ctx()).resolved.net).toBe(toPx(1.25))
    const r = runSpreadPreflight(input(), ctx())
    expect(r.resolved.natural).toBe(toPx(1.1))
    expect(r.resolved.mid).toBe(toPx(1.2))
  })
  it('works the exits out from the net: take profit at half the credit, stop at double it', () => {
    const r = runSpreadPreflight(input(), ctx())
    expect(r.resolved.takeProfitNet).toBe(toPx(0.6))
    expect(r.resolved.stopLossNet).toBe(toPx(2.4))
  })
  it('puts the break-even below the short put for a put credit spread, and above the short call for a call credit spread', () => {
    expect(runSpreadPreflight(input(), ctx()).resolved.breakevens).toEqual([toPx(5848.8)])
    const callLegs = [leg('SELL', 'C', 5950, 1.45, 1.55), leg('BUY', 'C', 5955, 0.25, 0.35)]
    expect(breakevens('CREDIT_SPREAD', callLegs, toPx(1.2))).toEqual([toPx(5951.2)])
  })
  it('treats a debit spread as the debit at risk and the rest of the width as profit', () => {
    const legs = [leg('BUY', 'C', 5950, 3.2, 3.4), leg('SELL', 'C', 5955, 1.2, 1.4)]
    const r = runSpreadPreflight(input({ structure: 'DEBIT_SPREAD', legs, qtyMode: 'MAN', qty: 2 }), ctx())
    expect(r.resolved.credit).toBe(false)
    expect(r.resolved.net).toBe(toPx(2))
    expect(r.resolved.maxLoss).toBe(toPx(400))
    expect(r.resolved.maxProfit).toBe(toPx(600))
    expect(r.resolved.breakevens).toEqual([toPx(5952)])
    expect(r.resolved.stopLossNet).toBe(0) // a 100% stop on a debit triggers only when the spread is worth nothing
    expect(runSpreadPreflight(input({ structure: 'DEBIT_SPREAD', legs, qtyMode: 'MAN', qty: 2 }), ctx({ stopLossPct: 0.5 })).resolved.stopLossNet).toBe(toPx(1))
  })
  it('gives an iron condor two break-evens and the wider side\'s width as its risk', () => {
    const legs = [...putCredit, leg('SELL', 'C', 5950, 1.45, 1.55), leg('BUY', 'C', 5955, 0.25, 0.35)]
    const r = runSpreadPreflight(input({ structure: 'IRON_CONDOR', legs, planCapital: 100_000 }), ctx())
    expect(r.resolved.net).toBe(toPx(2.4))
    expect(r.resolved.breakevens).toEqual([toPx(5847.6), toPx(5952.4)])
    expect(r.resolved.maxLossUnit).toBe(toPx(260))
  })
  it('has no maximum profit for a straddle: it is not capped', () => {
    const legs = [leg('BUY', 'C', 5950, 4, 4.2), leg('BUY', 'P', 5950, 3.8, 4)]
    const r = runSpreadPreflight(input({ structure: 'STRADDLE', legs, width: 0, qtyMode: 'MAN', qty: 1 }), ctx())
    expect(r.resolved.maxProfit).toBeNull()
    expect(r.resolved.breakevens).toEqual([toPx(5942), toPx(5958)])
  })
  it('refuses a venue that cannot send the combo natively, and says so before anything is sent (REQ-SPR-003)', () => {
    const r = runSpreadPreflight(input(), ctx({ combo: false }))
    expect(r.canSubmit).toBe(false)
    expect(r.blocked).toEqual(['combo_supported'])
  })
  it('blocks on a missing quote, a stale feed, a kill switch, a venue not ready and an unknown plan', () => {
    expect(runSpreadPreflight(input({ legs: [leg('SELL', 'P', 5850, 0, 1.55), leg('BUY', 'P', 5845, 0.25, 0.35)] }), ctx()).blocked).toContain('quotes_present')
    expect(runSpreadPreflight(input(), ctx({ feedQuality: 'STALE' })).blocked).toContain('feed_fresh')
    expect(runSpreadPreflight(input(), ctx({ killSwitch: true })).blocked).toContain('kill_switch')
    expect(runSpreadPreflight(input(), ctx({ venueState: 'DOWN' })).blocked).toContain('venue_ready')
    expect(runSpreadPreflight(input(), ctx({ planKnown: false })).blocked).toContain('wealth_plan')
  })
  it('refuses a credit above the width, and a net price of nothing', () => {
    expect(runSpreadPreflight(input({ priceMode: 'CUSTOM', customNet: toPx(5.5) }), ctx()).blocked).toContain('price')
    expect(runSpreadPreflight(input({ priceMode: 'CUSTOM', customNet: 0 }), ctx()).blocked).toContain('price')
  })
  it('warns, but does not block, when a typed quantity risks more than the plan capital', () => {
    const r = runSpreadPreflight(input({ qtyMode: 'MAN', qty: 20 }), ctx())
    expect(result('plan_capital', r)).toBe('WARN')
    expect(r.canSubmit).toBe(true)
    expect(runSpreadPreflight(input({ qtyMode: 'MAN', qty: 20 }), ctx({ buyingPower: toPx(1000) })).blocked).toContain('buying_power')
  })
  it('lists the checks in a fixed order', () => {
    expect(runSpreadPreflight(input(), ctx()).checks.map((c) => c.name)).toEqual(['venue_ready', 'kill_switch', 'combo_supported', 'feed_fresh', 'quotes_present', 'price', 'quantity', 'max_qty', 'wealth_plan', 'plan_capital', 'entry_limits', 'buying_power'])
  })
  it('sizes from the amount the owner is willing to lose, rounded down, whatever the wealth plan holds', () => {
    const r = runSpreadPreflight(input({ qtyMode: 'AMOUNT', amount: 1000, planCapital: 99 }), ctx())
    expect(r.resolved.qty).toBe(2) // 1,000 / 380 per spread, rounded down
    expect(r.resolved.maxLoss).toBe(toPx(760))
    expect(r.resolved.leftOver).toBe(toPx(240))
    expect(r.canSubmit).toBe(true)
  })
  it('blocks an amount that does not cover one spread, and says how much one spread can lose', () => {
    const r = runSpreadPreflight(input({ qtyMode: 'AMOUNT', amount: 300 }), ctx())
    expect(r.blocked).toContain('quantity')
    const q = r.checks.find((c) => c.name === 'quantity')
    expect(q?.values).toMatchObject({ mode: 'AMOUNT', budget: 300, loss_per_unit: '380.00' })
  })
  it('cuts a large amount down to the maximum quantity and says so', () => {
    const r = runSpreadPreflight(input({ qtyMode: 'AMOUNT', amount: 1_000_000 }), ctx({ maxQty: 50 }))
    expect(r.resolved.qty).toBe(50)
    expect(r.resolved.capped).toBe(true)
  })
  it('draws the result at expiry: flat at the most lost below the long strike, flat at the most made above the short strike', () => {
    const r = runSpreadPreflight(input({ qtyMode: 'MAN', qty: 13 }), ctx())
    const curve = r.resolved.payoff
    expect(curve.length).toBe(4)
    expect(curve[0]?.pnl).toBe(r.resolved.maxProfit === null ? 0 : -r.resolved.maxLoss)
    expect(curve[curve.length - 1]?.pnl).toBe(r.resolved.maxProfit)
  })
})
