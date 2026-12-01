import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Commands from '../wealthCommands'
import type * as Projection from '../wealth'
// The mock adapter builds its engine from the page address when it loads. Give it one, and stop its timers
// so the engine only moves when a test moves it.
let handleWealth: typeof Commands.handleWealth
let wealthWire: typeof Projection.wealthWire
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ handleWealth } = await import('../wealthCommands'))
  ;({ wealthWire } = await import('../wealth'))
})
const none = new URLSearchParams()
const call = (method: string, path: string, body?: Record<string, unknown>, query = none): { status?: number; body: Record<string, unknown> } => {
  const r = handleWealth(method, path, query, body)
  if (!r) throw new Error(`no route for ${method} ${path}`)
  return { ...(r.status === undefined ? {} : { status: r.status }), body: r.body as Record<string, unknown> }
}
const sum = (xs: readonly number[]): number => xs.reduce((a, b) => a + b, 0)
describe('wealth wire (REQ-WM-009, 15 §8)', () => {
  it('shows book capital, sizing credit, sizing capital and buying power as separate numbers', () => {
    const w = wealthWire(null)
    expect(w.capital.sizing_capital).toBeCloseTo(w.capital.book + w.capital.sizing_credit, 4)
    expect(w.capital.broker_buying_power.venue).toBeTruthy()
    expect(w.currency).toBe('USD')
  })
  it('balances every Plan Statement: opening + trade P&L + adjustments − withdrawals = closing', () => {
    const w = wealthWire(null)
    expect(w.statements.length).toBe(w.stage)
    for (const s of w.statements) {
      expect(s.opening_book + s.trade_pnl + s.adjustments - s.withdrawals).toBeCloseTo(s.closing_book, 4)
      expect(s.balances).toBe(true)
    }
  })
  it('chains the statements: each stage opens where the one before it closed', () => {
    const w = wealthWire(null)
    for (const [i, s] of w.statements.entries()) if (i > 0) expect(s.opening_book).toBeCloseTo(w.statements[i - 1]?.closing_book ?? NaN, 4)
  })
  it('claims no journey band: the band is plan data the owner has not approved (D-28)', () => {
    const w = wealthWire(null)
    expect(['AHEAD', 'ON_PLAN', 'BEHIND']).not.toContain(w.journey.state)
    if (w.journey.state === null) expect(w.journey.detail).toContain('D-28')
  })
  it('shows each ladder row exactly as the plan states it, with an actual only for stages reached', () => {
    const w = wealthWire(null)
    for (const row of w.ladder) {
      if (row.week > w.stage) expect(row.actual).toBeNull()
      else expect(row.actual).not.toBeNull()
      expect(row.milestones).toHaveLength(3)
    }
    expect(w.ladder.filter((r) => r.state === 'current')).toHaveLength(1)
  })
  it('lists every plan, with exactly one active', () => {
    const w = wealthWire(null)
    expect(w.plans.length).toBeGreaterThan(1)
    expect(w.plans.filter((p) => p.active)).toHaveLength(1)
    expect(wealthWire('NOPE').plan).toBe(w.plans.find((p) => p.active)?.plan)
  })
  it('makes the overall progress the stages done plus the fraction of the current one', () => {
    const w = wealthWire(null)
    expect(w.progress.overall_pct).toBeCloseTo(((w.stage - 1 + w.progress.pct / 100) / w.stages) * 100, 6)
    expect(w.progress.pct).toBeGreaterThanOrEqual(0)
    expect(w.progress.pct).toBeLessThanOrEqual(100)
  })
  it('grades the week by its share of target, and never calls a missing target a grade', () => {
    const w = wealthWire(null)
    expect(['S', 'A', 'B', 'C', 'D', 'F', '—']).toContain(w.week.grade)
    expect(w.week.remaining).toBeGreaterThanOrEqual(0)
  })
  it('tags each journal row as single-leg or spread when the engine knows', () => {
    for (const j of wealthWire(null).journal) expect([null, 'SINGLE', 'SPREAD']).toContain(j.structure)
  })
})
describe('wealth owner commands', () => {
  const plan = (): string => wealthWire(null).plan
  const book = (): number => wealthWire(null).capital.book
  it('refuses a withdrawal with no reason, and changes nothing', () => {
    const before = book()
    const r = call('POST', '/api/wealth/withdrawals', { plan: plan(), amount: '10', reason: 'x' })
    expect(r.status).toBe(400)
    expect(r.body.reason_code).toBe('REASON_REQUIRED')
    expect(book()).toBe(before)
  })
  it('refuses a withdrawal larger than the book, and a non-positive one', () => {
    expect(call('POST', '/api/wealth/withdrawals', { plan: plan(), amount: '99999999', reason: 'too much' }).body.reason_code).toBe('INSUFFICIENT_BOOK')
    expect(call('POST', '/api/wealth/withdrawals', { plan: plan(), amount: '-5', reason: 'negative one' }).body.reason_code).toBe('INVALID_AMOUNT')
    expect(call('POST', '/api/wealth/withdrawals', { plan: plan(), amount: '', reason: 'nothing here' }).body.reason_code).toBe('INVALID_AMOUNT')
    expect(call('POST', '/api/wealth/withdrawals', { plan: plan(), amount: 'abc', reason: 'not a number' }).body.reason_code).toBe('INVALID_AMOUNT')
  })
  it('accepts a withdrawal, takes it out of the book, and shows it in the journal and the statement', () => {
    const before = book()
    const r = call('POST', '/api/wealth/withdrawals', { plan: plan(), amount: '25', reason: 'monthly draw' })
    expect(r.status).toBe(202)
    const w = wealthWire(null)
    expect(w.capital.book).toBeCloseTo(before - 25, 4)
    expect(w.journal[0]?.kind).toBe('WITHDRAWAL')
    expect(w.journal[0]?.note).toBe('monthly draw')
    const s = w.statements[w.statements.length - 1]
    expect(s?.withdrawals).toBeGreaterThanOrEqual(25)
    expect(s?.balances).toBe(true)
  })
  it('accepts a signed adjustment and refuses an unknown kind', () => {
    const before = book()
    expect(call('POST', '/api/wealth/adjustments', { plan: plan(), kind: 'MANUAL_ADJUST', amount: '-10', reason: 'fee correction' }).status).toBe(202)
    expect(book()).toBeCloseTo(before - 10, 4)
    expect(call('POST', '/api/wealth/adjustments', { plan: plan(), kind: 'BONUS', amount: '10', reason: 'free money' }).body.reason_code).toBe('INVALID_KIND')
  })
  it('previews a reset, then posts exactly that, back to the seed', () => {
    const preview = call('GET', '/api/wealth/reset-preview', undefined, new URLSearchParams({ plan: plan() }))
    expect(preview.body.posting).toBeCloseTo(sum([Number(preview.body.book_after)]) - book(), 4)
    expect(call('POST', '/api/wealth/adjustments', { plan: plan(), kind: 'RESET', reason: 'start again' }).status).toBe(202)
    const w = wealthWire(null)
    expect(w.stage).toBe(1)
    expect(w.capital.book).toBeCloseTo(w.seed, 4)
    expect(w.capital.sizing_credit).toBe(0)
    expect(w.journey.state).toBeNull()
  })
  it('verifies the ledger with named checks, all passing on an untouched book', () => {
    const r = call('POST', '/api/wealth/verify', { plan: plan() })
    const checks = r.body.checks as { check: string; ok: boolean }[]
    expect(checks).toHaveLength(5)
    expect(checks.every((c) => c.ok)).toBe(true)
  })
  it('refuses an unknown plan', () => {
    expect(call('PUT', '/api/wealth/active-plan', { plan: 'NOPE' }).status).toBe(404)
    expect(call('GET', '/api/wealth/reset-preview', undefined, new URLSearchParams({ plan: 'NOPE' })).status).toBe(404)
  })
  it('switches the active plan', () => {
    const other = wealthWire(null).plans.find((p) => !p.active)?.plan ?? ''
    expect(call('PUT', '/api/wealth/active-plan', { plan: other }).status).toBe(202)
    expect(wealthWire(null).plan).toBe(other)
  })
})
describe('wealth journey state', () => {
  it('names FLOOR_ENGAGED only while book capital is below the seed, and keeps credit out of the book', async () => {
    const { engine } = await import('../adapter')
    const plan = wealthWire(null).plans.find((p) => !p.active)?.plan ?? ''
    engine.wealth.post(plan, 'TRADE_PNL', -1_000_000_000, 'test-loss', 1, 'test loss')
    const w = wealthWire(plan)
    expect(w.journey.state).toBe('FLOOR_ENGAGED')
    expect(w.capital.sizing_credit).toBeGreaterThan(0)
    expect(w.capital.sizing_capital).toBeCloseTo(w.capital.book + w.capital.sizing_credit, 4)
    expect(w.capital.book).toBeLessThan(w.seed)
    for (const s of w.statements) expect(s.balances).toBe(true)
  })
})
