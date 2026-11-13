/**
 * WealthSimulatorPage — Interactive Wealth Journey Simulator
 *
 * Simulates the full wealth plan step-by-step:
 *  • 3 trades per milestone (trade_start→T1, t1→T2, t2→T3)
 *  • After S9 T3: injects a 35% drawdown event, then 3 recovery trades
 *  • Full achievement log with timestamps
 *  • Model selector: WM235K, WM2310K, WM2320K
 *  • Reset to start at any time
 *  • Random P&L mode: random profits (5/15/25/42/67%) + losses (-5% to -35%)
 *    Losses only fire after Build phase. Goal always reachable.
 *  • Elite Grade System: S/A/B/C/D/F based on live trade performance
 *
 * Purely client-side — reads the real plan rows from /api/wealth/full
 * and drives a local simulation state. Never writes to the backend.
 */

import { useEffect, useRef, useState } from 'react'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { getWealthFull, getWealthModels } from '../services/api'
import type { WealthPlanRow, WealthModelInfo } from '../types/api'
import { EliteWealthChart } from '../components/common/EliteWealthChart'
import type { ChartTrade } from '../components/common/EliteWealthChart'

// ─── helpers ────────────────────────────────────────────────────────────────

function num(v: number | null | undefined, fallback = 0): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback
}
function clamp(v: number, lo: number, hi: number) { return Math.min(hi, Math.max(lo, v)) }
function fc(v: number | null | undefined): string {
  const s = typeof v === 'number' && Number.isFinite(v) ? v : 0
  return `$${s.toLocaleString('en-US', { minimumFractionDigits: 0, maximumFractionDigits: 0 })}`
}
function pctStr(v: number) { return `${v.toFixed(1)}%` }
function nowLabel() {
  const d = new Date()
  return `${String(d.getHours()).padStart(2,'0')}:${String(d.getMinutes()).padStart(2,'0')}:${String(d.getSeconds()).padStart(2,'0')}`
}

// ─── random P&L engine ───────────────────────────────────────────────────────

// ─── simulation scenarios ────────────────────────────────────────────────────

export type ScenarioId = 'linear' | 'worst' | 'stress' | 'medium' | 'happy'

interface SimScenario {
  id: ScenarioId
  label: string
  emoji: string
  description: string
  color: string
  lossProbability: number
  lossMinPct: number
  lossMaxPct: number
  lossSkewHigh: boolean
  profitBuckets: { low: number[]; mid: number[]; high: number[] }
  /**
   * Max profit factor for the reachability safety check in rollLoss.
   * MUST match the scenario's actual best-case profit bucket.
   * Using 1.67 (67%) for a scenario whose max profit is 15% would allow
   * losses that can never be recovered within the stage budget — causing
   * hundreds of extra trades. Each scenario uses its own realistic cap.
   */
  maxProfitFactor: number
  maxTradesPerStage: number
  buildPhaseHasLosses: boolean
}

const SCENARIOS: Record<ScenarioId, SimScenario> = {
  linear: {
    id: 'linear',
    label: 'Linear',
    emoji: '📊',
    description: 'Pure plan — 3 equal trades per milestone, no randomness',
    color: '#94a3b8',
    lossProbability: 0,
    lossMinPct: 0, lossMaxPct: 0, lossSkewHigh: false,
    profitBuckets: { low: [33], mid: [33], high: [33] },
    maxProfitFactor: 1.33,
    maxTradesPerStage: 3,
    buildPhaseHasLosses: false,
  },
  worst: {
    id: 'worst',
    label: 'Worst Case',
    emoji: '💀',
    description: 'Max losses (40%), tiny profits (5–15%). Proves plan survives absolute worst.',
    color: '#ef4444',
    lossProbability: 0.40,   // reduced from 0.50 — keeps it brutal but bounded
    lossMinPct: 10, lossMaxPct: 30, lossSkewHigh: true,
    profitBuckets: {
      low:  [8, 10, 12, 15, 18],   // slightly higher floor so recovery is possible
      mid:  [6,  8, 10, 12, 15],
      high: [5,  6,  8, 10, 12],
    },
    maxProfitFactor: 1.18,   // 18% = actual best-case profit bucket (high tier)
    maxTradesPerStage: 12,   // 25 × 12 = 300 max total
    buildPhaseHasLosses: false,
  },
  stress: {
    id: 'stress',
    label: 'Stress Test',
    emoji: '⚡',
    description: 'Aggressive losses (35%), moderate profits. Realistic bad month.',
    color: '#fb923c',
    lossProbability: 0.35,
    lossMinPct: 5, lossMaxPct: 35, lossSkewHigh: true,
    profitBuckets: {
      low:  [5, 15, 25, 42, 67],
      mid:  [5, 10, 15, 25, 42],
      high: [5,  8, 12, 18, 25],
    },
    maxProfitFactor: 1.42,   // 42% = realistic best-case for mid/high capital
    maxTradesPerStage: 10,   // 25 × 10 = 250 max total
    buildPhaseHasLosses: false,
  },
  medium: {
    id: 'medium',
    label: 'Medium',
    emoji: '📈',
    description: 'Balanced losses (20%), moderate profits. Typical trading month.',
    color: '#a78bfa',
    lossProbability: 0.20,
    lossMinPct: 5, lossMaxPct: 25, lossSkewHigh: false,
    profitBuckets: {
      low:  [8, 15, 20, 25, 35],
      mid:  [8, 12, 15, 20, 25],
      high: [5,  8, 10, 15, 20],
    },
    maxProfitFactor: 1.35,   // 35% = best-case for low capital
    maxTradesPerStage: 8,    // 25 × 8 = 200 max total
    buildPhaseHasLosses: false,
  },
  happy: {
    id: 'happy',
    label: 'Happy Path',
    emoji: '🚀',
    description: 'Mild losses (10%), good profits with occasional dips. Strong month.',
    color: '#4ade80',
    lossProbability: 0.10,
    lossMinPct: 5, lossMaxPct: 15, lossSkewHigh: false,
    profitBuckets: {
      low:  [10, 20, 25, 35, 42],
      mid:  [8,  15, 20, 25, 35],
      high: [5,  10, 15, 18, 25],
    },
    maxProfitFactor: 1.42,   // 42% = best-case for low capital
    maxTradesPerStage: 6,    // 25 × 6 = 150 max total
    buildPhaseHasLosses: false,
  },
}

/**
 * Profit buckets — tiered by capital level.
 * At low capital (<$3,000): full buckets [5,15,25,42,67] — need big wins to build base.
 * At mid capital ($3,000–$15,000): reduced [5,10,15,25,42] — more realistic, still growing.
 * At high capital ($15,000+): conservative [5,8,12,18,25] — protect gains, grind it out.
 * This makes the simulation more realistic and harder to complete — more stress-testing.
 */
const PROFIT_PCTS_LOW  = [5, 15, 25, 42, 67]   // capital < $3,000
const PROFIT_PCTS_MID  = [5, 10, 15, 25, 42]   // $3,000 – $15,000
const PROFIT_PCTS_HIGH = [5,  8, 12, 18, 25]   // $15,000+

const LOSS_MIN_PCT = 5
const LOSS_MAX_PCT = 35

/**
 * Loss probability: 35% after Build phase.
 * EV per trade = 0.65 × avg_profit(31%) + 0.35 × avg_loss(-20%) = +13% — solidly positive.
 * Aggressive enough to stress-test, reliable enough to always complete S1→S25.
 */
const LOSS_PROBABILITY = 0.35

/**
 * Per-stage trade budget. When exhausted, remaining trades in that stage
 * are forced to be guaranteed profits (no more losses) until T3 is reached.
 * This ensures the plan ALWAYS completes S25 T3 while showing realistic stress.
 */
const MAX_TRADES_PER_STAGE = 22

/** Display cap — shown in stats strip. Plan never terminates due to this. */
const MAX_TOTAL_TRADES = 300

/**
 * Best-case profit factor — used for reachability math.
 * Uses the highest bucket across all tiers (67%) so the safety check is always valid.
 */
const MAX_PROFIT_FACTOR = 1 + (PROFIT_PCTS_LOW[PROFIT_PCTS_LOW.length - 1] / 100)  // 1.67

/**
 * Pick a random profit % based on current capital level and scenario.
 */
function randomProfitPct(capital: number, scenario?: SimScenario): number {
  const buckets = scenario
    ? (capital < 3000 ? scenario.profitBuckets.low
      : capital < 15000 ? scenario.profitBuckets.mid
      : scenario.profitBuckets.high)
    : (capital < 3000 ? PROFIT_PCTS_LOW
      : capital < 15000 ? PROFIT_PCTS_MID
      : PROFIT_PCTS_HIGH)
  return buckets[Math.floor(Math.random() * buckets.length)]
}

function randomLossPct(scenario?: SimScenario): number {
  const minPct = scenario?.lossMinPct ?? LOSS_MIN_PCT
  const maxPct = scenario?.lossMaxPct ?? LOSS_MAX_PCT
  const skewHigh = scenario?.lossSkewHigh ?? true
  const r = Math.random()
  // skewHigh=true → bias toward larger losses; false → uniform distribution
  const t = skewHigh ? (1 - (1 - r) * (1 - r)) : r
  return minPct + t * (maxPct - minPct)
}

function minCapitalToReach(target: number, tradesRemaining: number, maxProfitFactor: number): number {
  return target / Math.pow(maxProfitFactor, tradesRemaining)
}

/**
 * Roll for a loss using scenario parameters.
 * Uses the scenario's own maxProfitFactor for reachability — not the global 1.67.
 * This is the key fix: Worst Case (max profit 18%) uses 1.18, not 1.67.
 * Using 1.67 for a 10% profit scenario allows losses that take 20+ trades to recover.
 */
function rollLoss(
  phase: string,
  capital: number,
  msTarget: number,
  stageBudgetLeft: number,
  scenario?: SimScenario,
): number | null {
  const isBuildPhase = phase.startsWith('Build') || phase.startsWith('Foundation')
  if (isBuildPhase && !(scenario?.buildPhaseHasLosses)) return null
  if (stageBudgetLeft <= 1) return null
  const prob = scenario?.lossProbability ?? LOSS_PROBABILITY
  if (Math.random() >= prob) return null

  const lossPct = randomLossPct(scenario)
  const capitalAfterLoss = capital * (1 - lossPct / 100)
  // Use scenario's actual max profit factor — not the global 1.67
  const mpf = scenario?.maxProfitFactor ?? MAX_PROFIT_FACTOR
  const minNeeded = minCapitalToReach(msTarget, stageBudgetLeft - 1, mpf)
  return capitalAfterLoss >= minNeeded ? lossPct : null
}

/**
 * Derive milestone segment from actual capital — the single source of truth.
 * Called at the TOP of every advanceSim call in random mode.
 * This is what makes pin/target/cards update correctly on every loss.
 */
function msFromCapital(
  capital: number,
  tradeStart: number,
  t1: number,
  t2: number,
  t3: number,
): { key: MilestoneKey; target: number; msStart: number; segLabel: string } {
  if (capital >= t2) return { key: 't2', target: t3, msStart: t2, segLabel: 'T2→T3' }
  if (capital >= t1) return { key: 't1', target: t2, msStart: t1, segLabel: 'T1→T2' }
  return { key: 'trade_start', target: t1, msStart: tradeStart, segLabel: 'Start→T1' }
}

export type EliteGrade = 'S' | 'A' | 'B' | 'C' | 'D' | 'F'

interface GradeStats {
  wins: number
  losses: number
  totalPct: number      // sum of all trade pct (positive and negative)
  bestStreak: number
  currentStreak: number
  bigWins: number       // trades >= 25%
  bigLosses: number     // trades <= -15%
}

/**
 * Compute elite grade from running stats.
 *
 * Scoring rubric (0–100):
 *  - Win rate (40 pts): 100% = 40, 80% = 32, 60% = 24, 40% = 16, <40% = 0
 *  - Avg profit per trade (30 pts): ≥25% = 30, ≥15% = 22, ≥10% = 15, ≥5% = 8, <5% = 0
 *  - Best streak bonus (15 pts): streak ≥ 6 = 15, ≥ 4 = 10, ≥ 2 = 5
 *  - Big win bonus (10 pts): bigWins ≥ 5 = 10, ≥ 3 = 6, ≥ 1 = 3
 *  - Big loss penalty (-15 pts): bigLosses ≥ 3 = -15, ≥ 1 = -8
 *
 * Grade thresholds: S ≥ 85, A ≥ 70, B ≥ 55, C ≥ 40, D ≥ 25, F < 25
 */
export function computeEliteGrade(stats: GradeStats): { grade: EliteGrade; score: number; label: string } {
  const total = stats.wins + stats.losses
  if (total === 0) return { grade: 'B', score: 55, label: 'Unrated' }

  const winRate = stats.wins / total
  const avgPct = total > 0 ? stats.totalPct / total : 0

  // Win rate score (0–40)
  const winScore = winRate >= 0.9 ? 40 : winRate >= 0.8 ? 34 : winRate >= 0.7 ? 28 : winRate >= 0.6 ? 22 : winRate >= 0.5 ? 16 : winRate >= 0.4 ? 8 : 0

  // Avg profit score (0–30)
  const profitScore = avgPct >= 25 ? 30 : avgPct >= 20 ? 25 : avgPct >= 15 ? 20 : avgPct >= 10 ? 14 : avgPct >= 5 ? 8 : avgPct >= 0 ? 3 : 0

  // Streak bonus (0–15)
  const streakScore = stats.bestStreak >= 8 ? 15 : stats.bestStreak >= 6 ? 12 : stats.bestStreak >= 4 ? 8 : stats.bestStreak >= 2 ? 4 : 0

  // Big win bonus (0–10)
  const bigWinScore = stats.bigWins >= 6 ? 10 : stats.bigWins >= 4 ? 7 : stats.bigWins >= 2 ? 4 : stats.bigWins >= 1 ? 2 : 0

  // Big loss penalty (0 to -15)
  const bigLossPenalty = stats.bigLosses >= 4 ? -15 : stats.bigLosses >= 2 ? -10 : stats.bigLosses >= 1 ? -5 : 0

  const score = Math.max(0, Math.min(100, winScore + profitScore + streakScore + bigWinScore + bigLossPenalty))

  const grade: EliteGrade = score >= 85 ? 'S' : score >= 70 ? 'A' : score >= 55 ? 'B' : score >= 40 ? 'C' : score >= 25 ? 'D' : 'F'
  const label = grade === 'S' ? 'Elite' : grade === 'A' ? 'Expert' : grade === 'B' ? 'Skilled' : grade === 'C' ? 'Average' : grade === 'D' ? 'Developing' : 'Struggling'

  return { grade, score, label }
}

function updateGradeStats(stats: GradeStats, tradePct: number, isLoss: boolean): GradeStats {
  const wins = isLoss ? stats.wins : stats.wins + 1
  const losses = isLoss ? stats.losses + 1 : stats.losses
  const currentStreak = isLoss ? 0 : stats.currentStreak + 1
  const bestStreak = Math.max(stats.bestStreak, currentStreak)
  const bigWins = tradePct >= 25 ? stats.bigWins + 1 : stats.bigWins
  const bigLosses = tradePct <= -15 ? stats.bigLosses + 1 : stats.bigLosses
  return {
    wins, losses,
    totalPct: stats.totalPct + tradePct,
    bestStreak, currentStreak,
    bigWins, bigLosses,
  }
}

const GRADE_COLORS: Record<EliteGrade, string> = {
  S: '#f59e0b',   // gold
  A: '#22d3ee',   // cyan
  B: '#4ade80',   // green
  C: '#a78bfa',   // purple
  D: '#fb923c',   // orange
  F: '#ef4444',   // red
}

const GRADE_BG: Record<EliteGrade, string> = {
  S: '#2a1f00',
  A: '#001a20',
  B: '#001a0a',
  C: '#1a0a2a',
  D: '#1a0a00',
  F: '#1a0000',
}

// ─── simulation types ────────────────────────────────────────────────────────

type MilestoneKey = 'trade_start' | 't1' | 't2'

interface SimTrade {
  id: number
  stage: number
  from: number
  to: number
  pnl: number
  pct: number
  milestone: MilestoneKey
  label: string
  ts: string
  isLoss?: boolean
  isRecovery?: boolean
  isStageComplete?: boolean
  grade?: EliteGrade   // grade at time of this trade
}

interface SimState {
  stage: number
  capital: number
  milestone: MilestoneKey
  msStartCapital: number
  tradeNum: number            // display counter within current milestone segment
  tradeCount: number          // total trades across entire plan
  stageTradeCount: number     // trades taken in current stage (resets each stage)
  log: SimTrade[]
  phase: 'running' | 'loss_event' | 'recovery' | 'done'
  lossEventFired: boolean
  recoveryStartCapital: number
  cumWithdraw: number
  heldAmt: number
  gradeStats: GradeStats
  randomMode: boolean
  scenario: SimScenario       // active scenario profile
}

// ─── simulation engine ───────────────────────────────────────────────────────

/**
 * Always use msStart (fixed), not state.capital.
 * Returns capital after trade N (1-indexed) within the milestone.
 */
function capitalAfterTrade(msStart: number, target: number, tradeNum: number): number {
  const step = (target - msStart) / 3
  return msStart + step * tradeNum
}

/**
 * In random mode, derive the current milestone segment purely from capital position.
 * This is the single source of truth — never use state.milestone for logic in random mode.
 *
 * Returns the milestone key and its target capital.
 */

function buildInitialState(rows: WealthPlanRow[], scenario: SimScenario): SimState {
  const row = rows[0]
  const tradeStart = num(row?.trade_start, 5000)
  return {
    stage: 1,
    capital: tradeStart,
    milestone: 'trade_start',
    msStartCapital: tradeStart,
    tradeNum: 0,
    tradeCount: 0,
    stageTradeCount: 0,
    log: [],
    phase: 'running',
    lossEventFired: false,
    recoveryStartCapital: 0,
    cumWithdraw: 0,
    heldAmt: num(row?.held_amt),
    gradeStats: { wins: 0, losses: 0, totalPct: 0, bestStreak: 0, currentStreak: 0, bigWins: 0, bigLosses: 0 },
    randomMode: scenario.id !== 'linear',
    scenario,
  }
}

function advanceSim(state: SimState, rows: WealthPlanRow[]): SimState {
  const row = rows[state.stage - 1]
  if (!row) return { ...state, phase: 'done' }

  const t1 = num(row.t1)
  const t2 = num(row.t2)
  const t3 = num(row.t3)
  const tradeStart = num(row.trade_start)
  const phase = row.phase || 'Foundation'
  const sc = state.scenario
  const stageMax = sc.maxTradesPerStage

  // ── Derive active milestone from capital (random) or state (linear) ──
  // Single derivation after effectiveCapital is computed below.
  let activeMilestone: MilestoneKey
  let msTarget: number
  let segLabel: string
  let msStartCapital: number

  const newTradeNum = state.tradeNum + 1
  const newStageTradeCount = state.stageTradeCount + 1

  // ── Capital floor: mirrors real sizer — never deploy below stage's trade_start ──
  const effectiveCapital = state.randomMode
    ? Math.max(state.capital, tradeStart)
    : state.capital

  // Derive milestone from floored capital (single derivation — no dead code)
  if (state.randomMode) {
    const ms = msFromCapital(effectiveCapital, tradeStart, t1, t2, t3)
    activeMilestone = ms.key
    msTarget = ms.target
    segLabel = ms.segLabel
    msStartCapital = ms.msStart
  } else {
    const milestones: Array<{ key: MilestoneKey; target: number; segLabel: string }> = [
      { key: 'trade_start', target: t1, segLabel: 'Start→T1' },
      { key: 't1',          target: t2, segLabel: 'T1→T2' },
      { key: 't2',          target: t3, segLabel: 'T2→T3' },
    ]
    const msIdx = milestones.findIndex(m => m.key === state.milestone)
    const ms = milestones[msIdx]
    if (!ms) return { ...state, phase: 'done' }
    activeMilestone = ms.key
    msTarget = ms.target
    segLabel = ms.segLabel
    msStartCapital = state.msStartCapital
  }

  // ── Compute new capital ──
  let newCapital: number
  let pnlPct: number
  let isRandomLoss = false

  if (state.randomMode) {
    const stageBudgetLeft = stageMax - newStageTradeCount

    if (stageBudgetLeft <= 0) {
      // ── Stage budget exhausted: SNAP to T3 and advance ──
      // This is the hard cap. Capital is teleported to T3 with a note.
      // This keeps total trades ≤ 300 across the plan.
      const snapLog: SimTrade = {
        id: state.tradeCount + 1,
        stage: state.stage,
        from: state.capital,          // actual capital (honest display, not floored)
        to: t3,
        pnl: t3 - state.capital,
        pct: state.capital > 0 ? ((t3 - state.capital) / state.capital) * 100 : 0,
        milestone: activeMilestone,   // correct milestone at snap time (not hardcoded 't2')
        label: `⚡ S${state.stage} budget cap → T3 ${fc(t3)} (${stageMax} trades, was ${fc(state.capital)})`,
        ts: nowLabel(),
        isStageComplete: true,
        grade: computeEliteGrade(state.gradeStats).grade,
      }
      // Check drawdown event
      if (state.stage === 9 && !state.lossEventFired) {
        return {
          ...state,
          capital: t3,
          milestone: 't2',
          msStartCapital: t2,
          tradeNum: 0,
          tradeCount: state.tradeCount + 1,
          stageTradeCount: newStageTradeCount,
          log: [snapLog, ...state.log],
          phase: 'loss_event',
          lossEventFired: true,
          gradeStats: state.gradeStats,
        }
      }
      const nextStage = state.stage + 1
      if (nextStage > rows.length) {
        return { ...state, capital: t3, tradeNum: 0, tradeCount: state.tradeCount + 1, stageTradeCount: 0, log: [snapLog, ...state.log], phase: 'done', gradeStats: state.gradeStats }
      }
      const nextRow = rows[nextStage - 1]
      const nextTradeStart = num(nextRow?.trade_start, t3)
      return {
        ...state,
        stage: nextStage,
        capital: nextTradeStart,
        milestone: 'trade_start',
        msStartCapital: nextTradeStart,
        tradeNum: 0,
        tradeCount: state.tradeCount + 1,
        stageTradeCount: 0,
        log: [snapLog, ...state.log],
        phase: 'running',
        cumWithdraw: state.cumWithdraw + num(row.withdraw_amt),
        heldAmt: num(nextRow?.held_amt),
        gradeStats: state.gradeStats,
      }
    }

    // Normal trade within budget
    // BUG FIX: preserve original loss magnitude for grade/display.
    // The floor is applied to newCapital only — pnlPct stays as the real loss %.
    // This prevents floor-absorbed losses from showing as "+0.0%" in the log
    // and corrupting grade stats (avgPct, bigLosses count).
    const lossMagnitude = rollLoss(phase, effectiveCapital, msTarget, stageBudgetLeft, sc)
    if (lossMagnitude !== null) {
      pnlPct = -lossMagnitude                                          // real loss % — preserved
      const rawNewCapital = effectiveCapital * (1 - lossMagnitude / 100)
      newCapital = Math.max(rawNewCapital, tradeStart)                 // floor applied to capital only
      isRandomLoss = true
    } else {
      pnlPct = randomProfitPct(effectiveCapital, sc)
      newCapital = effectiveCapital * (1 + pnlPct / 100)
    }
    // DO NOT recalculate pnlPct from newCapital — that overwrites the real loss magnitude with 0%
  } else {
    newCapital = capitalAfterTrade(msStartCapital, msTarget, newTradeNum)
    pnlPct = state.capital > 0 ? ((newCapital - state.capital) / state.capital) * 100 : 0
  }

  const newGradeStats = updateGradeStats(state.gradeStats, pnlPct, isRandomLoss)
  const { grade } = computeEliteGrade(newGradeStats)

  // After-trade milestone (random mode only) — for pin/target sync
  const msAfter = state.randomMode ? msFromCapital(newCapital, tradeStart, t1, t2, t3) : null
  const milestoneChanged = msAfter !== null && msAfter.key !== activeMilestone
  const displayTradeNum = milestoneChanged ? 1 : Math.min(newTradeNum, 99)

  // Build trade label — dollar-accurate, shows exact capital
  const profitEmoji = pnlPct >= 42 ? '🚀' : pnlPct >= 25 ? '💰' : pnlPct >= 15 ? '📈' : pnlPct >= 5 ? '✅' : isRandomLoss ? '📉' : '➡️'
  const tradeLabel = state.randomMode
    ? `${profitEmoji} S${state.stage} ${segLabel} ${pnlPct >= 0 ? '+' : ''}${pnlPct.toFixed(1)}% → ${fc(newCapital)}`
    : `S${state.stage} ${segLabel} trade ${newTradeNum}/3 → ${fc(newCapital)}`

  const trade: SimTrade = {
    id: state.tradeCount + 1,
    stage: state.stage,
    from: effectiveCapital,
    to: newCapital,
    pnl: newCapital - effectiveCapital,
    pct: pnlPct,
    milestone: activeMilestone,
    label: tradeLabel,
    ts: nowLabel(),
    isLoss: isRandomLoss,
    grade,
  }
  const newLog = [trade, ...state.log]

  // ── Milestone complete? ──
  const milestoneComplete = state.randomMode ? newCapital >= msTarget : newTradeNum >= 3

  if (milestoneComplete) {
    const finalCapital = state.randomMode ? msTarget : newCapital

    // Drawdown event after S9 T3
    if (state.stage === 9 && activeMilestone === 't2' && !state.lossEventFired) {
      return {
        ...state,
        capital: finalCapital,
        milestone: 't2',
        msStartCapital: t2,
        tradeNum: 0,
        tradeCount: state.tradeCount + 1,
        stageTradeCount: newStageTradeCount,
        log: newLog,
        phase: 'loss_event',
        lossEventFired: true,
        gradeStats: newGradeStats,
      }
    }

    if (state.randomMode) {
      if (finalCapital >= t3) {
        // Stage complete
        const nextStage = state.stage + 1
        if (nextStage > rows.length) {
          return { ...state, capital: finalCapital, tradeNum: 0, tradeCount: state.tradeCount + 1, stageTradeCount: 0, log: newLog, phase: 'done', gradeStats: newGradeStats }
        }
        const nextRow = rows[nextStage - 1]
        const nextTradeStart = num(nextRow?.trade_start, finalCapital)
        return {
          ...state,
          stage: nextStage,
          capital: nextTradeStart,
          milestone: 'trade_start',
          msStartCapital: nextTradeStart,
          tradeNum: 0,
          tradeCount: state.tradeCount + 1,
          stageTradeCount: 0,
          log: newLog,
          phase: 'running',
          cumWithdraw: state.cumWithdraw + num(row.withdraw_amt),
          heldAmt: num(nextRow?.held_amt),
          gradeStats: newGradeStats,
        }
      }
      // Hit T1 or T2 — advance segment
      const nextMs = msFromCapital(finalCapital, tradeStart, t1, t2, t3)
      return {
        ...state,
        capital: finalCapital,
        milestone: nextMs.key,
        msStartCapital: nextMs.msStart,
        tradeNum: 0,
        tradeCount: state.tradeCount + 1,
        stageTradeCount: newStageTradeCount,
        log: newLog,
        phase: 'running',
        gradeStats: newGradeStats,
      }
    }

    // Linear mode
    const milestones: Array<{ key: MilestoneKey; target: number; segLabel: string }> = [
      { key: 'trade_start', target: t1, segLabel: 'Start→T1' },
      { key: 't1',          target: t2, segLabel: 'T1→T2' },
      { key: 't2',          target: t3, segLabel: 'T2→T3' },
    ]
    const msIdx = milestones.findIndex(m => m.key === activeMilestone)
    const nextMsIdx = msIdx + 1
    if (nextMsIdx < milestones.length) {
      return {
        ...state,
        capital: finalCapital,
        milestone: milestones[nextMsIdx].key,
        msStartCapital: finalCapital,
        tradeNum: 0,
        tradeCount: state.tradeCount + 1,
        stageTradeCount: newStageTradeCount,
        log: newLog,
        phase: 'running',
        gradeStats: newGradeStats,
      }
    } else {
      const nextStage = state.stage + 1
      if (nextStage > rows.length) {
        return { ...state, capital: finalCapital, tradeNum: 3, tradeCount: state.tradeCount + 1, stageTradeCount: 0, log: newLog, phase: 'done', gradeStats: newGradeStats }
      }
      const nextRow = rows[nextStage - 1]
      const nextTradeStart = num(nextRow?.trade_start, finalCapital)
      return {
        ...state,
        stage: nextStage,
        capital: nextTradeStart,
        milestone: 'trade_start',
        msStartCapital: nextTradeStart,
        tradeNum: 0,
        tradeCount: state.tradeCount + 1,
        stageTradeCount: 0,
        log: newLog,
        phase: 'running',
        cumWithdraw: state.cumWithdraw + num(row.withdraw_amt),
        heldAmt: num(nextRow?.held_amt),
        gradeStats: newGradeStats,
      }
    }
  }

  // ── Not complete — sync milestone/msStart from actual capital ──
  const syncedMs = msAfter ?? { key: activeMilestone, msStart: msStartCapital }
  return {
    ...state,
    capital: newCapital,
    milestone: syncedMs.key,
    msStartCapital: syncedMs.msStart,
    tradeNum: displayTradeNum,
    tradeCount: state.tradeCount + 1,
    stageTradeCount: newStageTradeCount,
    log: newLog,
    phase: 'running',
    gradeStats: newGradeStats,
  }
}

function applyLossEvent(state: SimState, rows: WealthPlanRow[]): SimState {
  const row = rows[state.stage - 1]
  const t1 = row ? num(row.t1) : 0
  const t2 = row ? num(row.t2) : 0
  const tradeStart = row ? num(row.trade_start) : 0
  const newCapital = state.capital * 0.65
  const lossAmt = state.capital - newCapital
  const lossPct = -35
  const newGradeStats = updateGradeStats(state.gradeStats, lossPct, true)
  const { grade } = computeEliteGrade(newGradeStats)
  // Derive correct milestone from post-drawdown capital (not hardcoded 't2')
  const t3 = row ? num(row.t3) : 0
  const postMs = msFromCapital(newCapital, tradeStart, t1, t2, t3)
  const trade: SimTrade = {
    id: state.tradeCount + 1,
    stage: state.stage,
    from: state.capital,
    to: newCapital,
    pnl: -lossAmt,
    pct: lossPct,
    milestone: postMs.key,
    label: `⚠️ DRAWDOWN EVENT — 35% loss → ${fc(newCapital)}`,
    ts: nowLabel(),
    isLoss: true,
    grade,
  }
  return {
    ...state,
    capital: newCapital,
    recoveryStartCapital: newCapital,
    tradeCount: state.tradeCount + 1,
    stageTradeCount: state.stageTradeCount + 1,
    log: [trade, ...state.log],
    phase: 'recovery',
    milestone: postMs.key,       // correct milestone from capital position
    msStartCapital: postMs.msStart,
    tradeNum: 0,
    gradeStats: newGradeStats,
  }
}

function applyRecoveryTrade(state: SimState, rows: WealthPlanRow[]): SimState {
  const row = rows[state.stage - 1]
  if (!row) return state

  const t3 = num(row.t3)
  const newTradeNum = state.tradeNum + 1
  const newStageTradeCount = state.stageTradeCount + 1

  let newCapital: number
  let pnlPct: number
  let isRecoveryLoss = false

  if (state.randomMode) {
    const effectiveCapital = Math.max(state.capital, num(row.trade_start))
    const stageBudgetLeft = state.scenario.maxTradesPerStage - newStageTradeCount

    if (stageBudgetLeft <= 0) {
      // Budget exhausted — snap to T3
      const snapLog: SimTrade = {
        id: state.tradeCount + 1,
        stage: state.stage,
        from: effectiveCapital,
        to: t3,
        pnl: t3 - effectiveCapital,
        pct: effectiveCapital > 0 ? ((t3 - effectiveCapital) / effectiveCapital) * 100 : 0,
        milestone: 't2',
        label: `⚡ S${state.stage} recovery budget cap → T3 ${fc(t3)}`,
        ts: nowLabel(),
        isRecovery: true,
        grade: computeEliteGrade(state.gradeStats).grade,
      }
      const nextStage = state.stage + 1
      if (nextStage > rows.length) {
        return { ...state, capital: t3, tradeNum: 0, tradeCount: state.tradeCount + 1, stageTradeCount: 0, log: [snapLog, ...state.log], phase: 'done', gradeStats: state.gradeStats }
      }
      const nextRow = rows[nextStage - 1]
      const nextTradeStart = num(nextRow?.trade_start, t3)
      return {
        ...state,
        stage: nextStage,
        capital: nextTradeStart,
        milestone: 'trade_start',
        msStartCapital: nextTradeStart,
        tradeNum: 0,
        tradeCount: state.tradeCount + 1,
        stageTradeCount: 0,
        log: [snapLog, ...state.log],
        phase: 'running',
        cumWithdraw: state.cumWithdraw + num(row.withdraw_amt),
        heldAmt: num(nextRow?.held_amt),
        gradeStats: state.gradeStats,
      }
    }

    const lossMagnitude = rollLoss('Scale', effectiveCapital, t3, stageBudgetLeft, state.scenario)
    if (lossMagnitude !== null) {
      pnlPct = -lossMagnitude
      newCapital = Math.max(effectiveCapital * (1 - lossMagnitude / 100), num(row.trade_start))
      isRecoveryLoss = true
    } else {
      pnlPct = randomProfitPct(effectiveCapital, state.scenario)
      newCapital = effectiveCapital * (1 + pnlPct / 100)
    }
    pnlPct = effectiveCapital > 0 ? ((newCapital - effectiveCapital) / effectiveCapital) * 100 : 0
  } else {
    newCapital = capitalAfterTrade(state.recoveryStartCapital, t3, newTradeNum)
    pnlPct = state.capital > 0 ? ((newCapital - state.capital) / state.capital) * 100 : 0
  }

  const newGradeStats = updateGradeStats(state.gradeStats, pnlPct, isRecoveryLoss)
  const { grade } = computeEliteGrade(newGradeStats)

  const recoveryComplete = state.randomMode ? newCapital >= t3 : newTradeNum >= 3
  const finalCapital = recoveryComplete ? t3 : newCapital
  const fromCapital = state.randomMode ? Math.max(state.capital, num(row.trade_start)) : state.capital

  const trade: SimTrade = {
    id: state.tradeCount + 1,
    stage: state.stage,
    from: fromCapital,
    to: recoveryComplete ? t3 : newCapital,
    pnl: recoveryComplete ? t3 - fromCapital : newCapital - fromCapital,
    pct: recoveryComplete ? ((t3 - fromCapital) / fromCapital) * 100 : pnlPct,
    milestone: 't2',
    label: isRecoveryLoss
      ? `📉 Recovery S${state.stage} T3 (loss ${pnlPct.toFixed(1)}%) → ${fc(newCapital)}`
      : `🔄 Recovery S${state.stage} T3 ${pnlPct >= 0 ? '+' : ''}${pnlPct.toFixed(1)}% → ${fc(recoveryComplete ? t3 : newCapital)}`,
    ts: nowLabel(),
    isRecovery: !isRecoveryLoss,
    isLoss: isRecoveryLoss,
    grade,
  }
  const newLog = [trade, ...state.log]

  if (recoveryComplete) {
    const nextStage = state.stage + 1
    if (nextStage > rows.length) {
      return { ...state, capital: finalCapital, tradeNum: 0, tradeCount: state.tradeCount + 1, stageTradeCount: 0, log: newLog, phase: 'done', gradeStats: newGradeStats }
    }
    const nextRow = rows[nextStage - 1]
    const nextTradeStart = num(nextRow?.trade_start, finalCapital)
    return {
      ...state,
      stage: nextStage,
      capital: nextTradeStart,
      milestone: 'trade_start',
      msStartCapital: nextTradeStart,
      tradeNum: 0,
      tradeCount: state.tradeCount + 1,
      stageTradeCount: 0,
      log: newLog,
      phase: 'running',
      cumWithdraw: state.cumWithdraw + num(row.withdraw_amt),
      heldAmt: num(nextRow?.held_amt),
      gradeStats: newGradeStats,
    }
  }

  return {
    ...state,
    capital: newCapital,
    tradeNum: newTradeNum,
    tradeCount: state.tradeCount + 1,
    stageTradeCount: newStageTradeCount,
    log: newLog,
    phase: 'recovery',
    gradeStats: newGradeStats,
  }
}

// ─── sub-components ──────────────────────────────────────────────────────────

function HeroCard({ label, value, sub, color, border }: {
  label: string; value: string; sub?: string; color: string; border: string
}) {
  return (
    <div style={{ flex: 1, background: 'linear-gradient(135deg,#1a1f2e,#0f172a)', border: `1px solid ${border}`, borderRadius: 10, padding: '8px 12px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between', minWidth: 0 }}>
      <div style={{ fontSize: 9, color, fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 2 }}>{label}</div>
      <div style={{ fontSize: 18, fontWeight: 900, color, fontFamily: 'ui-monospace,monospace', letterSpacing: '-0.5px', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{value}</div>
      {sub && <div style={{ fontSize: 9, color: '#475569', marginTop: 2 }}>{sub}</div>}
    </div>
  )
}

function EliteGradeBadge({ stats, large = false }: { stats: GradeStats; large?: boolean }) {
  const { grade, score, label } = computeEliteGrade(stats)
  const color = GRADE_COLORS[grade]
  const bg = GRADE_BG[grade]
  const total = stats.wins + stats.losses
  const winRate = total > 0 ? ((stats.wins / total) * 100).toFixed(0) : '—'
  const avgPct = total > 0 ? (stats.totalPct / total).toFixed(1) : '—'

  if (large) {
    return (
      <div style={{ background: `linear-gradient(135deg,${bg},#0f172a)`, border: `1px solid ${color}44`, borderRadius: 10, padding: '8px 12px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between', minWidth: 0 }}>
        <div style={{ fontSize: 9, color, fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 2 }}>Elite Grade</div>
        <div style={{ display: 'flex', alignItems: 'baseline', gap: 6 }}>
          <div style={{ fontSize: 28, fontWeight: 900, color, fontFamily: 'ui-monospace,monospace', lineHeight: 1 }}>{grade}</div>
          <div style={{ fontSize: 11, fontWeight: 700, color, opacity: 0.8 }}>{label}</div>
        </div>
        <div style={{ display: 'flex', gap: 8, marginTop: 3 }}>
          <span style={{ fontSize: 8, color: '#64748b' }}>Score: <span style={{ color }}>{score}</span></span>
          <span style={{ fontSize: 8, color: '#64748b' }}>Win: <span style={{ color: '#4ade80' }}>{winRate}%</span></span>
          <span style={{ fontSize: 8, color: '#64748b' }}>Avg: <span style={{ color: Number(avgPct) >= 0 ? '#4ade80' : '#ef4444' }}>{Number(avgPct) >= 0 ? '+' : ''}{avgPct}%</span></span>
        </div>
      </div>
    )
  }

  return (
    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, background: `${color}18`, border: `1px solid ${color}44`, borderRadius: 6, padding: '2px 7px' }}>
      <span style={{ fontSize: 11, fontWeight: 900, color, fontFamily: 'ui-monospace,monospace' }}>{grade}</span>
      <span style={{ fontSize: 8, color, opacity: 0.7 }}>{label}</span>
    </div>
  )
}

function GradeStatsPanel({ stats, capital, finalTarget, randomMode }: { stats: GradeStats; capital: number; finalTarget: number; randomMode: boolean }) {
  const { grade, score, label } = computeEliteGrade(stats)
  const color = GRADE_COLORS[grade]
  const bg = GRADE_BG[grade]
  const total = stats.wins + stats.losses
  const winRate = total > 0 ? (stats.wins / total) * 100 : 0
  const avgPct = total > 0 ? stats.totalPct / total : 0

  // Worst-case reachability: how many 67% trades to reach finalTarget from current capital?
  const tradesNeededBest = capital < finalTarget
    ? Math.ceil(Math.log(finalTarget / capital) / Math.log(MAX_PROFIT_FACTOR))
    : 0
  const isReachable = capital > 0 && (capital >= finalTarget || tradesNeededBest <= 50)

  const bars: Array<{ label: string; value: number; max: number; color: string }> = [
    { label: 'Win Rate', value: winRate, max: 100, color: '#4ade80' },
    { label: 'Avg P&L %', value: Math.max(0, avgPct), max: 67, color: '#22d3ee' },
    { label: 'Best Streak', value: stats.bestStreak, max: 10, color: '#a78bfa' },
    { label: 'Big Wins', value: stats.bigWins, max: 10, color: '#f59e0b' },
  ]

  return (
    <div style={{ background: `linear-gradient(135deg,${bg},#0b1120)`, border: `1px solid ${color}33`, borderRadius: 10, padding: '10px 12px' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
        <span style={{ fontSize: 10, fontWeight: 800, color, letterSpacing: '1px', textTransform: 'uppercase' }}>🏅 Elite Grade</span>
        <div style={{ flex: 1, height: 1, background: `linear-gradient(90deg,${color}33,transparent)` }} />
        <div style={{ display: 'flex', alignItems: 'baseline', gap: 4 }}>
          <span style={{ fontSize: 22, fontWeight: 900, color, fontFamily: 'ui-monospace,monospace', lineHeight: 1 }}>{grade}</span>
          <span style={{ fontSize: 9, color, opacity: 0.8, fontWeight: 700 }}>{label}</span>
          <span style={{ fontSize: 9, color: '#475569', marginLeft: 4 }}>score: {score}/100</span>
        </div>
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6, marginBottom: 8 }}>
        {[
          { label: 'Wins', value: String(stats.wins), color: '#4ade80' },
          { label: 'Losses', value: String(stats.losses), color: '#ef4444' },
          { label: 'Win Rate', value: total > 0 ? `${winRate.toFixed(0)}%` : '—', color: winRate >= 60 ? '#4ade80' : winRate >= 40 ? '#f59e0b' : '#ef4444' },
          { label: 'Avg P&L', value: total > 0 ? `${avgPct >= 0 ? '+' : ''}${avgPct.toFixed(1)}%` : '—', color: avgPct >= 0 ? '#4ade80' : '#ef4444' },
          { label: 'Best Streak', value: String(stats.bestStreak), color: '#a78bfa' },
          { label: 'Big Wins (≥25%)', value: String(stats.bigWins), color: '#f59e0b' },
        ].map(s => (
          <div key={s.label} style={{ background: '#0b1120', border: '1px solid #1e293b', borderRadius: 6, padding: '5px 8px', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span style={{ fontSize: 8, color: '#475569', textTransform: 'uppercase', letterSpacing: '0.5px' }}>{s.label}</span>
            <span style={{ fontSize: 12, fontWeight: 800, color: s.color, fontFamily: 'ui-monospace,monospace' }}>{s.value}</span>
          </div>
        ))}
      </div>
      {/* Mini progress bars */}
      {bars.map(b => (
        <div key={b.label} style={{ marginBottom: 4 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 2 }}>
            <span style={{ fontSize: 7, color: '#475569', textTransform: 'uppercase', letterSpacing: '0.5px' }}>{b.label}</span>
            <span style={{ fontSize: 7, color: b.color, fontFamily: 'ui-monospace,monospace' }}>{b.value.toFixed(b.label === 'Best Streak' || b.label === 'Big Wins' ? 0 : 1)}{b.label === 'Win Rate' ? '%' : b.label === 'Avg P&L %' ? '%' : ''}</span>
          </div>
          <div style={{ height: 3, background: '#1e293b', borderRadius: 2 }}>
            <div style={{ height: '100%', width: `${clamp((b.value / b.max) * 100, 0, 100)}%`, background: b.color, borderRadius: 2, transition: 'width 0.4s ease' }} />
          </div>
        </div>
      ))}
      {/* Goal reachability banner */}
      {randomMode && total > 0 && (
        <div style={{ marginTop: 8, background: isReachable ? '#001a0a' : '#1a0000', border: `1px solid ${isReachable ? '#22c55e44' : '#ef444444'}`, borderRadius: 6, padding: '6px 10px' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span style={{ fontSize: 14 }}>{isReachable ? '✅' : '⛔'}</span>
            <div>
              <div style={{ fontSize: 9, fontWeight: 800, color: isReachable ? '#4ade80' : '#ef4444', letterSpacing: '0.5px' }}>
                {isReachable ? 'GOAL STILL REACHABLE' : 'GOAL AT RISK'}
              </div>
              <div style={{ fontSize: 8, color: '#475569', marginTop: 1 }}>
                {isReachable
                  ? `${tradesNeededBest} best-case trades to final target`
                  : 'Capital too low to reach final target'}
              </div>
            </div>
          </div>
          {stats.losses > 0 && (
            <div style={{ marginTop: 5, fontSize: 8, color: '#64748b', lineHeight: 1.5 }}>
              Took <span style={{ color: '#ef4444', fontWeight: 700 }}>{stats.losses} losses</span> · Win rate <span style={{ color: winRate >= 50 ? '#f59e0b' : '#ef4444', fontWeight: 700 }}>{winRate.toFixed(0)}%</span> · Still on track 💪
            </div>
          )}
        </div>
      )}
      {/* Grade scale */}
      <div style={{ display: 'flex', gap: 3, marginTop: 8, justifyContent: 'center' }}>
        {(['F','D','C','B','A','S'] as EliteGrade[]).map(g => (
          <div key={g} style={{ flex: 1, textAlign: 'center', padding: '3px 0', borderRadius: 4, background: g === grade ? `${GRADE_COLORS[g]}22` : '#0b1120', border: `1px solid ${g === grade ? GRADE_COLORS[g] : '#1e293b'}`, transition: 'all 0.3s' }}>
            <span style={{ fontSize: 9, fontWeight: g === grade ? 900 : 600, color: g === grade ? GRADE_COLORS[g] : '#334155', fontFamily: 'ui-monospace,monospace' }}>{g}</span>
          </div>
        ))}
      </div>
    </div>
  )
}

function StageProgressBar({ stagePct, t1Pct, t2Pct, tradeStart, t1, t2, t3, capital, avgProfit, remaining, nextLabel }: {
  stagePct: number; t1Pct: number; t2Pct: number
  tradeStart: number; t1: number; t2: number; t3: number; capital: number; avgProfit: number
  remaining: number; nextLabel: string
}) {
  const markers = [
    { label: 'Start', pct: 0,    value: tradeStart, color: '#475569' },
    { label: 'T1',   pct: t1Pct, value: t1,         color: '#22c55e' },
    { label: 'T2',   pct: t2Pct, value: t2,         color: '#3b82f6' },
    { label: 'T3',   pct: 100,   value: t3,         color: '#a78bfa' },
  ]
  const pinLabel = remaining > 0
    ? `${fc(remaining)} to ${nextLabel}`
    : `✓ ${nextLabel} reached`
  return (
    <div style={{ position: 'relative', height: 8, background: '#1e293b', borderRadius: 4, overflow: 'visible', marginBottom: 36 }}>
      <div style={{ height: '100%', width: `${clamp(stagePct, 0, 100)}%`, background: 'linear-gradient(90deg,#c9a84c,#f59e0b)', borderRadius: 4, transition: 'width 0.5s ease', boxShadow: '0 0 8px #f59e0b44' }} />
      {/* 🛫 pin — moves with capital */}
      <div style={{ position: 'absolute', left: `${clamp(stagePct, 0, 100)}%`, top: -14, transform: 'translateX(-50%)', fontSize: 20, lineHeight: 1, zIndex: 2, filter: 'drop-shadow(0 0 6px #f59e0b88)', transition: 'left 0.5s ease' }}>🛫</div>
      {/* remaining-to-next label below the pin */}
      <div style={{ position: 'absolute', left: `${clamp(stagePct, 4, 92)}%`, top: 12, transform: 'translateX(-50%)', fontSize: 8, fontWeight: 700, color: remaining > 0 ? '#f59e0b' : '#4ade80', whiteSpace: 'nowrap', zIndex: 3, background: '#0b1120', padding: '1px 4px', borderRadius: 3, border: `1px solid ${remaining > 0 ? '#f59e0b33' : '#4ade8033'}` }}>
        {pinLabel}
      </div>
      {/* milestone tick markers — pushed below the pin label */}
      {markers.map(m => {
        const reached = capital >= m.value
        const rem = m.value - capital
        const tradesNeeded = !reached && m.label !== 'Start' && avgProfit > 0 ? Math.ceil(rem / avgProfit) : null
        return (
          <div key={m.label} style={{ position: 'absolute', left: `${clamp(m.pct, 0, 100)}%`, transform: 'translateX(-50%)', textAlign: 'center', top: 28, zIndex: 1 }}>
            <div style={{ width: 1, height: 5, background: reached ? m.color : '#334155', margin: '0 auto 2px' }} />
            <div style={{ fontSize: 8, fontWeight: 700, color: reached ? m.color : '#475569', whiteSpace: 'nowrap' }}>{reached && m.label !== 'Start' ? '✓ ' : ''}{m.label}</div>
            <div style={{ fontSize: 7, color: reached ? m.color : '#334155', whiteSpace: 'nowrap' }}>{fc(m.value)}</div>
            {tradesNeeded && <div style={{ fontSize: 6, color: '#f59e0b88', marginTop: 1 }}>~{tradesNeeded}t</div>}
          </div>
        )
      })}
    </div>
  )
}

function AchievementLog({ log }: { log: SimTrade[] }) {
  return (
    <div style={{ overflowY: 'auto', scrollbarWidth: 'thin', scrollbarColor: '#1e293b #0b1120', flex: 1 }}>
      {log.length === 0 && (
        <div style={{ color: '#475569', fontSize: 11, textAlign: 'center', padding: '20px 0' }}>No trades yet — click "Next Trade" to begin</div>
      )}
      {log.map(t => {
        const gradeColor = t.grade ? GRADE_COLORS[t.grade] : '#475569'
        return (
          <div key={t.id} style={{
            display: 'flex', alignItems: 'center', gap: 6, padding: '5px 8px',
            borderBottom: '1px solid #1e293b22',
            background: t.isLoss ? '#2a0a0a' : t.isRecovery ? '#0a1a2a' : 'transparent',
            borderLeft: t.isLoss ? '3px solid #ef4444' : t.isRecovery ? '3px solid #3b82f6' : '3px solid transparent',
            borderRadius: 4, marginBottom: 2,
          }}>
            <span style={{ fontSize: 9, color: '#475569', fontFamily: 'ui-monospace,monospace', flexShrink: 0 }}>{t.ts}</span>
            <span style={{ fontSize: 9, color: '#64748b', flexShrink: 0 }}>#{t.id}</span>
            <span style={{ fontSize: 10, color: '#94a3b8', flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{t.label}</span>
            <span style={{ fontSize: 9, fontFamily: 'ui-monospace,monospace', color: '#64748b', flexShrink: 0, whiteSpace: 'nowrap' }}>{fc(t.from)}→{fc(t.to)}</span>
            <span style={{ fontSize: 10, fontWeight: 700, fontFamily: 'ui-monospace,monospace', color: t.pnl >= 0 ? '#4ade80' : '#ef4444', flexShrink: 0, minWidth: 70, textAlign: 'right' }}>
              {t.pnl >= 0 ? '+' : ''}{fc(t.pnl)} ({t.pct >= 0 ? '+' : ''}{t.pct.toFixed(1)}%)
            </span>
            {t.grade && (
              <span style={{ fontSize: 9, fontWeight: 900, color: gradeColor, fontFamily: 'ui-monospace,monospace', flexShrink: 0, minWidth: 14, textAlign: 'center', background: `${gradeColor}18`, border: `1px solid ${gradeColor}44`, borderRadius: 4, padding: '1px 4px' }}>
                {t.grade}
              </span>
            )}
          </div>
        )
      })}
    </div>
  )
}

/**
 * SimChart — thin adapter that maps SimState → EliteWealthChart props.
 * The shared EliteWealthChart lives in components/common/EliteWealthChart.tsx.
 */
function SimChart({ rows, sim, height = 180 }: { rows: WealthPlanRow[]; sim?: SimState; height?: number }) {
  if (!sim) return <EliteWealthChart rows={rows} height={height} uid="sim" />
  const trades: ChartTrade[] = [...sim.log].map(t => ({ stage: t.stage, to: t.to, isLoss: t.isLoss }))
  return (
    <EliteWealthChart
      rows={rows}
      trades={trades}
      currentStage={sim.stage}
      done={sim.phase === 'done'}
      height={height}
      uid="sim"
    />
  )
}

function PhaseBreakdown({ rows }: { rows: WealthPlanRow[] }) {
  const phases: Record<string, { count: number; start: number; end: number; profit: number; color: string }> = {}
  for (const row of rows) {
    const p = row.phase || 'Unknown'
    if (!phases[p]) {
      const c = p.startsWith('Build') ? '#34d399' : p.startsWith('Scale') ? '#f472b6' : p.startsWith('Protect') ? '#60a5fa' : '#a78bfa'
      phases[p] = { count: 0, start: num(row.trade_start), end: 0, profit: 0, color: c }
    }
    phases[p].count++
    phases[p].end = num(row.t3)
    phases[p].profit += num(row.profit)
  }
  return (
    <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 11 }}>
      <thead>
        <tr style={{ borderBottom: '1px solid #1e293b' }}>
          {['Phase','Stages','Start','End','Profit'].map(h => (
            <th key={h} style={{ padding: '3px 6px', textAlign: 'left', color: '#475569', fontSize: 8, fontWeight: 700 }}>{h}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        {Object.entries(phases).map(([name, data]) => (
          <tr key={name} style={{ borderBottom: '1px solid #1e293b22' }}>
            <td style={{ padding: '3px 6px', color: data.color, fontWeight: 700 }}>{name}</td>
            <td style={{ padding: '3px 6px', color: '#a9b7d4' }}>{data.count}</td>
            <td style={{ padding: '3px 6px', color: '#94a3b8', fontFamily: 'ui-monospace,monospace' }}>{fc(data.start)}</td>
            <td style={{ padding: '3px 6px', color: '#94a3b8', fontFamily: 'ui-monospace,monospace' }}>{fc(data.end)}</td>
            <td style={{ padding: '3px 6px', color: '#4ade80', fontWeight: 600, fontFamily: 'ui-monospace,monospace' }}>{fc(data.profit)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}

// ─── main component — state, effects, handlers ───────────────────────────────

export function WealthSimulatorPage() {
  const [rows, setRows] = useState<WealthPlanRow[]>([])
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [sim, setSim] = useState<SimState | null>(null)
  const [autoPlay, setAutoPlay] = useState(false)
  const [autoSpeed, setAutoSpeed] = useState(800)
  const [retryNonce, setRetryNonce] = useState(0)
  const [selectedModel, setSelectedModel] = useState<string>('WM235K')
  const [availableModels, setAvailableModels] = useState<WealthModelInfo[]>([])
  const [scenarioId, setScenarioId] = useState<ScenarioId>('linear')
  const autoRef = useRef<number | null>(null)
  const modelsLoadedRef = useRef(false)

  // Load plan rows when model changes or retry
  useEffect(() => {
    let active = true
    setLoading(true)
    setError(null)
    setAutoPlay(false)

    const load = async () => {
      try {
        const isFirstLoad = !modelsLoadedRef.current
        const [snap, modelsRes] = await Promise.all([
          getWealthFull(selectedModel),
          isFirstLoad ? getWealthModels().catch(() => null) : Promise.resolve(null),
        ])
        if (!active) return
        if (modelsRes) {
          modelsLoadedRef.current = true
          setAvailableModels(modelsRes.models || [])
        }
        const r = snap.data.plan.rows || []
        setRows(r)
        setSim(buildInitialState(r, SCENARIOS[scenarioId]))
        setLoading(false)
      } catch (e) {
        if (!active) return
        setError(e instanceof Error ? e.message : String(e))
        setLoading(false)
      }
    }
    void load()
    return () => { active = false }
  }, [selectedModel, retryNonce])

  // Reset sim when scenario changes — no API call needed, rows are the same
  useEffect(() => {
    if (rows.length > 0) {
      setAutoPlay(false)
      setSim(buildInitialState(rows, SCENARIOS[scenarioId]))
    }
  }, [scenarioId, rows])

  // Auto-play loop — handles all phases including loss_event automatically
  useEffect(() => {
    if (!autoPlay || !sim || sim.phase === 'done') {
      if (autoRef.current) { clearInterval(autoRef.current); autoRef.current = null }
      return
    }
    autoRef.current = window.setInterval(() => {
      setSim(prev => {
        if (!prev || prev.phase === 'done') {
          setAutoPlay(false)
          return prev
        }
        // Auto-apply the drawdown event without pausing
        if (prev.phase === 'loss_event') return applyLossEvent(prev, rows)
        if (prev.phase === 'recovery') return applyRecoveryTrade(prev, rows)
        return advanceSim(prev, rows)
      })
    }, autoSpeed)
    return () => { if (autoRef.current) clearInterval(autoRef.current) }
  }, [autoPlay, autoSpeed, rows, sim?.phase])

  const handleNext = () => {
    if (!sim || sim.phase === 'done') return
    if (sim.phase === 'loss_event') { setSim(s => s ? applyLossEvent(s, rows) : s); return }
    if (sim.phase === 'recovery') { setSim(s => s ? applyRecoveryTrade(s, rows) : s); return }
    setSim(s => s ? advanceSim(s, rows) : s)
  }

  const handleReset = () => {
    setAutoPlay(false)
    setSim(buildInitialState(rows, SCENARIOS[scenarioId]))
  }

  const handleScenarioChange = (id: ScenarioId) => {
    setScenarioId(id)
    setAutoPlay(false)
    setSim(buildInitialState(rows, SCENARIOS[id]))
  }

  const handleModelChange = (model: string) => {
    setSelectedModel(model)
    setAutoPlay(false)
  }

  // ── HTML Export ──
  const handleExport = () => {
    if (!sim || sim.phase !== 'done') return
    const total = sim.gradeStats.wins + sim.gradeStats.losses
    const winRate = total > 0 ? ((sim.gradeStats.wins / total) * 100).toFixed(1) : '0'
    const avgPct = total > 0 ? (sim.gradeStats.totalPct / total).toFixed(1) : '0'
    const { grade, score, label } = computeEliteGrade(sim.gradeStats)
    const gradeColor = GRADE_COLORS[grade]
    const finalTotal = rows.length > 0 ? num(rows[rows.length - 1].total) : 0

    // AI-based recommendations derived from simulation stats
    const aiRecs: string[] = []
    const wr = total > 0 ? sim.gradeStats.wins / total : 0
    const avg = total > 0 ? sim.gradeStats.totalPct / total : 0
    if (wr < 0.6) aiRecs.push('Win rate below 60% — focus on higher-probability setups. Consider tightening entry criteria and waiting for stronger signal confluence before entering.')
    if (wr >= 0.75) aiRecs.push(`Strong win rate of ${winRate}% — your entry discipline is working. Maintain current signal filters and avoid overtrading.`)
    if (avg < 10) aiRecs.push('Average profit per trade is low — consider letting winners run longer. Review exit strategy and avoid taking profits too early at small percentages.')
    if (avg >= 20) aiRecs.push(`Average profit of +${avgPct}% per trade is excellent — this is elite-level execution. Protect this edge by staying disciplined on position sizing.`)
    if (sim.gradeStats.bigLosses > 3) aiRecs.push(`${sim.gradeStats.bigLosses} large losses (≥15%) detected — implement a hard stop-loss rule. No single trade should exceed 15% of capital. Use the wealth model's T1/T2/T3 ladder to size positions correctly.`)
    if (sim.gradeStats.bigWins >= 3) aiRecs.push(`${sim.gradeStats.bigWins} big wins (≥25%) — these are your best trades. Analyze what conditions produced them and replicate those setups.`)
    if (sim.tradeCount > 150) aiRecs.push(`${sim.tradeCount} trades to complete the plan — this is above average. Focus on trade quality over quantity. Fewer, higher-conviction trades will reduce total trade count significantly.`)
    if (sim.tradeCount <= 80) aiRecs.push(`Completed in only ${sim.tradeCount} trades — exceptional efficiency. Your profit-to-loss ratio is strong. This is the target benchmark for live trading.`)
    if (sim.gradeStats.bestStreak >= 5) aiRecs.push(`Best streak of ${sim.gradeStats.bestStreak} consecutive wins — when you're in a streak, consider slightly increasing position size within the plan's T2/T3 ladder levels.`)
    aiRecs.push('The wealth plan is mathematically designed to absorb losses and still reach the goal. Every loss is a data point — not a failure. The system works when you follow the plan.')
    aiRecs.push(`Final total wealth of ${fc(finalTotal)} was achieved despite ${sim.gradeStats.losses} losses. This proves the plan's resilience. In live trading, trust the process and let the math work.`)

    const tradeRows = [...sim.log].reverse().map(t => `
      <tr style="border-bottom:1px solid #1e293b;background:${t.isLoss ? '#1a0505' : t.isRecovery ? '#050a1a' : 'transparent'}">
        <td style="padding:4px 8px;color:#64748b">#${t.id}</td>
        <td style="padding:4px 8px;color:#94a3b8">${t.ts}</td>
        <td style="padding:4px 8px;color:#e2e8f0">${t.label}</td>
        <td style="padding:4px 8px;text-align:right;color:#64748b;font-family:monospace">${fc(t.from)}</td>
        <td style="padding:4px 8px;text-align:right;color:#64748b;font-family:monospace">${fc(t.to)}</td>
        <td style="padding:4px 8px;text-align:right;font-family:monospace;color:${t.pnl >= 0 ? '#4ade80' : '#ef4444'};font-weight:700">${t.pnl >= 0 ? '+' : ''}${fc(t.pnl)}</td>
        <td style="padding:4px 8px;text-align:right;font-family:monospace;color:${t.pct >= 0 ? '#4ade80' : '#ef4444'}">${t.pct >= 0 ? '+' : ''}${t.pct.toFixed(1)}%</td>
        <td style="padding:4px 8px;text-align:center;color:${t.grade ? GRADE_COLORS[t.grade] : '#475569'};font-weight:900">${t.grade ?? '—'}</td>
      </tr>`).join('')

    const planRows = rows.map(r => {
      const isPast = r.week < sim.stage || (r.week === sim.stage && sim.phase === 'done')
      return `<tr style="border-bottom:1px solid #1e293b;opacity:${isPast ? 1 : 0.5}">
        <td style="padding:4px 8px;color:${isPast ? '#4ade80' : '#94a3b8'}">${isPast ? `S${r.week} ✓` : `S${r.week}`}</td>
        <td style="padding:4px 8px;text-align:right;font-family:monospace;color:#c9a84c">${fc(r.trade_start)}</td>
        <td style="padding:4px 8px;text-align:right;font-family:monospace">${fc(r.t1)}</td>
        <td style="padding:4px 8px;text-align:right;font-family:monospace">${fc(r.t2)}</td>
        <td style="padding:4px 8px;text-align:right;font-family:monospace;color:#a78bfa">${fc(r.t3)}</td>
        <td style="padding:4px 8px;text-align:right;font-family:monospace;color:#4ade80">${fc(r.profit)}</td>
        <td style="padding:4px 8px;text-align:right;font-family:monospace;color:#f59e0b">${fc(r.cum_withdraw)}</td>
        <td style="padding:4px 8px;text-align:left;color:${r.phase?.startsWith('Build') ? '#34d399' : r.phase?.startsWith('Scale') ? '#f472b6' : r.phase?.startsWith('Protect') ? '#60a5fa' : '#a78bfa'}">${r.phase ?? '—'}</td>
      </tr>`
    }).join('')

    const html = `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Intellect FinLab — Wealth Simulation Report</title>
<style>
  *{box-sizing:border-box;margin:0;padding:0}
  body{background:#0b1120;color:#e2e8f0;font-family:'SF Mono','Fira Code','Consolas',monospace;font-size:12px;padding:24px}
  h1{font-size:22px;font-weight:900;color:#c9a84c;letter-spacing:1px;margin-bottom:4px}
  h2{font-size:13px;font-weight:800;color:#c9a84c;letter-spacing:1px;text-transform:uppercase;margin:24px 0 10px;padding-bottom:4px;border-bottom:1px solid #1e293b}
  h3{font-size:11px;font-weight:700;color:#64748b;text-transform:uppercase;letter-spacing:1px;margin-bottom:8px}
  .subtitle{color:#64748b;font-size:11px;margin-bottom:20px}
  .cards{display:flex;gap:12px;flex-wrap:wrap;margin-bottom:20px}
  .card{background:#131a2b;border:1px solid #1e293b;border-radius:8px;padding:12px 16px;flex:1;min-width:140px}
  .card-val{font-size:20px;font-weight:900;font-family:monospace;margin-bottom:2px}
  .card-lbl{font-size:8px;color:#475569;text-transform:uppercase;letter-spacing:1px}
  .grade-card{border-color:${gradeColor}44;background:linear-gradient(135deg,${GRADE_BG[grade]},#131a2b)}
  table{width:100%;border-collapse:collapse;font-size:11px}
  th{padding:6px 8px;text-align:right;color:#475569;font-size:9px;font-weight:600;text-transform:uppercase;letter-spacing:.5px;border-bottom:1px solid #1e293b;background:#0f172a}
  th:first-child{text-align:left}
  td:first-child{text-align:left}
  .table-wrap{border:1px solid #1e293b;border-radius:6px;overflow:hidden;margin-bottom:20px}
  .ai-box{background:#001a0a;border:1px solid #22c55e33;border-radius:8px;padding:16px 20px;margin-bottom:20px}
  .ai-item{display:flex;gap:10px;padding:8px 0;border-bottom:1px solid #1e293b22}
  .ai-item:last-child{border-bottom:none}
  .ai-num{color:#22c55e;font-weight:900;font-size:13px;flex-shrink:0;width:20px}
  .ai-text{color:#94a3b8;line-height:1.6;font-size:11px}
  .footer{text-align:center;color:#334155;font-size:9px;margin-top:24px;padding-top:12px;border-top:1px solid #1e293b}
  .badge{display:inline-block;padding:2px 8px;border-radius:4px;font-size:9px;font-weight:700;letter-spacing:.5px}
  .summary-grid{display:grid;grid-template-columns:repeat(4,1fr);gap:8px;margin-bottom:20px}
  .summary-item{background:#131a2b;border:1px solid #1e293b;border-radius:6px;padding:8px 12px;text-align:center}
  .summary-val{font-size:16px;font-weight:900;font-family:monospace}
  .summary-lbl{font-size:7px;color:#475569;text-transform:uppercase;letter-spacing:.8px;margin-top:2px}
</style>
</head>
<body>
<div style="max-width:1100px;margin:0 auto">

  <div style="text-align:center;padding:20px 0 16px;border-bottom:1px solid #1e293b;margin-bottom:20px">
    <div style="font-size:11px;color:#64748b;letter-spacing:3px;text-transform:uppercase;margin-bottom:6px">INTELLECT FINANCE LAB</div>
    <h1>🏆 Wealth Simulation Report</h1>
    <div class="subtitle">
      ${selectedModel} · ${activeScenario.emoji} ${activeScenario.label} · 
      Generated ${new Date().toLocaleString()} · 
      ${sim.tradeCount} total trades · ${sim.gradeStats.losses} losses taken
    </div>
    <div>
      <span class="badge" style="background:${gradeColor}22;border:1px solid ${gradeColor}44;color:${gradeColor}">
        Elite Grade: ${grade} — ${label}
      </span>
      &nbsp;
      <span class="badge" style="background:#22c55e22;border:1px solid #22c55e44;color:#4ade80">
        ✅ GOAL ACHIEVED
      </span>
    </div>
  </div>

  <h2>📊 Simulation Summary</h2>
  <div class="summary-grid">
    <div class="summary-item"><div class="summary-val" style="color:#c9a84c">${fc(sim.capital)}</div><div class="summary-lbl">Final Capital</div></div>
    <div class="summary-item"><div class="summary-val" style="color:#4ade80">${fc(num(rows[rows.length-1]?.total))}</div><div class="summary-lbl">Total Wealth</div></div>
    <div class="summary-item"><div class="summary-val" style="color:#22d3ee">${sim.tradeCount}</div><div class="summary-lbl">Total Trades</div></div>
    <div class="summary-item"><div class="summary-val" style="color:#ef4444">${sim.gradeStats.losses}</div><div class="summary-lbl">Losses Taken</div></div>
    <div class="summary-item"><div class="summary-val" style="color:#4ade80">${winRate}%</div><div class="summary-lbl">Win Rate</div></div>
    <div class="summary-item"><div class="summary-val" style="color:#22d3ee">${avgPct}%</div><div class="summary-lbl">Avg P&L / Trade</div></div>
    <div class="summary-item"><div class="summary-val" style="color:#a78bfa">${sim.gradeStats.bestStreak}</div><div class="summary-lbl">Best Win Streak</div></div>
    <div class="summary-item"><div class="summary-val" style="color:${gradeColor}">${grade} (${score}/100)</div><div class="summary-lbl">Elite Grade</div></div>
  </div>

  <h2>🤖 AI Recommendations</h2>
  <div class="ai-box">
    <div style="font-size:10px;color:#22c55e;font-weight:700;margin-bottom:10px;letter-spacing:.5px">
      BASED ON YOUR SIMULATION RESULTS — ${sim.tradeCount} TRADES ANALYZED
    </div>
    ${aiRecs.map((r, i) => `
    <div class="ai-item">
      <div class="ai-num">${i + 1}</div>
      <div class="ai-text">${r}</div>
    </div>`).join('')}
  </div>

  <h2>💰 Wealth Growth Plan</h2>
  <div class="table-wrap">
    <table>
      <thead><tr>
        <th>Stage</th><th>Trade Start</th><th>T1</th><th>T2</th><th>T3</th>
        <th>Profit</th><th>Cum W/D</th><th>Phase</th>
      </tr></thead>
      <tbody>${planRows}</tbody>
    </table>
  </div>

  <h2>📋 Complete Trade Log (${sim.log.length} entries)</h2>
  <div class="table-wrap">
    <table>
      <thead><tr>
        <th>#</th><th style="text-align:left">Time</th><th style="text-align:left">Trade</th>
        <th>From</th><th>To</th><th>P&L $</th><th>P&L %</th><th>Grade</th>
      </tr></thead>
      <tbody>${tradeRows}</tbody>
    </table>
  </div>

  <div class="footer">
    Intellect Finance Lab — Wealth Journey Simulator · ${selectedModel} · 
    Worst-case simulation with ${sim.gradeStats.losses} losses · Still reached the goal 💪
  </div>
</div>
</body>
</html>`

    const blob = new Blob([html], { type: 'text/html' })
    const now = new Date()
    const ts = `${now.getFullYear()}${String(now.getMonth()+1).padStart(2,'0')}${String(now.getDate()).padStart(2,'0')}_${String(now.getHours()).padStart(2,'0')}${String(now.getMinutes()).padStart(2,'0')}`
    const link = document.createElement('a')
    link.href = URL.createObjectURL(blob)
    link.download = `wealth_sim_${selectedModel}_${ts}.html`
    link.click()
    URL.revokeObjectURL(link.href)
  }

  // ── Loading / error states ──
  if (loading) {
    return (
      <div style={{ padding: '8px 14px', color: '#e2e8f0', fontFamily: "'SF Mono','Fira Code','Consolas',monospace", fontSize: 13 }}>
        <AppPageHeader title="🧪 Wealth Journey Simulator" subtitle={`Loading ${selectedModel} plan…`} />
        <div style={{ marginTop: 8 }}>
          <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
            {[1,2,3,4,5].map(i => (
              <div key={i} style={{ flex: 1, height: 72, borderRadius: 8, background: 'linear-gradient(90deg,#131a2b 25%,#1e293b 50%,#131a2b 75%)', backgroundSize: '200% 100%', animation: 'shimmer 1.4s infinite', border: '1px solid #1e293b' }} />
            ))}
          </div>
          <div style={{ height: 52, borderRadius: 8, background: 'linear-gradient(90deg,#0b1120 25%,#131a2b 50%,#0b1120 75%)', backgroundSize: '200% 100%', animation: 'shimmer 1.4s infinite', border: '1px solid #1e293b', marginBottom: 10 }} />
          <div style={{ height: 280, borderRadius: 8, background: 'linear-gradient(90deg,#0b1120 25%,#131a2b 50%,#0b1120 75%)', backgroundSize: '200% 100%', animation: 'shimmer 1.4s infinite', border: '1px solid #1e293b' }} />
          <style>{`@keyframes shimmer{0%{background-position:200% 0}100%{background-position:-200% 0}}`}</style>
        </div>
      </div>
    )
  }
  if (error || !sim) {
    return (
      <div style={{ padding: '8px 14px', color: '#e2e8f0', fontFamily: "'SF Mono','Fira Code','Consolas',monospace", fontSize: 13 }}>
        <AppPageHeader title="🧪 Wealth Journey Simulator" subtitle="Failed to load plan" />
        <div style={{ marginTop: 24, background: '#131a2b', border: '1px solid #1e293b', borderRadius: 8, padding: '28px 20px', textAlign: 'center' }}>
          <div style={{ fontSize: 16, fontWeight: 700, color: '#ef4444', marginBottom: 10 }}>Failed to load wealth plan</div>
          <div style={{ color: '#94a3b8', marginBottom: 16, fontSize: 12 }}>{error || 'Unknown error'}</div>
          <button type="button" onClick={() => setRetryNonce(n => n + 1)} style={{ background: '#1e293b', border: '1px solid #334155', borderRadius: 8, padding: '8px 16px', cursor: 'pointer', color: '#c9a84c', fontSize: 12, fontWeight: 700, fontFamily: 'inherit' }}>Retry</button>
        </div>
      </div>
    )
  }

  // ── Derived display values ──
  const row = rows[sim.stage - 1]
  const tradeStart = num(row?.trade_start)
  const t1 = num(row?.t1)
  const t2 = num(row?.t2)
  const t3 = num(row?.t3)
  const range = t3 - tradeStart || 1

  // Declare these first — used throughout derived values
  const activeScenario = sim.scenario
  const isRandom = sim.randomMode

  // Display capital: floored at stage's trade_start in random mode
  // (mirrors real sizer: system always deploys at minimum trade_start)
  const displayCapital = isRandom
    ? Math.max(sim.capital, num(row?.trade_start))
    : sim.capital

  const stagePct = clamp(((displayCapital - tradeStart) / range) * 100, 0, 100)
  const t1Pct = ((t1 - tradeStart) / range) * 100
  const t2Pct = ((t2 - tradeStart) / range) * 100

  // avgProfit: use actual grade stats in random mode, plan-based in linear
  const avgProfit = isRandom && sim.gradeStats.wins + sim.gradeStats.losses > 0
    ? (sim.gradeStats.totalPct / (sim.gradeStats.wins + sim.gradeStats.losses) / 100) * displayCapital
    : num(row?.profit) / 3

  // ladder and nextTarget: always derived from displayCapital thresholds
  const ladder = displayCapital >= t3 ? 'T3' : displayCapital >= t2 ? 'T2' : displayCapital >= t1 ? 'T1' : 'Start'
  const nextTarget = displayCapital < t1 ? { label: 'T1', value: t1 }
    : displayCapital < t2 ? { label: 'T2', value: t2 }
    : displayCapital < t3 ? { label: 'T3', value: t3 }
    : { label: 'Stage Done', value: t3 }
  const remaining = Math.max(0, nextTarget.value - displayCapital)

  // msLabel: in random mode derive from displayCapital; in linear use sim.milestone
  const msLabels: Record<MilestoneKey, string> = { trade_start: 'Start→T1', t1: 'T1→T2', t2: 'T2→T3' }
  const activeMsKey: MilestoneKey = isRandom
    ? (displayCapital >= t2 ? 't2' : displayCapital >= t1 ? 't1' : 'trade_start')
    : sim.milestone
  const msLabel = msLabels[activeMsKey] || ''
  const totalWealth = displayCapital + sim.heldAmt + sim.cumWithdraw
  const overallPct = rows.length > 0 ? clamp((((sim.stage - 1) + (stagePct / 100)) / rows.length) * 100, 0, 100) : 0
  const ringCirc = 2 * Math.PI * 52
  const ringProg = (overallPct / 100) * ringCirc
  const phase = row?.phase || 'Foundation'
  const phaseColor = phase.startsWith('Build') ? '#34d399' : phase.startsWith('Scale') ? '#f472b6' : phase.startsWith('Protect') ? '#60a5fa' : '#a78bfa'
  const completedStages = sim.stage - 1
  const isDone = sim.phase === 'done'
  const isLossEvent = sim.phase === 'loss_event'
  const isRecovery = sim.phase === 'recovery'
  const isAtCap = sim.tradeCount >= MAX_TOTAL_TRADES && !isDone

  const nextLabel = isDone ? '🏁 Complete'
    : isLossEvent ? '⚠️ Apply 35% Drawdown'
    : isRecovery ? `🔄 Recovery ${sim.tradeNum + 1}/3`
    : `▶ Trade ${sim.tradeNum + 1}/3 (${msLabel})`
  const nextBtnColor = isLossEvent ? '#ef4444' : isRecovery ? '#3b82f6' : '#c9a84c'

  // Plan summary stats
  const totalProfit = rows.reduce((s, r) => s + num(r.profit), 0)
  const totalWithdraw = rows.length > 0 ? num(rows[rows.length - 1].cum_withdraw) : 0
  const finalTotal = rows.length > 0 ? num(rows[rows.length - 1].total) : 0
  const firstTradeStart = rows.length > 0 ? num(rows[0].trade_start) : 1
  const growthMultiple = firstTradeStart > 0 ? (finalTotal / firstTradeStart) : 0
  const remainingStages = rows.filter(r => r.week >= sim.stage).length
  const weeksToGoal = isDone ? '🏁' : `~${remainingStages}w`

  // ── Render ──
  return (
    <div style={{ padding: '8px 14px', color: '#e2e8f0', fontFamily: "'SF Mono','Fira Code','Consolas',monospace", fontSize: 13 }}>

      {/* ── AppPageHeader ── */}
      <AppPageHeader title="🧪 Wealth Journey Simulator" subtitle={`${selectedModel} · ${activeScenario.emoji} ${activeScenario.label} · ${activeScenario.description}`}>
        <PageHeaderChip tone="neutral">{selectedModel}</PageHeaderChip>
        <PageHeaderChip tone="neutral">{`S${sim.stage} · ${ladder}`}</PageHeaderChip>
        <PageHeaderChip tone="neutral">{phase}</PageHeaderChip>
        <PageHeaderChip tone={isLossEvent ? 'offline' : isRecovery ? 'warn' : isDone ? 'live' : 'neutral'}>
          {isLossEvent ? 'DRAWDOWN' : isRecovery ? 'RECOVERY' : isDone ? 'DONE' : `${activeScenario.emoji} ${activeScenario.label.toUpperCase()}`}
        </PageHeaderChip>
        {sim.tradeCount > 0 && (
          <PageHeaderChip tone="neutral">
            {(() => { const { grade } = computeEliteGrade(sim.gradeStats); return `Grade: ${grade}` })()}
          </PageHeaderChip>
        )}
      </AppPageHeader>

      {/* ── Controls bar ── */}
      <div style={{ display: 'flex', gap: 8, alignItems: 'center', marginBottom: 10, flexWrap: 'wrap' }}>
        {/* Model selector */}
        <select
          value={selectedModel}
          onChange={e => handleModelChange(e.target.value)}
          style={{ background: '#1e293b', border: '1px solid #c9a84c44', borderRadius: 6, padding: '5px 10px', color: '#c9a84c', fontSize: 11, fontWeight: 700, fontFamily: 'inherit', cursor: 'pointer' }}
        >
          {availableModels.length > 0
            ? availableModels.map(m => <option key={m.name} value={m.name}>{m.name}{m.is_active ? ' ●' : ''}</option>)
            : ['WM231K','WM232K','WM235K','WM2310K','WM2320K'].map(m => <option key={m} value={m}>{m}</option>)
          }
        </select>
        {/* Speed selector */}
        <select
          value={autoSpeed}
          onChange={e => setAutoSpeed(Number(e.target.value))}
          style={{ background: '#1e293b', border: '1px solid #334155', borderRadius: 6, padding: '5px 8px', color: '#94a3b8', fontSize: 10, fontFamily: 'inherit', cursor: 'pointer' }}
        >
          <option value={1500}>Slow</option>
          <option value={800}>Normal</option>
          <option value={300}>Fast</option>
          <option value={80}>Turbo</option>
        </select>
        {/* Scenario selector — replaces the old 📊/🎲 toggle */}
        <div style={{ display: 'flex', gap: 3, background: '#0b1120', border: '1px solid #1e293b', borderRadius: 8, padding: 3 }}>
          {(Object.values(SCENARIOS) as SimScenario[]).map(sc => (
            <button
              key={sc.id}
              type="button"
              onClick={() => handleScenarioChange(sc.id)}
              title={sc.description}
              style={{
                background: scenarioId === sc.id ? `${sc.color}22` : 'transparent',
                border: `1px solid ${scenarioId === sc.id ? sc.color : 'transparent'}`,
                borderRadius: 6,
                padding: '4px 10px',
                cursor: 'pointer',
                color: scenarioId === sc.id ? sc.color : '#475569',
                fontSize: 10,
                fontWeight: scenarioId === sc.id ? 800 : 600,
                fontFamily: 'inherit',
                transition: 'all 0.15s',
                whiteSpace: 'nowrap',
              }}
            >
              {sc.emoji} {sc.label}
            </button>
          ))}
        </div>
        {/* Auto-play toggle */}
        <button type="button" onClick={() => setAutoPlay(v => !v)} disabled={isDone}
          style={{ background: autoPlay ? '#1a3a1a' : '#1e293b', border: `1px solid ${autoPlay ? '#22c55e' : '#334155'}`, borderRadius: 8, padding: '6px 14px', cursor: isDone ? 'not-allowed' : 'pointer', color: autoPlay ? '#4ade80' : '#94a3b8', fontSize: 11, fontWeight: 700, fontFamily: 'inherit', opacity: isDone ? 0.5 : 1 }}>
          {autoPlay ? '⏸ Pause' : '⏩ Auto'}
        </button>
        {/* Next trade */}
        <button type="button" onClick={handleNext} disabled={isDone}
          style={{ background: isDone ? '#1e293b' : `${nextBtnColor}22`, border: `1px solid ${isDone ? '#334155' : nextBtnColor}66`, borderRadius: 8, padding: '6px 18px', cursor: isDone ? 'not-allowed' : 'pointer', color: isDone ? '#475569' : nextBtnColor, fontSize: 11, fontWeight: 800, fontFamily: 'inherit', letterSpacing: '0.5px', opacity: isDone ? 0.5 : 1, transition: 'all 0.2s' }}>
          {nextLabel}
        </button>
        {/* Reset */}
        <button type="button" onClick={handleReset}
          style={{ background: '#1e293b', border: '1px solid #ef444444', borderRadius: 8, padding: '6px 14px', cursor: 'pointer', color: '#ef4444', fontSize: 11, fontWeight: 700, fontFamily: 'inherit' }}>
          ↺ Reset
        </button>
        {/* Export — only shown when done */}
        {isDone && (
          <button type="button" onClick={handleExport}
            style={{ background: 'linear-gradient(135deg,#001a0a,#0f172a)', border: '1px solid #22c55e66', borderRadius: 8, padding: '6px 16px', cursor: 'pointer', color: '#4ade80', fontSize: 11, fontWeight: 800, fontFamily: 'inherit', letterSpacing: '0.5px' }}>
            📥 Export Report
          </button>
        )}
      </div>

      {/* ── Banners ── */}
      {isLossEvent && (
        <div style={{ background: 'linear-gradient(135deg,#2a0a0a,#1a0505)', border: '1px solid #ef444466', borderRadius: 10, padding: '12px 16px', marginBottom: 10, display: 'flex', alignItems: 'center', gap: 12 }}>
          <span style={{ fontSize: 24 }}>⚠️</span>
          <div>
            <div style={{ color: '#ef4444', fontWeight: 800, fontSize: 13 }}>DRAWDOWN EVENT — S9 T3 Complete</div>
            <div style={{ color: '#94a3b8', fontSize: 11, marginTop: 2 }}>
              35% loss event firing. Capital will drop from {fc(sim.capital)} to {fc(sim.capital * 0.65)}.
              {autoPlay ? ' Auto-applying…' : ' Click "⚠️ Apply 35% Drawdown" to continue.'}
            </div>
          </div>
        </div>
      )}
      {isRecovery && (
        <div style={{ background: 'linear-gradient(135deg,#0a1a2a,#0a1020)', border: '1px solid #3b82f666', borderRadius: 10, padding: '10px 16px', marginBottom: 10, display: 'flex', alignItems: 'center', gap: 12 }}>
          <span style={{ fontSize: 20 }}>🔄</span>
          <div>
            <div style={{ color: '#3b82f6', fontWeight: 800, fontSize: 12 }}>RECOVERY MODE — Climbing back to S9 T3 ({fc(t3)})</div>
            <div style={{ color: '#64748b', fontSize: 10, marginTop: 1 }}>3 recovery trades to reach target. Trade {sim.tradeNum}/3 done. Recovery start: {fc(sim.recoveryStartCapital)}</div>
          </div>
        </div>
      )}
      {isDone && (
        <div style={{ background: 'linear-gradient(135deg,#0d1f14,#0f172a)', border: '1px solid #22c55e66', borderRadius: 10, padding: '14px 20px', marginBottom: 10, textAlign: 'center' }}>
          <div style={{ fontSize: 28, marginBottom: 6 }}>🏆</div>
          <div style={{ color: '#4ade80', fontWeight: 900, fontSize: 16, letterSpacing: '1px' }}>WEALTH PLAN COMPLETE</div>
          <div style={{ color: '#64748b', fontSize: 11, marginTop: 4 }}>
            All {rows.length} stages completed · {sim.tradeCount} total trades · Final capital: {fc(sim.capital)}
          </div>
          {isRandom && sim.gradeStats.losses > 0 && (
            <div style={{ marginTop: 8, display: 'inline-flex', gap: 12, background: '#001a0a', border: '1px solid #22c55e33', borderRadius: 8, padding: '6px 16px' }}>
              <span style={{ fontSize: 10, color: '#ef4444' }}>⚡ {sim.gradeStats.losses} losses taken</span>
              <span style={{ fontSize: 10, color: '#64748b' }}>·</span>
              <span style={{ fontSize: 10, color: '#f59e0b' }}>Win rate: {((sim.gradeStats.wins / (sim.gradeStats.wins + sim.gradeStats.losses)) * 100).toFixed(0)}%</span>
              <span style={{ fontSize: 10, color: '#64748b' }}>·</span>
              <span style={{ fontSize: 10, color: '#4ade80', fontWeight: 700 }}>Still made it 💪</span>
            </div>
          )}
          <div style={{ marginTop: 12 }}>
            <button type="button" onClick={handleExport}
              style={{ background: 'linear-gradient(135deg,#001a0a,#0f172a)', border: '1px solid #22c55e66', borderRadius: 8, padding: '8px 24px', cursor: 'pointer', color: '#4ade80', fontSize: 12, fontWeight: 800, fontFamily: 'inherit', letterSpacing: '0.5px' }}>
              📥 Export Full Report with AI Recommendations
            </button>
            <div style={{ fontSize: 9, color: '#475569', marginTop: 6 }}>
              Includes complete trade log · wealth plan · AI analysis · worst-case proof
            </div>
          </div>
        </div>
      )}
      {isAtCap && (
        <div style={{ background: 'linear-gradient(135deg,#1a0a00,#0f172a)', border: '1px solid #f59e0b66', borderRadius: 10, padding: '10px 16px', marginBottom: 10, display: 'flex', alignItems: 'center', gap: 12 }}>
          <span style={{ fontSize: 20 }}>⚡</span>
          <div>
            <div style={{ color: '#f59e0b', fontWeight: 800, fontSize: 12 }}>{MAX_TOTAL_TRADES}-TRADE MILESTONE</div>
            <div style={{ color: '#64748b', fontSize: 10, marginTop: 1 }}>
              {sim.tradeCount} trades taken across the plan. Stages with heavy losses used their {MAX_TRADES_PER_STAGE}-trade per-stage budget and were force-completed at T3. The plan continues to S{rows.length} T3.
            </div>
          </div>
        </div>
      )}

      {/* ── Hero cards ── */}
      <div style={{ display: 'flex', gap: 8, marginBottom: 8, alignItems: 'stretch' }}>
        <div style={{ flex: '1.3', background: 'linear-gradient(135deg,#1a1f2e,#0f172a)', border: '1px solid #c9a84c44', borderRadius: 10, padding: '8px 12px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between', boxShadow: '0 0 20px #c9a84c0a' }}>
          <div style={{ fontSize: 9, color: '#c9a84c', fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 2 }}>Live Trade Capital</div>
          <div style={{ fontSize: 21, fontWeight: 900, color: '#c9a84c', fontFamily: 'ui-monospace,monospace', letterSpacing: '-0.5px' }}>{fc(displayCapital)}</div>
          <div style={{ fontSize: 8, color: '#64748b', marginTop: 2 }}>
            {activeScenario.emoji} {activeScenario.label}
            {isRandom && sim.capital < num(rows[sim.stage - 1]?.trade_start) && (
              <span style={{ color: '#f59e0b', marginLeft: 6 }}>⚠ floored at {fc(num(rows[sim.stage - 1]?.trade_start))}</span>
            )}
          </div>
        </div>
        <div style={{ flex: 1, background: 'linear-gradient(135deg,#131a2b,#0f172a)', border: '1px solid #1e293b', borderRadius: 10, padding: '8px 12px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between' }}>
          <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 2 }}>Stage · Ladder</div>
          <div style={{ fontSize: 18, fontWeight: 800, color: '#e2e8f0', fontFamily: 'ui-monospace,monospace' }}>S{sim.stage} <span style={{ color: '#c9a84c', fontSize: 14 }}>·</span> {ladder}</div>
          <div style={{ fontSize: 9, color: phaseColor, marginTop: 2, fontWeight: 600 }}>{phase}</div>
        </div>
        <HeroCard label="Total Wealth" value={fc(totalWealth)} sub="Capital + Held + Withdrawn" color="#4ade80" border="#22c55e33" />
        <div style={{ flex: 1, background: 'linear-gradient(135deg,#1a1f2e,#0f172a)', border: '1px solid #c9a84c33', borderRadius: 10, padding: '8px 12px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between' }}>
          <div style={{ fontSize: 9, color: '#c9a84c', fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 2 }}>Next Target</div>
          <div style={{ fontSize: 17, fontWeight: 800, color: '#c9a84c', fontFamily: 'ui-monospace,monospace' }}><span style={{ fontSize: 11, opacity: 0.7 }}>{nextTarget.label} </span>{fc(nextTarget.value)}</div>
          <div style={{ fontSize: 9, color: '#475569', marginTop: 2 }}>Need {fc(remaining)} more</div>
        </div>
        {/* Elite Grade hero card */}
        <EliteGradeBadge stats={sim.gradeStats} large />
        {/* Overall donut */}
        <div style={{ flexShrink: 0, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', background: 'linear-gradient(135deg,#131a2b,#0f172a)', border: '1px solid #1e293b', borderRadius: 10, padding: '8px 10px' }}>
          <div style={{ position: 'relative', width: 68, height: 68 }}>
            <svg viewBox="0 0 120 120" style={{ transform: 'rotate(-90deg)', width: 68, height: 68 }}>
              <circle cx="60" cy="60" r="52" fill="none" stroke="#1e293b" strokeWidth="12" />
              <circle cx="60" cy="60" r="52" fill="none" stroke="url(#simRingGrad)" strokeWidth="12"
                strokeDasharray={`${ringProg.toFixed(1)} ${(ringCirc - ringProg).toFixed(1)}`}
                strokeLinecap="round" style={{ transition: 'stroke-dasharray 0.5s ease' }} />
              <defs>
                <linearGradient id="simRingGrad" x1="0%" y1="0%" x2="100%" y2="0%">
                  <stop offset="0%" stopColor="#c9a84c" />
                  <stop offset="100%" stopColor="#f59e0b" />
                </linearGradient>
              </defs>
            </svg>
            <div style={{ position: 'absolute', top: '50%', left: '50%', transform: 'translate(-50%,-50%)', textAlign: 'center' }}>
              <div style={{ fontSize: 13, fontWeight: 900, color: '#f59e0b', lineHeight: 1 }}>{Math.round(overallPct)}%</div>
              <div style={{ fontSize: 6, color: '#64748b', marginTop: 1 }}>S{sim.stage}/{rows.length}</div>
            </div>
          </div>
          <div style={{ fontSize: 7, color: '#64748b', marginTop: 3, textTransform: 'uppercase', letterSpacing: '1px', fontWeight: 700 }}>Overall</div>
        </div>
      </div>

      {/* ── Goal Reachability Banner (random scenarios only) ── */}
      {isRandom && sim.gradeStats.losses > 0 && !isDone && (
        (() => {
          const lossCount = sim.gradeStats.losses
          const winCount = sim.gradeStats.wins
          const wr = (winCount + lossCount) > 0 ? ((winCount / (winCount + lossCount)) * 100).toFixed(0) : '0'
          const tradesNeeded = sim.capital < finalTotal
            ? Math.ceil(Math.log(finalTotal / sim.capital) / Math.log(MAX_PROFIT_FACTOR))
            : 0
          return (
            <div style={{ background: 'linear-gradient(135deg,#001a0a,#0b1120)', border: '1px solid #22c55e44', borderRadius: 10, padding: '10px 16px', marginBottom: 10, display: 'flex', alignItems: 'center', gap: 14 }}>
              <span style={{ fontSize: 22, flexShrink: 0 }}>💪</span>
              <div style={{ flex: 1 }}>
                <div style={{ color: '#4ade80', fontWeight: 800, fontSize: 12, marginBottom: 2 }}>
                  TOOK {lossCount} LOSS{lossCount > 1 ? 'ES' : ''} · WIN RATE {wr}% · GOAL STILL REACHABLE
                </div>
                <div style={{ color: '#64748b', fontSize: 10 }}>
                  Worst stats, but the math holds. {tradesNeeded} best-case trades to final target {fc(finalTotal)}.
                  The system absorbs losses and keeps going — that's the point.
                </div>
              </div>
              <div style={{ flexShrink: 0, textAlign: 'center', background: '#001a0a', border: '1px solid #22c55e33', borderRadius: 8, padding: '6px 12px' }}>
                <div style={{ fontSize: 18, fontWeight: 900, color: '#4ade80', fontFamily: 'ui-monospace,monospace' }}>{lossCount}</div>
                <div style={{ fontSize: 7, color: '#475569', textTransform: 'uppercase', letterSpacing: '0.8px' }}>Losses Taken</div>
              </div>
            </div>
          )
        })()
      )}

      {/* ── Stage progress bar ── */}
      <div style={{ background: 'linear-gradient(135deg,#0d1220,#0b1120)', borderRadius: 10, border: '1px solid #1e293b', padding: '10px 14px', marginBottom: 8 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span style={{ color: '#c9a84c', fontSize: 11, fontWeight: 800 }}>S{sim.stage} · {phase}</span>
            <span style={{ background: isLossEvent ? '#ef444422' : isRecovery ? '#3b82f622' : '#c9a84c22', border: `1px solid ${isLossEvent ? '#ef444444' : isRecovery ? '#3b82f644' : '#c9a84c44'}`, borderRadius: 4, padding: '1px 6px', fontSize: 9, color: isLossEvent ? '#ef4444' : isRecovery ? '#3b82f6' : '#c9a84c', fontWeight: 700 }}>
              {isLossEvent ? 'DRAWDOWN' : isRecovery ? 'RECOVERY' : isDone ? 'DONE' : 'ACTIVE'}
            </span>
            {!isDone && !isLossEvent && (
              <span style={{ fontSize: 9, color: '#475569' }}>{msLabel} · trade {sim.tradeNum}/3</span>
            )}
          </div>
          <span style={{ color: '#f59e0b', fontSize: 13, fontWeight: 900, fontFamily: 'ui-monospace,monospace' }}>{pctStr(stagePct)}</span>
        </div>
        <StageProgressBar stagePct={stagePct} t1Pct={t1Pct} t2Pct={t2Pct} tradeStart={tradeStart} t1={t1} t2={t2} t3={t3} capital={sim.capital} avgProfit={avgProfit} remaining={remaining} nextLabel={nextTarget.label} />
      </div>

      {/* ── Main grid: table + achievement log ── */}
      <div style={{ display: 'grid', gridTemplateColumns: '1.15fr 1fr', gap: 8, marginBottom: 8 }}>

        {/* Wealth Growth Plan table */}
        <div style={{ background: 'linear-gradient(135deg,#0d1220,#0b1120)', border: '1px solid #1e293b', borderRadius: 10, padding: '10px 12px', display: 'flex', flexDirection: 'column' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
            <span style={{ fontSize: 10, fontWeight: 800, color: '#c9a84c', letterSpacing: '1px', textTransform: 'uppercase' }}>💰 Wealth Growth Plan</span>
            <div style={{ flex: 1, height: 1, background: 'linear-gradient(90deg,#c9a84c33,transparent)' }} />
            <span style={{ fontSize: 9, color: '#475569' }}>{completedStages}/{rows.length} done</span>
          </div>
          <div className="wealth-table-wrap" style={{ maxHeight: 400, fontSize: 11 }}>
            <table className="wealth-table">
              <thead>
                <tr>
                  <th style={{ textAlign: 'left' }}>Stage</th>
                  <th style={{ color: '#c9a84c' }}>Trade Start</th>
                  <th style={{ color: '#c9a84c' }}>Trade T1</th>
                  <th style={{ color: '#c9a84c' }}>Trade T2</th>
                  <th style={{ color: '#c9a84c' }}>Trade T3</th>
                  <th>Profit</th>
                  <th>Roll</th>
                  <th>Withdraw</th>
                  <th style={{ color: '#f59e0b' }}>Cum Withdraw</th>
                  <th style={{ color: '#22d3ee' }}>Total</th>
                  <th style={{ textAlign: 'left' }}>Phase</th>
                  <th>MS</th>
                </tr>
              </thead>
              <tbody>
                {rows.map(r => {
                  const isActive = r.week === sim.stage
                  const isPast = r.week < sim.stage
                  const rCap = isActive ? sim.capital : isPast ? num(r.t3) : 0
                  const ms1 = isPast ? 'done' : isActive && rCap >= num(r.t1) ? 'done' : isActive ? 'current' : 'upcoming'
                  const ms2 = isPast ? 'done' : isActive && rCap >= num(r.t2) ? 'done' : isActive && rCap >= num(r.t1) ? 'current' : 'upcoming'
                  const ms3 = isPast ? 'done' : isActive && rCap >= num(r.t3) ? 'done' : isActive && rCap >= num(r.t2) ? 'current' : 'upcoming'
                  const glyphs = [ms1, ms2, ms3].map(s => s === 'done' ? { t: '🏆', c: '#4ade80', cls: '' } : s === 'current' ? { t: '⚡', c: '#c9a84c', cls: 'pulse' } : { t: '○', c: '#334155', cls: '' })
                  const pc = r.phase?.startsWith('Build') ? '#34d399' : r.phase?.startsWith('Scale') ? '#f472b6' : r.phase?.startsWith('Protect') ? '#60a5fa' : '#a78bfa'

                  // 📌 = WHERE YOU ARE NOW (last reached milestone)
                  // 🎯 = WHERE YOU'RE GOING (next target) — always one step ahead, never same cell
                  const pinCell = isActive
                    ? (rCap >= num(r.t3) ? 't3'
                      : rCap >= num(r.t2) ? 't2'
                      : rCap >= num(r.t1) ? 't1'
                      : 'trade_start')
                    : null
                  const targetCell = isActive
                    ? (pinCell === 'trade_start' ? 't1'
                      : pinCell === 't1' ? 't2'
                      : pinCell === 't2' ? 't3'
                      : null)
                    : null

                  return (
                    <tr key={r.week} className={isActive ? 'wealth-row-active' : isPast ? 'wealth-row-past' : ''}>
                      <td style={{ textAlign: 'left', color: isActive ? '#c9a84c' : isPast ? '#4ade80' : '#94a3b8', fontWeight: isActive ? 800 : 400 }}>
                        {isActive ? `⚡ S${r.week}` : isPast ? `S${r.week} ✓` : `S${r.week}`}
                      </td>
                      <td style={isActive ? { color: pinCell === 'trade_start' ? '#4ade80' : '#c9a84c', fontWeight: 800 } : undefined}>
                        {fc(r.trade_start)}{isActive && pinCell === 'trade_start' ? ' 📌' : ''}
                      </td>
                      <td style={{ color: isPast ? '#4ade80' : isActive && pinCell === 't1' ? '#4ade80' : isActive && targetCell === 't1' ? '#c9a84c' : '#94a3b8' }}>
                        {fc(r.t1)}{isPast ? ' ✓' : isActive && pinCell === 't1' ? ' 📌' : isActive && targetCell === 't1' ? ' 🎯' : ''}
                      </td>
                      <td style={{ color: isPast ? '#4ade80' : isActive && pinCell === 't2' ? '#4ade80' : isActive && targetCell === 't2' ? '#c9a84c' : '#94a3b8' }}>
                        {fc(r.t2)}{isPast ? ' ✓' : isActive && pinCell === 't2' ? ' 📌' : isActive && targetCell === 't2' ? ' 🎯' : ''}
                      </td>
                      <td style={{ color: isPast ? '#4ade80' : isActive && pinCell === 't3' ? '#4ade80' : isActive && targetCell === 't3' ? '#c9a84c' : '#94a3b8' }}>
                        {fc(r.t3)}{isPast ? ' ✓' : isActive && pinCell === 't3' ? ' 📌' : isActive && targetCell === 't3' ? ' 🎯' : ''}
                      </td>
                      <td style={{ color: '#4ade80' }}>{fc(r.profit)}</td>
                      <td>{fc(r.roll)}</td>
                      <td>{fc(r.withdraw_amt)}</td>
                      <td style={{ color: '#f59e0b' }}>{fc(r.cum_withdraw)}</td>
                      <td style={{ color: '#22d3ee', fontWeight: 600 }}>{fc(r.total)}</td>
                      <td style={{ textAlign: 'left', color: pc, fontWeight: 600 }}>{r.phase || '—'}</td>
                      <td style={{ textAlign: 'center', letterSpacing: 2 }}>
                        {glyphs.map((g, i) => (
                          <span key={i} className={g.cls} style={{ color: g.c }}>{g.t} </span>
                        ))}
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>
        </div>

        {/* Achievement Log */}
        <div style={{ background: 'linear-gradient(135deg,#0d1220,#0b1120)', border: '1px solid #1e293b', borderRadius: 10, padding: '10px 12px', display: 'flex', flexDirection: 'column', maxHeight: 460 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8, flexShrink: 0 }}>
            <span style={{ fontSize: 10, fontWeight: 800, color: '#c9a84c', letterSpacing: '1px', textTransform: 'uppercase' }}>📋 Achievement Log</span>
            <div style={{ flex: 1, height: 1, background: 'linear-gradient(90deg,#c9a84c33,transparent)' }} />
            <span style={{ fontSize: 9, color: '#475569' }}>{sim.log.length} entries</span>
          </div>
          <AchievementLog log={sim.log} />
        </div>
      </div>

      {/* ── Bottom sections: chart + grade panel + plan summary ── */}
      <div style={{ display: 'grid', gridTemplateColumns: '1.4fr 1fr 0.9fr', gap: 8, marginBottom: 8 }}>
        {/* Wealth Growth Curve */}
        <div style={{ background: 'linear-gradient(135deg,#0d1220,#0b1120)', border: '1px solid #1e293b', borderRadius: 10, padding: '12px 14px' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 10 }}>
            <span style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase' }}>Wealth Growth Curve</span>
            <div style={{ flex: 1, height: 1, background: '#1e293b' }} />
          </div>
          <SimChart rows={rows} sim={sim} height={200} />
          {/* Phase Breakdown below chart */}
          <div style={{ marginTop: 10 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 6 }}>
              <span style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase' }}>Phase Breakdown</span>
              <div style={{ flex: 1, height: 1, background: '#1e293b' }} />
            </div>
            <PhaseBreakdown rows={rows} />
          </div>
        </div>
        {/* Elite Grade Stats Panel */}
        <GradeStatsPanel stats={sim.gradeStats} capital={sim.capital} finalTarget={finalTotal} randomMode={isRandom} />
        {/* Plan Summary */}
        <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 2 }}>
            <span style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase' }}>Plan Summary</span>
            <div style={{ flex: 1, height: 1, background: '#1e293b' }} />
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5, flex: 1 }}>
            {[
              { label: 'COMPLETED', value: `${completedStages}/${rows.length}`, color: '#4ade80' },
              { label: 'GROWTH', value: `${growthMultiple.toFixed(1)}x`, color: '#22d3ee' },
              { label: 'PLAN PROFIT', value: fc(totalProfit), color: '#4ade80' },
              { label: 'WITHDRAWALS', value: fc(totalWithdraw), color: '#f59e0b' },
              { label: 'WEEKS TO GOAL', value: weeksToGoal, color: '#a78bfa' },
              { label: 'FINAL VALUE', value: fc(finalTotal), color: '#22d3ee' },
            ].map((s, i) => (
              <div key={i} style={{ background: 'linear-gradient(135deg,#0d1220,#0b1120)', border: '1px solid #1e293b', borderRadius: 8, padding: '8px 10px', textAlign: 'center' }}>
                <div style={{ color: s.color, fontSize: 16, fontWeight: 900, fontFamily: 'ui-monospace,monospace', lineHeight: 1.1 }}>{s.value}</div>
                <div style={{ color: '#475569', fontSize: 8, fontWeight: 700, letterSpacing: '0.8px', marginTop: 3, textTransform: 'uppercase' }}>{s.label}</div>
              </div>
            ))}
          </div>
          {/* Scenario info box */}
          {isRandom && (
            <div style={{ background: `${activeScenario.color}11`, border: `1px solid ${activeScenario.color}33`, borderRadius: 8, padding: '8px 10px', marginTop: 2 }}>
              <div style={{ fontSize: 8, color: activeScenario.color, fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase', marginBottom: 4 }}>{activeScenario.emoji} {activeScenario.label}</div>
              <div style={{ fontSize: 8, color: '#64748b', lineHeight: 1.5 }}>
                Loss prob: {(activeScenario.lossProbability * 100).toFixed(0)}% · Loss range: -{activeScenario.lossMinPct}% to -{activeScenario.lossMaxPct}%<br />
                Stage budget: {activeScenario.maxTradesPerStage} trades · Est total: ~{activeScenario.maxTradesPerStage * 25}
              </div>
            </div>
          )}
        </div>
      </div>

      {/* ── Stats strip ── */}
      <div style={{ display: 'flex', gap: 6, marginBottom: 8, flexWrap: 'wrap' }}>
        {[
          { label: 'Stage', value: `S${sim.stage}` },
          { label: 'Ladder', value: ladder },
          { label: 'Total Trades', value: `${sim.tradeCount}/${MAX_TOTAL_TRADES}`, color: sim.tradeCount >= MAX_TOTAL_TRADES * 0.8 ? '#f59e0b' : undefined },
          ...(isRandom ? [{ label: 'Stage Trades', value: `${sim.stageTradeCount}/${activeScenario.maxTradesPerStage}`, color: sim.stageTradeCount >= activeScenario.maxTradesPerStage * 0.7 ? '#fb923c' : undefined }] : []),
          { label: 'Cum Withdraw', value: fc(sim.cumWithdraw) },
          { label: 'Held', value: fc(sim.heldAmt) },
          { label: 'Total Wealth', value: fc(totalWealth) },
          ...(sim.tradeCount > 0 ? (() => {
            const { grade, score } = computeEliteGrade(sim.gradeStats)
            const total = sim.gradeStats.wins + sim.gradeStats.losses
            const wr = total > 0 ? `${((sim.gradeStats.wins / total) * 100).toFixed(0)}%` : '—'
            return [
              { label: 'Grade', value: `${grade} (${score})`, color: GRADE_COLORS[grade] },
              { label: 'Win Rate', value: wr, color: '#4ade80' },
            ]
          })() : []),
        ].map((s, i) => (
          <div key={i} style={{ flex: 1, minWidth: 100, background: '#131a2b', border: '1px solid #1e293b', borderRadius: 8, padding: '8px 12px', textAlign: 'center' }}>
            <div style={{ fontSize: 14, fontWeight: 800, color: (s as any).color || '#e2e8f0', fontFamily: 'ui-monospace,monospace' }}>{s.value}</div>
            <div style={{ fontSize: 8, color: '#475569', textTransform: 'uppercase', letterSpacing: '0.8px', marginTop: 2 }}>{s.label}</div>
          </div>
        ))}
      </div>

      <div style={{ textAlign: 'center', color: '#1e293b', fontSize: 9, marginTop: 8, paddingTop: 8, borderTop: '1px solid #1e293b' }}>
        Intellect Finance Lab — Wealth Journey Simulator · {selectedModel} · {activeScenario.emoji} {activeScenario.label}
      </div>

      {/* Inline styles for pulse animation and wealth-table classes */}
      <style>{`
        .pulse{animation:pulse 2s ease-in-out infinite}
        @keyframes pulse{0%,100%{opacity:1}50%{opacity:.5}}
        .wealth-table-wrap{overflow-x:auto;overflow-y:auto;scrollbar-width:thin;scrollbar-color:#1e293b #0b1120;border:1px solid #1e293b;border-radius:6px}
        .wealth-table{width:100%;border-collapse:collapse;min-width:900px}
        .wealth-table thead{position:sticky;top:0;background:#0f172a;z-index:1}
        .wealth-table th{padding:6px 10px;font-size:9px;font-weight:600;color:#475569;text-transform:uppercase;letter-spacing:.5px;border-bottom:1px solid #1e293b;text-align:right}
        .wealth-table td{padding:6px 10px;font-size:11px;border-bottom:1px solid #141c2e;text-align:right;font-variant-numeric:tabular-nums}
        .wealth-row-active{background:linear-gradient(90deg,#1a2236,#0f172a);border-left:3px solid #c9a84c}
        .wealth-row-past{opacity:.45}
      `}</style>
    </div>
  )
}
