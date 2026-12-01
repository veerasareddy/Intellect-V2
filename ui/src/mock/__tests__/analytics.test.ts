import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Projection from '../analytics'
// The mock adapter builds its engine from the page address when it loads. Give it one, and stop its timers
// so the engine only moves when a test moves it.
let analyticsWire: typeof Projection.analyticsWire
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  const { engine } = await import('../adapter')
  for (let i = 0; i < 40; i++) engine.command('step', { ms: 60_000 })
  ;({ analyticsWire } = await import('../analytics'))
})
describe('analytics wire (REQ-UI-037, REQ-UI-038)', () => {
  it('counts only final and revised receipts, never a spread and never another book', () => {
    const paper = analyticsWire('all', 'PAPER')
    expect(paper.summary.trades).toBeGreaterThan(0)
    expect(paper.excluded_pending).toBeGreaterThanOrEqual(0)
    for (const book of ['PAPER', 'DRY'] as const) {
      const w = analyticsWire('all', book)
      expect(w.book).toBe(book)
      for (const row of w.strategies) expect(row.strategy).not.toMatch(/spread/i)
    }
  })
  it('makes the headline numbers the sum of the groups beneath them', () => {
    const w = analyticsWire('all', 'PAPER')
    expect(w.summary.wins + w.summary.losses + w.summary.flat).toBe(w.summary.trades)
    expect(w.equity.length).toBe(w.summary.trades)
    expect(w.equity[w.equity.length - 1]?.value ?? 0).toBeCloseTo(w.summary.net, 4)
    expect(w.strategies.reduce((s, x) => s + x.trades, 0)).toBe(w.summary.trades)
    expect(w.strategies.reduce((s, x) => s + x.net, 0)).toBeCloseTo(w.summary.net, 4)
    for (const mix of [w.results, w.exits, w.directions]) expect(mix.reduce((s, m) => s + m.count, 0)).toBe(w.summary.trades)
  })
  it('keeps the dry-run book apart from paper', () => {
    const paper = analyticsWire('all', 'PAPER'), dry = analyticsWire('all', 'DRY')
    expect(dry.summary.trades).toBeGreaterThan(0)
    expect(dry.summary.net).not.toBe(paper.summary.net)
  })
  it('narrows by range, and a narrower range never has more trades than a wider one', () => {
    const all = analyticsWire('all', 'PAPER').summary.trades
    expect(analyticsWire('30d', 'PAPER').summary.trades).toBeLessThanOrEqual(all)
    expect(analyticsWire('today', 'PAPER').summary.trades).toBeLessThanOrEqual(analyticsWire('7d', 'PAPER').summary.trades)
    expect(analyticsWire('nonsense', 'PAPER').range).toBe('all')
  })
  it('names the currency of every figure and the zone of the time windows, and counts trades in other currencies', () => {
    const w = analyticsWire('all', 'PAPER')
    expect(w.currency).toHaveLength(3)
    expect(typeof w.other_currency_trades).toBe('number')
    for (const z of w.windows) expect(z.zone).toMatch(/\//)
    expect(w.windows.reduce((s, z) => s + z.rows.reduce((t, r) => t + r.trades, 0), 0)).toBe(w.summary.trades)
  })
  it('groups blocked signals by reason code with shares that add to 100', () => {
    const b = analyticsWire('all', 'PAPER').blocked
    expect(b.reasons.reduce((s, r) => s + r.count, 0)).toBe(b.total)
    if (b.total > 0) expect(b.reasons.reduce((s, r) => s + r.share, 0)).toBeCloseTo(100, 6)
  })
  it('carries the wealth journey of the active plan, independent of the filters', () => {
    const a = analyticsWire('today', 'DRY').journey, b = analyticsWire('all', 'PAPER').journey
    expect(a.book).toBe(b.book)
    expect(a.marks.length).toBe(4)
  })
})
