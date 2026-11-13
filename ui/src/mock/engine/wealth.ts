// Wealth projection (15-wealth). Capital changes only through postings (REQ-WM-002);
// book = opening + Σ money postings; sizing = book + sizing credit (REQ-WM-003).
import type { WealthLadderRow, WealthPlanView, WealthPosting } from '../../contract/live'
import { fmtPx, type Money } from '../../contract/money'
import wm231 from '../fixtures/wealth/WM231K.csv?raw'
import wm232 from '../fixtures/wealth/WM232K.csv?raw'
import wm235 from '../fixtures/wealth/WM235K.csv?raw'
import wm2310 from '../fixtures/wealth/WM2310K.csv?raw'
import wm2320 from '../fixtures/wealth/WM2320K.csv?raw'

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

export class WealthBook {
  readonly ladders: Record<string, WealthLadderRow[]> = {}
  readonly postings: Record<string, (WealthPosting & { micro: Money; eventKey: string })[]> = {}
  week: Record<string, number> = {}
  private seen = new Set<string>()
  private n = 0

  constructor(public active: string, ts: number, private seedFloor = true) {
    for (const p of PLANS) {
      this.ladders[p] = parseLadder(CSV[p]!)
      this.postings[p] = []
      this.week[p] = 1
      this.post(p, 'OPENING_BALANCE', this.ladders[p]![0]!.start * 1_000_000, `open:${p}`, ts, 'week-1 seed')
    }
  }

  /** Apply one posting exactly once per event key (REQ-WM-006). */
  post(plan: string, kind: string, amount: Money, eventKey: string, ts: number, note: string, ref: string | null = null, tag: { structure?: 'SINGLE' | 'SPREAD'; lane?: string } = {}): boolean {
    if (this.seen.has(eventKey)) return false
    this.seen.add(eventKey)
    this.n++
    this.postings[plan]!.push({ postingId: `W${String(this.n).padStart(5, '0')}`, ts, kind, amount: fmtPx(amount), micro: amount, ref, note, eventKey, ...tag })
    if (kind === 'TRADE_PNL' && this.seedFloor) {
      const seed = this.ladders[plan]![0]!.tradeStart * 1_000_000
      const sizing = this.sizing(plan)
      if (sizing < seed) this.post(plan, 'PLAN_FLOOR_CREDIT', seed - sizing, `${eventKey}:floor`, ts, 'seed floor (REQ-WM-004)', ref)
    }
    this.advance(plan)
    return true
  }

  book(plan: string): Money { return this.postings[plan]!.filter((p) => MONEY_KINDS.has(p.kind)).reduce((s, p) => s + p.micro, 0) }
  credit(plan: string): Money { return this.postings[plan]!.filter((p) => p.kind === 'PLAN_FLOOR_CREDIT').reduce((s, p) => s + p.micro, 0) }
  sizing(plan: string): Money { return this.book(plan) + this.credit(plan) }

  private advance(plan: string) {
    const ladder = this.ladders[plan]!
    const row = ladder[this.week[plan]! - 1]
    if (row && this.sizing(plan) / 1e6 >= row.t3 && this.week[plan]! < ladder.length) this.week[plan]!++
  }

  level(plan: string): { level: WealthPlanView['level']; capital: number } {
    const row = this.ladders[plan]![this.week[plan]! - 1]!
    const cap = this.sizing(plan) / 1e6
    if (cap >= row.t3) return { level: 'T3', capital: row.t3 }
    if (cap >= row.t2) return { level: 'T2', capital: row.t2 }
    if (cap >= row.t1) return { level: 'T1', capital: row.t1 }
    return { level: 'trade_start', capital: row.tradeStart }
  }

  view(plan: string): WealthPlanView {
    const row = this.ladders[plan]![this.week[plan]! - 1]!
    const cap = this.sizing(plan) / 1e6
    const progress = (cap - row.tradeStart) / Math.max(row.t3 - row.tradeStart, 1)
    const grade = progress >= 1 ? 'S' : progress >= 0.75 ? 'A' : progress >= 0.5 ? 'B' : progress >= 0.25 ? 'C' : progress >= 0 ? 'D' : 'F'
    return {
      plan, seed: this.ladders[plan]![0]!.start, week: this.week[plan]!, level: this.level(plan).level, grade,
      book: fmtPx(this.book(plan)), sizing: fmtPx(this.sizing(plan)), credit: fmtPx(this.credit(plan)),
      ladder: this.ladders[plan]!, journal: this.postings[plan]!.map(({ postingId, ts, kind, amount, ref, note, structure, lane }) => ({ postingId, ts, kind, amount, ref, note, structure, lane })).reverse(),
      active: plan === this.active,
    }
  }
}
