/**
 * Wealth page targeting — which model and environment the operator is looking
 * at, and whether a Reset/Adjust would land on that ladder.
 *
 * The backend has one write-env authority (WealthService._active_write_env =
 * the engine's runtime env) and reports it as system.environment. These pure
 * helpers keep the page and the Controls panel in agreement with it; they do
 * not decide anything the backend decides.
 */
import { postWealthAdjust, postWealthReset } from '../../services/api'

/** Environment whose ladder the page shows: the toggle choice, else the engine's. */
export function resolveViewedEnv(selectedEnv?: string | null, runtimeEnv?: string | null): string {
  return (selectedEnv || runtimeEnv || 'paper').toLowerCase()
}

/** Named reason Reset/Adjust are refused, or null when the write targets the viewed ladder. */
export function wealthWriteBlockedReason(viewedEnv: string, runtimeEnv: string): string | null {
  const viewed = (viewedEnv || '').toLowerCase()
  const runtime = (runtimeEnv || '').toLowerCase()
  if (viewed === runtime) return null
  const v = viewed.toUpperCase()
  const r = runtime.toUpperCase()
  return `Viewing the ${v} ladder, but Reset/Adjust write to the engine's ${r} ladder. Switch the view to ${r} to change it.`
}

/** WS wealth pushes carry the runtime env's ladders only. */
export function shouldApplyWealthPush(viewedEnv?: string | null, runtimeEnv?: string | null): boolean {
  return (viewedEnv || '').toLowerCase() === (runtimeEnv || '').toLowerCase()
}

/** Model a WS push should update: the page's choice, else the model the snapshot shows. */
export function pushTargetModel(selectedModel?: string | null, snapshotModel?: string | null): string | null {
  return selectedModel || snapshotModel || null
}

export interface HeroCapitals {
  /** Working capital the wealth model sizes from (floored to the stage trade_start). */
  sizingCapital: number
  /** Ledger money: current_capital − sizing_credit. Null when sizing_credit is absent (unknown, not 0). */
  bookCapital: number | null
}

export function heroCapitals(
  wealth: { current_capital?: number | null; sizing_credit?: number | null },
  tradeStart: number,
): HeroCapitals {
  const raw = typeof wealth.current_capital === 'number' && Number.isFinite(wealth.current_capital)
    ? wealth.current_capital
    : 0
  return {
    sizingCapital: Math.max(raw, tradeStart),
    bookCapital: typeof wealth.sizing_credit === 'number' ? raw - wealth.sizing_credit : null,
  }
}

export interface TargetedSnapshot<R> {
  /** Named reason the snapshot's numbers do not belong to the targeted model, else null. */
  staleReason: string | null
  /** Snapshot capital, or null while it belongs to another model. */
  currentCapital: number | null
  /** Snapshot plan rows, or [] while they belong to another model. */
  rows: R[]
}

/**
 * The Controls panel's numbers come from the page snapshot. After a model
 * switch that snapshot still belongs to the previous model until the refetch
 * lands (indefinitely if it fails), so its capital and rows are withheld and
 * the reason named until the snapshot's model equals the targeted one.
 */
export function targetedSnapshot<R>(
  snapshotModel: string | null | undefined,
  targetModel: string,
  currentCapital: number | null,
  rows: R[],
): TargetedSnapshot<R> {
  if (snapshotModel && snapshotModel === targetModel) {
    return { staleReason: null, currentCapital, rows }
  }
  const showing = snapshotModel ? `the page still shows ${snapshotModel}'s numbers` : 'no snapshot is loaded yet'
  return {
    staleReason: `Waiting for ${targetModel}'s snapshot: ${showing}. Reset/Adjust unlock once it arrives.`,
    currentCapital: null,
    rows: [],
  }
}

export interface ResetPreview {
  from: number
  to: number
  delta: number
}

/**
 * What a Reset writes: capital → week-1 trade_start (falling back to the first
 * plan row), the same rule as wealth_service.reset_wealth_state.
 */
export function buildResetPreview(
  currentCapital: number | null | undefined,
  rows: Array<{ week: number; trade_start?: number | null }>,
): ResetPreview | null {
  if (typeof currentCapital !== 'number' || !Number.isFinite(currentCapital) || rows.length === 0) return null
  const week1 = rows.find(r => r.week === 1) || rows[0]
  const to = Number(week1.trade_start || 0)
  return { from: currentCapital, to, delta: to - currentCapital }
}

export interface WealthOpApi {
  postWealthReset: typeof postWealthReset
  postWealthAdjust: typeof postWealthAdjust
}

/** Send a Reset/Adjust for exactly the targeted model. */
export function submitWealthOp(
  req: { op: 'reset' | 'adjust'; model: string; week?: number; milestone?: string },
  api: WealthOpApi = { postWealthReset, postWealthAdjust },
) {
  if (req.op === 'reset') return api.postWealthReset(req.model)
  return api.postWealthAdjust(req.model, req.week ?? 1, req.milestone ?? 'trade_start')
}
