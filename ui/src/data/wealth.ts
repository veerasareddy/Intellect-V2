// The Wealth page: the plan ladder against what actually happened, the Plan Statement per stage, capital as separate
// numbers, the journal and the deviations. One schema, one fetch; the owner's commands each return a command id or a reason.
import { z } from 'zod'
import { getJson, postJson, putJson, type ApiResult } from './http'
const currency = z.string().length(3)
const state = z.enum(['done', 'current', 'upcoming'])
const plan = z.object({ plan: z.string(), seed: z.number(), active: z.boolean(), stage: z.number(), sizing_capital: z.number() })
const ladderRow = z.object({
  week: z.number(), start: z.number(), trade_start: z.number(), t1: z.number(), t2: z.number(), t3: z.number(), held_pct: z.string(), held_amt: z.number(),
  profit: z.number(), end_week: z.number(), withdraw: z.number(), roll: z.number(), cum_withdraw: z.number(), total: z.number(), phase: z.string(), notes: z.string(),
  state, milestones: z.tuple([state, state, state]),
  actual: z.object({ in_progress: z.boolean(), start: z.number(), profit: z.number(), withdrawn: z.number(), end: z.number(), variance: z.object({ profit: z.number(), start: z.number() }) }).nullable(),
})
const statement = z.object({
  stage: z.number(), opening_book: z.number(), trade_pnl: z.number(), adjustments: z.number(), withdrawals: z.number(), closing_book: z.number(),
  sizing_credit: z.number(), balances: z.boolean(), postings: z.number(), pending_trades: z.number(),
})
const posting = z.object({
  posting_id: z.string(), ts: z.string(), kind: z.string(), amount: z.number(), ref: z.string().nullable(), trade_id: z.string().nullable(), note: z.string(),
  stage: z.number(), structure: z.enum(['SINGLE', 'SPREAD']).nullable(), lane: z.string().nullable(),
})
const deviation = z.object({
  id: z.string(), kind: z.string(), ts: z.string(), decision_id: z.string(), trade_id: z.string().nullable(), plan: z.string(), currency,
  planned_qty: z.number().nullable(), executed_qty: z.number(), planned_dollars: z.number().nullable(), executed_dollars: z.number(), reason: z.string(),
})
const wealth = z.object({
  generated_at: z.string(), environment: z.string(), currency, plans: z.array(plan), plan: z.string(), seed: z.number(), stage: z.number(), stages: z.number(), level: z.string(),
  capital: z.object({ book: z.number(), sizing_credit: z.number(), sizing_capital: z.number(), broker_buying_power: z.object({ venue: z.string(), amount: z.number().nullable() }) }),
  progress: z.object({
    capital: z.number(), floored: z.boolean(), pct: z.number(), ladder: z.string(), next_target: z.object({ label: z.string(), value: z.number() }), remaining: z.number(), overall_pct: z.number(), phase: z.string(),
  }),
  week: z.object({ pnl: z.number(), trades: z.number(), target: z.number(), grade: z.string(), label: z.string(), pct: z.number(), remaining: z.number() }),
  journey: z.object({ state: z.string().nullable(), detail: z.string() }),
  ladder: z.array(ladderRow),
  statements: z.array(statement),
  phases: z.array(z.object({ phase: z.string(), stages: z.number(), start: z.number(), end: z.number(), profit: z.number(), first_stage: z.number(), last_stage: z.number() })),
  summary: z.object({ stages: z.number(), stages_done: z.number(), growth_multiple: z.number().nullable(), total_profit: z.number(), total_withdrawn: z.number(), final_total: z.number() }),
  journal: z.array(posting),
  deviations: z.array(deviation),
})
const preview = z.object({ plan: z.string(), posting: z.number(), book_after: z.number(), stage_after: z.number(), currency })
const verified = z.object({ plan: z.string(), checks: z.array(z.object({ check: z.string(), ok: z.boolean(), detail: z.string() })) })
const accepted = z.object({ command_id: z.string(), posted: z.string().optional() })
export type Wealth = z.infer<typeof wealth>
export type LadderRow = Wealth['ladder'][number]
export type PlanStatement = Wealth['statements'][number]
export type WealthPosting = Wealth['journal'][number]
export type Deviation = Wealth['deviations'][number]
export type ResetPreview = z.infer<typeof preview>
export type LedgerCheck = z.infer<typeof verified>['checks'][number]
type WealthAccepted = z.infer<typeof accepted>
export type AdjustKind = 'MANUAL_ADJUST' | 'REPAIR' | 'RESET'
export const fetchWealth = (planName: string | null) => getJson(planName === null ? '/api/wealth' : `/api/wealth?plan=${encodeURIComponent(planName)}`, wealth)
export const fetchResetPreview = (planName: string) => getJson(`/api/wealth/reset-preview?plan=${encodeURIComponent(planName)}`, preview)
export const verifyLedger = (planName: string): Promise<ApiResult<z.infer<typeof verified>>> => postJson('/api/wealth/verify', { plan: planName }, verified)
export const withdraw = (planName: string, amount: string, reason: string): Promise<ApiResult<WealthAccepted>> => postJson('/api/wealth/withdrawals', { plan: planName, amount, reason }, accepted)
export const adjust = (planName: string, kind: AdjustKind, amount: string, reason: string): Promise<ApiResult<WealthAccepted>> => postJson('/api/wealth/adjustments', { plan: planName, kind, amount, reason }, accepted)
export const setActivePlan = (planName: string): Promise<ApiResult<WealthAccepted>> => putJson('/api/wealth/active-plan', { plan: planName }, accepted)
