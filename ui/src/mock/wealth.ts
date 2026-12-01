// Wire shape (snake_case, 19-api.md /v1/wealth/*) of the Wealth page: the plan's ladder with plan against actual, the
// Plan Statement per stage, capital shown as three separate numbers (REQ-WM-009), the journal, the deviations and the
// journey state. Stand-in for the Rust projector.
import { VENUE_LABEL } from '@engine/contract/instrument'
import { engine, iso, ref } from './adapter'
import { actual, milestones, phases, planSummary, stageProgress, statement, weekGrade } from './wealthParts'
import { deviationsFor } from './wealthDeviations'
const MICRO = 1_000_000
const CURRENCY = 'USD'
const n = (dec: string): number => Number(dec)
/** Derived from postings alone (15 §8.4). The on-plan band is plan data the owner has not approved (D-28), so without one the page says so. */
interface JourneyInput { week: number; stages: number; sizing: number; t3: number; credit: number; floorEngaged: boolean; verified: boolean }
function journeyOf({ week, stages, sizing, t3, credit, floorEngaged, verified }: JourneyInput) {
  if (!verified) return { state: 'RECONCILING', detail: 'A ledger check failed. Entries on this plan stay paused until it is explained.' }
  if (week >= stages && sizing >= t3) return { state: 'COMPLETE', detail: 'The final stage is complete. This is arithmetic completion, not a promise of profit.' }
  if (floorEngaged) return { state: 'FLOOR_ENGAGED', detail: 'Losses took book capital below the plan seed, and sizing credit is holding sizing at the floor. The credit is not buying power and not money.' }
  const earlier = credit > 0 ? ' Sizing credit added after earlier losses is still part of sizing capital. It is not money.' : ''
  return { state: null, detail: `AHEAD, ON_PLAN and BEHIND need the plan's band for stage ${String(week)}. The band is plan data the owner has not approved yet (decision D-28), so no state is claimed.${earlier}` }
}
function plansList() {
  return Object.keys(engine.wealth.ladders).map((name) => {
    const v = engine.wealth.view(name)
    return { plan: name, seed: v.seed, active: v.active, stage: v.week, sizing_capital: n(v.sizing) }
  })
}
function brokerBuyingPower() {
  const account = engine.venuesView().find((v) => v.venue === 'ibkr')?.accounts[0]
  return { venue: VENUE_LABEL.ibkr, amount: account ? n(account.buyingPower) : null }
}
function ladderWire(plan: string, week: number, capital: number) {
  const view = engine.wealth.view(plan)
  const rows = engine.wealth.postings[plan] ?? []
  return view.ladder.map((r) => ({
    week: r.week, start: r.start, trade_start: r.tradeStart, t1: r.t1, t2: r.t2, t3: r.t3, held_pct: r.heldPct, held_amt: r.heldAmt, profit: r.profit, end_week: r.endWeek,
    withdraw: r.withdraw, roll: r.roll, cum_withdraw: r.cumWithdraw, total: r.total, phase: r.phase, notes: r.notes,
    state: r.week < week ? 'done' : r.week === week ? 'current' : 'upcoming', milestones: milestones(r, week, capital), actual: actual(rows, r, week),
  }))
}
export function wealthWire(requested: string | null) {
  const plan = requested !== null && engine.wealth.ladders[requested] ? requested : engine.wealth.active
  const view = engine.wealth.view(plan)
  const ladder = view.ladder
  const row = ladder[view.week - 1] ?? ladder[0]
  const next = ladder[view.week]
  const rows = engine.wealth.postings[plan] ?? []
  if (!row) throw new Error(`plan ${plan} has no ladder`)
  const sizing = n(view.sizing), book = n(view.book), credit = n(view.credit)
  const progress = stageProgress(row, next, sizing)
  const current = statement(rows, view.week, 0)
  const grade = weekGrade(current.trade_pnl, row.profit)
  const verified = engine.wealth.verify(plan).every((c) => c.ok)
  const stages = ladder.length
  return {
    generated_at: iso(), environment: engine.modeView().environment, currency: CURRENCY,
    plans: plansList(), plan, seed: view.seed, stage: view.week, stages, level: progress.ladder,
    capital: { book, sizing_credit: credit, sizing_capital: sizing, broker_buying_power: brokerBuyingPower() },
    progress: { ...progress, overall_pct: ((view.week - 1 + progress.pct / 100) / stages) * 100, phase: row.phase },
    week: { pnl: current.trade_pnl, trades: new Set(rows.filter((p) => p.week === view.week && p.kind === 'TRADE_PNL').map((p) => p.ref)).size, target: row.profit, grade: grade.letter, label: grade.label, pct: grade.pct, remaining: Math.max(0, row.profit - current.trade_pnl) },
    journey: journeyOf({ week: view.week, stages, sizing, t3: row.t3, credit, floorEngaged: book < (ladder[0]?.tradeStart ?? 0), verified }),
    ladder: ladderWire(plan, view.week, sizing),
    statements: Array.from({ length: view.week }, (_, i) => statement(rows, i + 1, 0)),
    phases: phases(ladder), summary: planSummary(ladder, view.seed, view.week),
    journal: view.journal.map((p) => ({ posting_id: p.postingId, ts: iso(p.ts), kind: p.kind, amount: n(p.amount), ref: p.ref, trade_id: p.ref ? ref(p.ref) : null, note: p.note, stage: p.week, structure: p.structure ?? null, lane: p.lane ?? null })),
    deviations: deviationsFor(plan),
  }
}
export function resetPreviewWire(plan: string) {
  const p = engine.wealth.resetPreview(plan)
  return { plan, posting: p.posting / MICRO, book_after: p.bookAfter / MICRO, stage_after: 1, currency: CURRENCY }
}
