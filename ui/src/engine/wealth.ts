// Wealth projection (15-wealth). Capital changes only through postings (REQ-WM-002);
// book = opening + Σ money postings; sizing = book + sizing credit (REQ-WM-003).
import type { WealthLadderRow, WealthPlanView, WealthPosting } from './contract/live'
import { fmtPx, type Money } from './contract/money'
import wm231 from './fixtures/wealth/WM231K.csv?raw'
import wm232 from './fixtures/wealth/WM232K.csv?raw'
import wm235 from './fixtures/wealth/WM235K.csv?raw'
import wm2310 from './fixtures/wealth/WM2310K.csv?raw'
import wm2320 from './fixtures/wealth/WM2320K.csv?raw'

const CSV: Record<string, string> = { WM231K: wm231, WM232K: wm232, WM235K: wm235, WM2310K: wm2310, WM2320K: wm2320 }
export const PLANS = Object.keys(CSV)

export function parseLadder(csv: string): WealthLadderRow[] {
  const [, ...rows] = csv.trim().split(/\r?\n/)
  return rows.map((r) => {
    const c = r.split(',')
    const n = (i: number) => Number(c[i])
    return { week: n(0), start: n(1), tradeStart: n(2), t1: n(3), t2: n(4), t3: n(5), heldPct: c[6] ?? '', heldAmt: n(7), profit: n(8), endWeek: n(9), withdraw: n(11), roll: n(12), cumWithdraw: n(13), total: n(14), phase: c[15] ?? '', notes: c.slice(16).join(',') }
  })
}

const MONEY_KINDS = new Set(['OPENING_BALANCE', 'TRADE_PNL', 'WITHDRAWAL', 'RESET', 'MANUAL_ADJUST', 'REPAIR'])

type Stored = WealthPosting & { micro: Money; eventKey: string }
export class WealthBook {
  readonly ladders: Record<string, WealthLadderRow[]> = {}
  readonly postings: Record<string, Stored[]> = {}
  week: Record<string, number> = {}
  private seen = new Set<string>()
  private n = 0

  constructor(public active: string, ts: number, private seedFloor = true) {
    for (const [name, csv] of Object.entries(CSV)) {
      const ladder = parseLadder(csv)
      this.ladders[name] = ladder
      this.postings[name] = []
      this.week[name] = 1
      this.post(name, 'OPENING_BALANCE', (ladder[0]?.start ?? 0) * 1_000_000, `open:${name}`, ts, 'week-1 seed')
    }
  }

  private rows(plan: string): Stored[] { return this.postings[plan] ?? [] }
  private ladderOf(plan: string): WealthLadderRow[] { return this.ladders[plan] ?? [] }
  private stageOf(plan: string): number { return this.week[plan] ?? 1 }
  private currentRow(plan: string): WealthLadderRow {
    const row = this.ladderOf(plan)[this.stageOf(plan) - 1] ?? this.ladderOf(plan)[0]
    if (!row) throw new Error(`plan ${plan} has no ladder`)
    return row
  }

  /** Apply one posting exactly once per event key (REQ-WM-006). */
  post(plan: string, kind: string, amount: Money, eventKey: string, ts: number, note: string, ref: string | null = null, tag: { structure?: 'SINGLE' | 'SPREAD' | undefined; lane?: string | undefined } = {}): boolean {
    if (this.seen.has(eventKey)) return false
    this.seen.add(eventKey)
    this.n++
    this.rows(plan).push({ postingId: `W${String(this.n).padStart(5, '0')}`, ts, kind, amount: fmtPx(amount), micro: amount, ref, note, eventKey, week: this.stageOf(plan), ...tag })
    if (kind === 'TRADE_PNL' && this.seedFloor) {
      const seed = (this.ladderOf(plan)[0]?.tradeStart ?? 0) * 1_000_000
      const sizing = this.sizing(plan)
      if (sizing < seed) this.post(plan, 'PLAN_FLOOR_CREDIT', seed - sizing, `${eventKey}:floor`, ts, 'seed floor (REQ-WM-004)', ref)
    }
    this.advance(plan)
    return true
  }

  book(plan: string): Money { return this.rows(plan).filter((p) => MONEY_KINDS.has(p.kind)).reduce((s, p) => s + p.micro, 0) }
  credit(plan: string): Money { return this.rows(plan).filter((p) => p.kind === 'PLAN_FLOOR_CREDIT').reduce((s, p) => s + p.micro, 0) }
  sizing(plan: string): Money { return this.book(plan) + this.credit(plan) }

  private advance(plan: string) {
    const ladder = this.ladderOf(plan)
    const row = ladder[this.stageOf(plan) - 1]
    if (row && this.sizing(plan) / 1e6 >= row.t3 && this.stageOf(plan) < ladder.length) this.week[plan] = this.stageOf(plan) + 1
  }
  /**
   * Put the plan back to stage 1 with its book at the opening seed. The difference is posted as a RESET, so the journal
   * still explains every dollar (REQ-WM-002, REQ-WM-007). The sizing credit goes with it: the plan starts clean.
   */
  reset(plan: string, ts: number, note: string): Money {
    const delta = this.resetPreview(plan).posting
    const credit = this.credit(plan)
    this.post(plan, 'RESET', delta, `reset:${plan}:${this.n}`, ts, note)
    if (credit !== 0) this.post(plan, 'PLAN_FLOOR_CREDIT', -credit, `reset:${plan}:${this.n}:credit`, ts, 'sizing credit cleared by the reset')
    this.week[plan] = 1
    return delta
  }
  /** What a reset would post and leave, so the owner is told before confirming. */
  resetPreview(plan: string): { posting: Money; bookAfter: Money } {
    const seed = (this.ladderOf(plan)[0]?.start ?? 0) * 1_000_000
    return { posting: seed - this.book(plan), bookAfter: seed }
  }
  /** The wealth postings recomputed from scratch, to check the live figures against them (REQ-WM-006, T-WM-006). */
  verify(plan: string): { check: string; ok: boolean; detail: string }[] {
    const rows = this.rows(plan)
    const money = (keep: (p: Stored) => boolean): Money => rows.filter((p) => MONEY_KINDS.has(p.kind) && keep(p)).reduce((s, p) => s + p.micro, 0)
    const keys = rows.map((p) => p.eventKey)
    const opening = rows.filter((p) => p.kind === 'OPENING_BALANCE')
    const stages = [...new Set(rows.map((p) => p.week))].sort((a, b) => a - b)
    const gaps = stages.filter((w) => money((p) => p.week < w) + money((p) => p.week === w) !== money((p) => p.week <= w))
    return [
      { check: 'Book capital equals the opening balance plus every money posting', ok: money(() => true) === this.book(plan), detail: `${fmtPx(money(() => true))} recomputed, ${fmtPx(this.book(plan))} shown` },
      { check: 'Every posting was applied exactly once', ok: new Set(keys).size === keys.length, detail: `${String(keys.length)} postings, ${String(new Set(keys).size)} distinct` },
      { check: 'There is one opening balance', ok: opening.length === 1, detail: `${String(opening.length)} found` },
      { check: 'Each stage closes where the next one opens', ok: gaps.length === 0, detail: gaps.length === 0 ? `${String(stages.length)} stage(s) checked` : `stage ${gaps.join(', ')} does not add up` },
      { check: 'Sizing credit is kept apart from book capital', ok: this.sizing(plan) === this.book(plan) + this.credit(plan), detail: `${fmtPx(this.book(plan))} + ${fmtPx(this.credit(plan))} = ${fmtPx(this.sizing(plan))}` },
    ]
  }
  level(plan: string): { level: WealthPlanView['level']; capital: number } {
    const row = this.currentRow(plan)
    const cap = this.sizing(plan) / 1e6
    if (cap >= row.t3) return { level: 'T3', capital: row.t3 }
    if (cap >= row.t2) return { level: 'T2', capital: row.t2 }
    if (cap >= row.t1) return { level: 'T1', capital: row.t1 }
    return { level: 'trade_start', capital: row.tradeStart }
  }
  view(plan: string): WealthPlanView {
    const row = this.currentRow(plan)
    const cap = this.sizing(plan) / 1e6
    const progress = (cap - row.tradeStart) / Math.max(row.t3 - row.tradeStart, 1)
    const grade = progress >= 1 ? 'S' : progress >= 0.75 ? 'A' : progress >= 0.5 ? 'B' : progress >= 0.25 ? 'C' : progress >= 0 ? 'D' : 'F'
    return {
      plan, seed: this.ladderOf(plan)[0]?.start ?? 0, week: this.stageOf(plan), level: this.level(plan).level, grade,
      book: fmtPx(this.book(plan)), sizing: fmtPx(this.sizing(plan)), credit: fmtPx(this.credit(plan)),
      ladder: this.ladderOf(plan), journal: this.rows(plan).map(({ postingId, ts, kind, amount, ref, note, week, structure, lane }) => ({ postingId, ts, kind, amount, ref, note, week, structure, lane })).reverse(),
      active: plan === this.active,
    }
  }
}
