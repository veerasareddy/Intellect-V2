import { describe, expect, it } from 'vitest'
import { toPx } from '../contract/money'
import { MockEngine } from '../engine'
import { WealthBook } from '../wealth'
const PLAN = 'WM235K'
const book = (): WealthBook => new WealthBook(PLAN, 0)
describe('wealth postings (REQ-WM-002, 003, 006)', () => {
  it('opens each plan with one opening balance equal to its seed, tagged stage 1', () => {
    const w = book()
    const opening = w.postings[PLAN]?.filter((p) => p.kind === 'OPENING_BALANCE') ?? []
    expect(opening).toHaveLength(1)
    expect(w.book(PLAN)).toBe(toPx(5000))
    expect(opening[0]?.week).toBe(1)
  })
  it('applies a posting once however many times it arrives', () => {
    const w = book()
    expect(w.post(PLAN, 'TRADE_PNL', toPx(100), 'e1', 1, 'a')).toBe(true)
    expect(w.post(PLAN, 'TRADE_PNL', toPx(100), 'e1', 2, 'a again')).toBe(false)
    expect(w.book(PLAN)).toBe(toPx(5100))
  })
  it('keeps sizing credit out of book capital: sizing is book plus credit', () => {
    const w = book()
    w.post(PLAN, 'TRADE_PNL', toPx(-2000), 'loss', 1, 'big loss')
    expect(w.book(PLAN)).toBe(toPx(3000))
    expect(w.credit(PLAN)).toBeGreaterThan(0)
    expect(w.sizing(PLAN)).toBe(w.book(PLAN) + w.credit(PLAN))
  })
  it('tags each posting with the stage the plan was on, and moves on after the stage is completed', () => {
    const w = book()
    const t3 = w.ladders[PLAN]?.[0]?.t3 ?? 0
    w.post(PLAN, 'TRADE_PNL', toPx(t3 - 5000 + 1), 'win', 1, 'reaches T3')
    w.post(PLAN, 'TRADE_PNL', toPx(10), 'next', 2, 'in the next stage')
    const rows = w.postings[PLAN] ?? []
    expect(rows.find((p) => p.eventKey === 'win')?.week).toBe(1)
    expect(rows.find((p) => p.eventKey === 'next')?.week).toBe(2)
  })
})
describe('wealth verification', () => {
  it('passes on honest postings, and lists five named checks', () => {
    const w = book()
    w.post(PLAN, 'TRADE_PNL', toPx(250), 'a', 1, 'x')
    const checks = w.verify(PLAN)
    expect(checks).toHaveLength(5)
    expect(checks.every((c) => c.ok)).toBe(true)
  })
  it('fails when a posting is applied twice, so the check cannot pass by default', () => {
    const w = book()
    w.post(PLAN, 'TRADE_PNL', toPx(250), 'a', 1, 'x')
    const rows = w.postings[PLAN] ?? []
    const copy = rows.find((p) => p.eventKey === 'a')
    if (copy) rows.push({ ...copy })
    const failed = w.verify(PLAN).filter((c) => !c.ok)
    expect(failed.map((c) => c.check)).toContain('Every posting was applied exactly once')
  })
  it('fails when there are two opening balances', () => {
    const w = book()
    const opening = w.postings[PLAN]?.[0]
    if (opening) w.postings[PLAN]?.push({ ...opening, eventKey: 'second' })
    expect(w.verify(PLAN).find((c) => c.check === 'There is one opening balance')?.ok).toBe(false)
  })
})
describe('wealth reset', () => {
  it('posts the difference back to the seed, returns to stage 1, and says what it will do first', () => {
    const w = book()
    w.post(PLAN, 'TRADE_PNL', toPx(1500), 'win', 1, 'x')
    expect(w.resetPreview(PLAN)).toEqual({ posting: toPx(-1500), bookAfter: toPx(5000) })
    w.reset(PLAN, 5, 'start the plan again')
    expect(w.book(PLAN)).toBe(toPx(5000))
    expect(w.week[PLAN]).toBe(1)
    expect(w.postings[PLAN]?.some((p) => p.kind === 'RESET')).toBe(true)
  })
  it('clears the sizing credit with a journaled posting, so sizing starts again at the seed', () => {
    const w = book()
    w.post(PLAN, 'TRADE_PNL', toPx(-1000), 'loss', 1, 'x')
    expect(w.credit(PLAN)).toBeGreaterThan(0)
    w.reset(PLAN, 5, 'start the plan again')
    expect(w.credit(PLAN)).toBe(0)
    expect(w.sizing(PLAN)).toBe(toPx(5000))
    expect(w.postings[PLAN]?.filter((p) => p.kind === 'PLAN_FLOOR_CREDIT').length).toBeGreaterThan(1)
    expect(w.verify(PLAN).every((c) => c.ok)).toBe(true)
  })
})
describe('wealth owner commands (REQ-WM-007)', () => {
  const engine = new MockEngine({ scenario: 'NORMAL_SESSION', source: 'mock' })
  const run = (name: string, body: Record<string, unknown>) => engine.command(name, { plan: PLAN, ...body })
  it('refuses any change without a reason of at least five characters', () => {
    expect(run('wealth_withdraw', { amount: '100' })).toMatchObject({ ok: false, reason_code: 'REASON_REQUIRED' })
    expect(run('wealth_withdraw', { amount: '100', reason: 'abc' })).toMatchObject({ ok: false, reason_code: 'REASON_REQUIRED' })
    expect(run('wealth_adjust', { kind: 'MANUAL_ADJUST', amount: '50' })).toMatchObject({ ok: false, reason_code: 'REASON_REQUIRED' })
  })
  it('refuses a zero, a negative withdrawal and an unknown kind or plan, each with its own code', () => {
    expect(run('wealth_withdraw', { amount: '0', reason: 'testing zero' })).toMatchObject({ ok: false, reason_code: 'INVALID_AMOUNT' })
    expect(run('wealth_withdraw', { amount: '-5', reason: 'testing negative' })).toMatchObject({ ok: false, reason_code: 'INVALID_AMOUNT' })
    expect(run('wealth_adjust', { kind: 'NOPE', amount: '5', reason: 'testing kind' })).toMatchObject({ ok: false, reason_code: 'INVALID_KIND' })
    expect(engine.command('wealth_withdraw', { plan: 'WM_NONE', amount: '5', reason: 'testing plan' })).toMatchObject({ ok: false, reason_code: 'PLAN_NOT_FOUND' })
  })
  it('refuses a withdrawal larger than the book, and leaves the book unchanged', () => {
    const before = engine.wealth.book(PLAN)
    expect(run('wealth_withdraw', { amount: '999999', reason: 'more than there is' })).toMatchObject({ ok: false, reason_code: 'INSUFFICIENT_BOOK' })
    expect(engine.wealth.book(PLAN)).toBe(before)
  })
  it('records a withdrawal as a negative posting with its reason, and an adjustment with its sign', () => {
    const before = engine.wealth.book(PLAN)
    expect(run('wealth_withdraw', { amount: '200', reason: 'owner draw for tax' }).ok).toBe(true)
    expect(run('wealth_adjust', { kind: 'MANUAL_ADJUST', amount: '-30', reason: 'fee correction by hand' }).ok).toBe(true)
    expect(engine.wealth.book(PLAN)).toBe(before - toPx(200) - toPx(30))
    const last = engine.wealth.postings[PLAN]?.slice(-2) ?? []
    expect(last.map((p) => p.kind)).toEqual(['WITHDRAWAL', 'MANUAL_ADJUST'])
    expect(last.map((p) => p.note)).toEqual(['owner draw for tax', 'fee correction by hand'])
  })
  it('lets a reset through with a reason, and refuses it without one', () => {
    expect(run('wealth_adjust', { kind: 'RESET' })).toMatchObject({ ok: false, reason_code: 'REASON_REQUIRED' })
    expect(run('wealth_adjust', { kind: 'RESET', reason: 'restart the plan' }).ok).toBe(true)
    expect(engine.wealth.book(PLAN)).toBe(toPx(5000))
  })
  it('verifies a plan through the same command the page uses', () => {
    const reply = run('wealth_verify', {})
    expect(reply.ok && Array.isArray(reply.data?.checks)).toBe(true)
  })
})
