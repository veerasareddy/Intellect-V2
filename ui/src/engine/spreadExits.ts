// The exit levels of an open spread, from its take-profit and stop-loss percentages (14 §3, REQ-SPR-004). Everything the owner
// sees when adjusting them is worked out here, in integer micro-units: the net price each rule triggers at, what the spread
// would then have made or lost, and why a setting is refused. A setting that could never trigger is allowed but warned about.
import { parseContractId } from './contract/contractId'
import type { Instrument } from './contract/instrument'
import { fmtPx, type Px } from './contract/money'
import { instrument } from './fixtures/instruments'
export interface ExitPlan { readonly credit: boolean; readonly netEntry: Px; readonly width: Px }
export interface ExitProblem { readonly field: 'take_profit' | 'stop_loss'; readonly code: string; readonly message: string }
export interface ExitLevels {
  readonly takeProfitNet: Px
  readonly stopLossNet: Px
  /** Result of the whole position when each rule fires, in micro-units. */
  readonly takeProfitPnl: Px
  readonly stopLossPnl: Px
  readonly problems: ExitProblem[]
  readonly warnings: ExitProblem[]
}
const pct = (fraction: number): string => `${String(Math.round(fraction * 100))}%`
/** The result of closing the whole position at `net`: a credit spread gains as the net falls, a debit spread as it rises. */
const pnlAt = (plan: ExitPlan, net: Px, units: number): Px => Math.round((plan.credit ? plan.netEntry - net : net - plan.netEntry) * units)
function takeProfitFindings(plan: ExitPlan, tp: number, tpNet: Px): { problems: ExitProblem[]; warnings: ExitProblem[] } {
  const field = 'take_profit' as const
  if (!(tp > 0) || (plan.credit && tp > 1)) return { problems: [{ field, code: 'INVALID_TAKE_PROFIT', message: plan.credit ? 'Take profit must be above 0% and at most 100% of the credit.' : 'Take profit must be above 0% of the debit paid.' }], warnings: [] }
  if (!plan.credit && plan.width > 0 && tpNet > plan.width) return { problems: [], warnings: [{ field, code: 'TAKE_PROFIT_UNREACHABLE', message: `${pct(tp)} would need the spread to be worth more than its ${fmtPx(plan.width)} width, so it can never trigger.` }] }
  return { problems: [], warnings: [] }
}
function stopLossFindings(plan: ExitPlan, sl: number, slNet: Px): { problems: ExitProblem[]; warnings: ExitProblem[] } {
  const field = 'stop_loss' as const
  if (!(sl > 0) || (!plan.credit && sl > 1)) return { problems: [{ field, code: 'INVALID_STOP_LOSS', message: plan.credit ? 'Stop loss must be above 0% of the credit.' : 'Stop loss must be above 0% and at most 100% of the debit paid.' }], warnings: [] }
  if (plan.credit && slNet > plan.width) return { problems: [], warnings: [{ field, code: 'STOP_LOSS_UNREACHABLE', message: `${pct(sl)} would put the stop at ${fmtPx(slNet)}, above the ${fmtPx(plan.width)} width, so it can never trigger. The most you can lose is reached at expiry.` }] }
  return { problems: [], warnings: [] }
}
/** The trigger levels and results for these percentages (fractions: 0.5 is 50%), and what is wrong with them, if anything. */
export function spreadExitLevels(plan: ExitPlan, tp: number, sl: number, qty: number, multiplier: number): ExitLevels {
  const takeProfitNet = Math.round(plan.credit ? plan.netEntry * (1 - tp) : plan.netEntry * (1 + tp))
  const stopLossNet = Math.round(plan.credit ? plan.netEntry * (1 + sl) : plan.netEntry * (1 - sl))
  const a = takeProfitFindings(plan, tp, takeProfitNet), b = stopLossFindings(plan, sl, stopLossNet)
  const units = qty * multiplier
  return { takeProfitNet, stopLossNet, takeProfitPnl: pnlAt(plan, takeProfitNet, units), stopLossPnl: pnlAt(plan, stopLossNet, units), problems: [...a.problems, ...b.problems], warnings: [...a.warnings, ...b.warnings] }
}
/** True when a spread at `net` has reached its take-profit or its stop-loss level. */
export function exitReached(plan: ExitPlan, tp: number, sl: number, net: Px): 'SPREAD_TAKE_PROFIT' | 'SPREAD_STOP_LOSS' | null {
  if (plan.credit) return net <= plan.netEntry * (1 - tp) ? 'SPREAD_TAKE_PROFIT' : net >= plan.netEntry * (1 + sl) ? 'SPREAD_STOP_LOSS' : null
  return net >= plan.netEntry * (1 + tp) ? 'SPREAD_TAKE_PROFIT' : net <= plan.netEntry * (1 - sl) ? 'SPREAD_STOP_LOSS' : null
}
/** The instrument a spread is on, from its first leg. */
export const spreadInstrument = (plan: { readonly legs: readonly { readonly contract: string }[] }): Instrument => instrument(parseContractId(plan.legs[0]?.contract ?? '').symbol)
