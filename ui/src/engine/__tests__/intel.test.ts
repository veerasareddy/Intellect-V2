import { describe, expect, it } from 'vitest'
import { MockEngine } from '../engine'
import { intelFor, openInterest, signalOf, type Lean } from '../intel'
const e = new MockEngine({ scenario: 'DRY_RUN_PIPELINE' })
const spx = intelFor(e.market, 'SPX', { instruments: ['SPX'], minBars: 200 })
const need = <T>(v: T | null | undefined): T => { if (v === null || v === undefined) throw new Error('missing'); return v }
describe('open interest of the simulated chain', () => {
  it('is the same every time, thick near the money and thin far from it', () => {
    expect(openInterest('SPX', 5900, 'C', 5912)).toBe(openInterest('SPX', 5900, 'C', 5912))
    expect(openInterest('SPX', 5910, 'C', 5912)).toBeGreaterThan(openInterest('SPX', 6100, 'C', 5912))
    expect(openInterest('SPX', 6100, 'C', 5912)).toBeGreaterThanOrEqual(20)
  })
  it('puts a little more call interest above the spot and put interest below it', () => {
    let calls = 0
    let puts = 0
    for (let k = 5700; k <= 5900; k += 10) { calls += openInterest('SPX', k, 'C', 5912); puts += openInterest('SPX', k, 'P', 5912) }
    expect(puts).toBeGreaterThan(calls)
  })
})
describe('the signal at the top (11 §6b)', () => {
  const vote = (...l: (Lean | null)[]) => signalOf(l)
  it('leans up or down only when two more indicators lean that way than the other, and says how they split', () => {
    expect(vote('BULL', 'BULL', 'NEUTRAL', 'NEUTRAL')).toMatchObject({ verdict: 'BULL', used: 4, of: 4, up: 2, down: 0, flat: 2 })
    expect(vote('BEAR', 'BEAR', 'BEAR', 'BULL')).toMatchObject({ verdict: 'BEAR', up: 1, down: 3, flat: 0 })
    expect(vote('BULL', 'BEAR', 'NEUTRAL', 'NEUTRAL')).toMatchObject({ verdict: 'NEUTRAL', text: 'Mixed or balanced signals', up: 1, down: 1, flat: 2 })
    expect(vote('BULL', 'BULL', 'BULL', 'BEAR')).toMatchObject({ verdict: 'BULL' })
    expect(vote('BULL', 'BULL', 'BEAR', 'BEAR')).toMatchObject({ verdict: 'NEUTRAL', up: 2, down: 2, flat: 0 })
  })
  it('counts only the indicators that have a value, and says so when fewer than three do', () => {
    expect(vote('BULL', 'BULL', 'BULL', null)).toMatchObject({ verdict: 'BULL', used: 3, of: 4 })
    expect(vote('BULL', 'BULL', null, null)).toMatchObject({ verdict: 'NEUTRAL', used: 2, text: 'Not enough indicators to say' })
    expect(vote(null, null, null, null)).toMatchObject({ verdict: 'NEUTRAL', used: 0, up: 0, down: 0, flat: 0 })
  })
})
describe('the intelligence of one instrument (REQ-MD-010)', () => {
  it('has nothing for an instrument with no option chain', () => {
    expect(intelFor(e.market, 'VIX', { instruments: [], minBars: 200 })).toBeNull()
    expect(intelFor(e.market, 'NOPE', { instruments: [], minBars: 200 })).toBeNull()
  })
  it('names the instrument, the expiry, the spot and the instruments it can be switched to', () => {
    const s = need(spx)
    expect(s).toMatchObject({ symbol: 'SPX', dte: 0, multiplier: 100, instruments: ['SPX'] })
    expect(s.expiry).toBe('2026-11-12')
    expect(Number.isInteger(s.spot)).toBe(true)
  })
  it('works out the expected move as spot times the at-the-money IV over the square root of the time left in the year, around the spot', () => {
    const s = need(spx)
    const m = s.move
    expect(m.high - m.low).toBe(2 * m.amount)
    expect(m.low + m.amount).toBe(m.spot)
    expect(m.pct).toBeCloseTo(m.amount / s.spot, 8)
    const minutesLeft = (Date.UTC(2026, 10, 12, 21, 0) - Date.parse(s.generated_at)) / 60_000
    expect(m.pct).toBeCloseTo(s.iv.atm_iv * Math.sqrt(minutesLeft / (365 * 1440)), 5)
    expect(['BULL', 'BEAR', 'NEUTRAL']).toContain(m.lean)
  })
  it('says where the prior close stands in the range, or that it is outside it', () => {
    const m = need(spx).move
    if (m.prior_position === null) expect(m.prior_close < m.low || m.prior_close > m.high).toBe(true)
    else expect(m.prior_close).toBeCloseTo(m.low + m.prior_position * (m.high - m.low), -2)
  })
  it('takes ATM IV from the options nearest delta 0.50, and the rating from IV over realised volatility', () => {
    const iv = need(spx).iv
    expect(iv.atm_iv).toBeGreaterThan(0.05)
    expect(iv.atm_iv).toBeLessThan(2)
    expect(iv.iv_rv).toBeCloseTo(iv.atm_iv / need(iv.hv).value, 8)
  })
  it('splits the premium that traded between calls and puts, and the ratio is puts over calls', () => {
    const f = need(spx).flow
    expect(f.ratio).toBeCloseTo(f.put_premium / f.call_premium, 6)
    expect(f.call_pct).toBeCloseTo(f.call_premium / (f.call_premium + f.put_premium), 6)
  })
  it('finds the walls on the right sides of the spot, the strongest first', () => {
    const s = need(spx)
    const g = s.gamma
    expect(need(g.call_wall)).toBeGreaterThanOrEqual(s.spot - s.multiplier * 1e6)
    expect(need(g.put_wall)).toBeLessThanOrEqual(s.spot + s.multiplier * 1e6)
    expect(g.top_calls[0]?.share).toBe(1)
    expect(g.top_calls.every((t, i, a) => i === 0 || t.share <= (a[i - 1]?.share ?? 1))).toBe(true)
    expect(g.regime).toBe(g.net_gex_m < 0 ? 'SHORT' : 'LONG')
  })
  it('puts max pain on a listed strike and zones with strikes either side of the spot', () => {
    const s = need(spx)
    expect(need(s.zones.max_pain) % 1e6).toBe(0)
    expect(s.zones.resistance.every((z) => z.strike >= s.spot - s.multiplier * 1e6)).toBe(true)
    expect(s.zones.support.every((z) => z.strike <= s.spot + s.multiplier * 1e6)).toBe(true)
  })
  it('says what it cannot rate: IV rank needs more history than the simulator holds, and realised volatility names how many days it used', () => {
    const iv = need(spx).iv
    expect(iv.iv_rank).toBeNull()
    expect(iv.iv_rank_note).toContain('20 days')
    expect(need(iv.hv).days).toBeGreaterThanOrEqual(2)
  })
  it('averages the Moxy of the strikes between delta 0.10 and 0.70, calls and puts apart, with the state and the words that go with it', () => {
    const m = need(need(spx).moxy)
    for (const side of [m.calls, m.puts]) {
      expect(side.points.length).toBeGreaterThan(20)
      expect(side.points.every((p) => Date.parse(p.t) >= Date.UTC(2026, 10, 12, 14, 30))).toBe(true)
      expect(side.points.length).toBeLessThanOrEqual(120)
      expect(side.strikes).toBeGreaterThanOrEqual(4)
      expect(side.excluded).toBeGreaterThanOrEqual(0)
      expect(['BULL', 'BEAR']).toContain(side.mom)
      expect(side.headline.length).toBeGreaterThan(10)
    }
    expect(m.pressure.length).toBeGreaterThan(10)
  })
  it('reads only strikes with complete history: a higher minimum leaves more out, and too few leaves no aggregate', () => {
    const base = need(need(spx).moxy)
    const strict = intelFor(e.market, 'SPX', { instruments: [], minBars: 2000 })?.moxy
    expect(strict).toBeNull()
    expect(intelFor(e.market, 'SPX', { instruments: [], minBars: 100 })?.moxy?.calls.strikes ?? 0).toBeGreaterThanOrEqual(base.calls.strikes)
    expect(base.calls.excluded + base.puts.excluded).toBeGreaterThan(0)
  })
  it('is the same every time for the same market', () => {
    const again = intelFor(new MockEngine({ scenario: 'DRY_RUN_PIPELINE' }).market, 'SPX', { instruments: ['SPX'], minBars: 200 })
    expect(JSON.stringify(again)).toBe(JSON.stringify(spx))
  })
  it('has an answer for every traded instrument', () => {
    for (const sym of ['SPX', 'SPY', 'ES', 'NQ', 'QQQ', 'IWM']) expect(intelFor(e.market, sym, { instruments: [], minBars: 200 }), sym).not.toBeNull()
  })
})
