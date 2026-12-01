// One condition over one chart's completed bars (12 §9.2, REQ-STU-004): the series of PASS, FAIL and SKIP the evaluator reads. A bar before the rule's warm-up is SKIP, and so
// is any bar the indicator has no value for; a rule the engine cannot judge on this chart at all is named, never guessed.
import type { Bar } from '../indicators'
import { warmupOf } from './catalogue'
import { isSkipped, type Builder, type Params, type Skipped, type Tri } from './ruleKit'
import { MOMENTUM_RULES } from './rulesMomentum'
import { PRICE_RULES } from './rulesPrice'

const TREND_DECISION: Skipped = { skip: 'NOT_BUILT: the multi-timeframe trend decision is not built into the simulator, so this condition cannot be judged yet.' }
const BUILDERS: Readonly<Record<string, Builder>> = { ...PRICE_RULES, ...MOMENTUM_RULES, trend_decision: () => TREND_DECISION }
export interface RuleSeries { readonly values: readonly Tri[]; readonly warmup: number }
/** The result on every bar, aligned to `bars`, or the reason the rule cannot be judged on this chart. Causal: a bar's result never uses a later bar. */
export function ruleSeries(type: string, params: Params, bars: Bar[]): RuleSeries | Skipped {
  const build = BUILDERS[type]
  if (build === undefined) return { skip: `RULE_UNSUPPORTED: the engine does not know a condition called "${type}".` }
  const judge = build(params, bars)
  if (isSkipped(judge)) return judge
  const warmup = warmupOf(type, params)
  return { warmup, values: bars.map((_, i) => (i + 1 < warmup ? null : judge(i))) }
}
