// The pieces of the Wealth page's projection. Everything worked out here is either arithmetic the spec fully defines
// (15 §8.1: the Plan Statement identity; V1's week grade) or a plain summary of the plan's own rows. How a week
// advances, and what is held, withdrawn or rolled, are plan data the owner has not approved (D-28), and are never
// computed here: the ladder rows are shown exactly as the plan states them.
import type { WealthLadderRow } from '@engine/contract/live'
import type { WealthBook } from '@engine/wealth'
type Posting = WealthBook['postings'][string][number]
const MICRO = 1_000_000
const MONEY = new Set(['OPENING_BALANCE', 'TRADE_PNL', 'WITHDRAWAL', 'RESET', 'MANUAL_ADJUST', 'REPAIR'])
const ADJUSTMENTS = new Set(['RESET', 'MANUAL_ADJUST', 'REPAIR'])
const sum = (rows: readonly Posting[], pick: (p: Posting) => boolean): number => rows.filter(pick).reduce((s, p) => s + p.micro, 0)
const dollars = (micro: number): number => micro / MICRO

/** V1's week grade: the week's P&L as a share of its target. */
export function weekGrade(pnl: number, target: number): { letter: string; label: string; pct: number } {
  if (target <= 0) return { letter: '—', label: 'No target', pct: 0 }
  const pct = (pnl / target) * 100
  const band = pct >= 120 ? ['S', 'Elite'] : pct >= 100 ? ['A', 'On Track'] : pct >= 70 ? ['B', 'Close'] : pct >= 50 ? ['C', 'Mid'] : pct >= 30 ? ['D', 'Behind'] : ['F', 'Early']
  return { letter: band[0] ?? '—', label: band[1] ?? '', pct }
}

/** Where the plan's sizing capital sits on this stage's ladder, and what the next target is. */
export function stageProgress(row: WealthLadderRow, next: WealthLadderRow | undefined, capital: number) {
  const shown = Math.max(capital, row.tradeStart)
  const pct = row.t3 > row.tradeStart ? Math.min(100, Math.max(0, ((shown - row.tradeStart) / (row.t3 - row.tradeStart)) * 100)) : 0
  const ladder = shown >= row.t3 ? 'T3' : shown >= row.t2 ? 'T2' : shown >= row.t1 ? 'T1' : 'Start'
  const target = shown < row.t1 ? { label: 'T1', value: row.t1 } : shown < row.t2 ? { label: 'T2', value: row.t2 } : shown < row.t3 ? { label: 'T3', value: row.t3 } : next ? { label: `S${String(next.week)} Start`, value: next.tradeStart } : { label: 'T3', value: row.t3 }
  return { capital: shown, floored: capital < row.tradeStart, pct, ladder, next_target: target, remaining: Math.max(0, target.value - shown) }
}

type State = 'done' | 'current' | 'upcoming'
/** The three milestone glyphs of a ladder row: earlier stages are done, later ones upcoming, the current one by capital. */
export function milestones(row: WealthLadderRow, currentWeek: number, capital: number): [State, State, State] {
  if (row.week < currentWeek) return ['done', 'done', 'done']
  if (row.week > currentWeek) return ['upcoming', 'upcoming', 'upcoming']
  const shown = Math.max(capital, row.tradeStart)
  if (shown >= row.t3) return ['done', 'done', 'done']
  if (shown >= row.t2) return ['done', 'done', 'current']
  return shown >= row.t1 ? ['done', 'current', 'upcoming'] : ['current', 'upcoming', 'upcoming']
}

/** The Plan Statement of one stage: opening + trade P&L + adjustments − withdrawals = closing, with sizing credit apart (15 §8.1). */
export function statement(rows: readonly Posting[], stage: number, provisional: number) {
  const mine = rows.filter((p) => p.week === stage)
  const opening = sum(rows, (p) => p.week < stage && MONEY.has(p.kind)) + sum(mine, (p) => p.kind === 'OPENING_BALANCE')
  const trade = sum(mine, (p) => p.kind === 'TRADE_PNL')
  const adjust = sum(mine, (p) => ADJUSTMENTS.has(p.kind))
  const withdrawn = -sum(mine, (p) => p.kind === 'WITHDRAWAL')
  const closing = sum(rows, (p) => p.week <= stage && MONEY.has(p.kind))
  return {
    stage, opening_book: dollars(opening), trade_pnl: dollars(trade), adjustments: dollars(adjust), withdrawals: dollars(withdrawn), closing_book: dollars(closing),
    sizing_credit: dollars(sum(mine, (p) => p.kind === 'PLAN_FLOOR_CREDIT')), balances: opening + trade + adjust - withdrawn === closing, postings: mine.length, pending_trades: provisional,
  }
}

/** Plan against actual for a stage: only the figures the postings can prove. A stage not reached has no actual. */
export function actual(rows: readonly Posting[], row: WealthLadderRow, currentWeek: number) {
  if (row.week > currentWeek) return null
  const s = statement(rows, row.week, 0)
  const open = row.week === currentWeek
  return {
    in_progress: open, start: s.opening_book, profit: s.trade_pnl, withdrawn: s.withdrawals, end: s.closing_book,
    variance: { profit: s.trade_pnl - row.profit, start: s.opening_book - row.start },
  }
}

/** The plan's phases, each as the plan data states them: stage count, first start, last end, profit. */
export function phases(ladder: readonly WealthLadderRow[]) {
  const names = [...new Set(ladder.map((r) => r.phase))]
  return names.map((phase) => {
    const rows = ladder.filter((r) => r.phase === phase)
    return { phase, stages: rows.length, start: rows[0]?.start ?? 0, end: rows[rows.length - 1]?.endWeek ?? 0, profit: rows.reduce((s, r) => s + r.profit, 0), first_stage: rows[0]?.week ?? 0, last_stage: rows[rows.length - 1]?.week ?? 0 }
  })
}

/** A summary of the plan's own rows. Nothing here predicts anything: it only adds up what the plan says. */
export function planSummary(ladder: readonly WealthLadderRow[], seed: number, week: number) {
  const last = ladder[ladder.length - 1]
  return {
    stages: ladder.length, stages_done: week - 1, growth_multiple: last && seed > 0 ? last.total / seed : null, total_profit: ladder.reduce((s, r) => s + r.profit, 0),
    total_withdrawn: last?.cumWithdraw ?? 0, final_total: last?.total ?? 0,
  }
}
export { MONEY }
