// Pre-flight for one manual BUY (19-api POST /v1/orders/preflight, REQ-UI-018). Every check is worked out here, in integer
// micro-units, so the screen only displays them. The placing gates run again at dispatch (REQ-API-009): a pass here is
// evidence that the owner saw the checks, never permission to skip them.
import type { Instrument } from './contract/instrument'
import { fmtPx, mul, type Px } from './contract/money'
import { roundToTick, tickFor } from './contract/tick'
import { size } from './pipeline'
export type CheckResult = 'PASS' | 'WARN' | 'FAIL'
export interface Check { readonly name: string; readonly result: CheckResult; readonly values: Record<string, unknown> }
export interface PreflightInput {
  readonly qtyMode: 'AUTO' | 'MAN'
  /** Contracts the owner typed (MAN). Ignored in AUTO. */
  readonly qty: number
  /** Dollars the owner set aside for this ticket. */
  readonly capital: number
  readonly limit: Px | null
  readonly targetPct: number | null
  /** The dollars the owner wants to make, in place of a percent. The price that earns it is worked out from the quantity. */
  readonly targetGain?: number | null
}
export interface PreflightContext {
  readonly inst: Instrument
  readonly venueState: string
  readonly killSwitch: boolean
  readonly feedQuality: string
  readonly bid: Px
  readonly ask: Px
  readonly mid: Px
  readonly buyingPower: Px | null
  readonly openTrades: number
  readonly countsAgainstPositions: boolean
  readonly maxQty: number
  readonly maxPositions: number
  readonly fatFingerPct: number
  /** The first configured entry limit that would refuse this order (instrument switches, daily loss, orders per second), or null. */
  readonly entryRefusal: { readonly code: string; readonly message: string } | null
}
export interface Resolved {
  readonly qty: number
  readonly price: Px
  readonly cost: Px
  readonly oneContract: Px
  readonly leftOver: Px | null
  readonly capped: boolean
  readonly targetPx: Px | null
  readonly targetGain: Px | null
}
export interface PreflightResult {
  readonly checks: Check[]
  readonly blocked: string[]
  readonly canSubmit: boolean
  readonly resolved: Resolved
  readonly tick: Px
}
const CAPITAL_MICRO = 1_000_000
const check = (name: string, result: CheckResult, values: Record<string, unknown> = {}): Check => ({ name, result, values })
const feedResult = (quality: string): CheckResult => (quality === 'LIVE' ? 'PASS' : quality === 'STALE' || quality === 'DOWN' ? 'FAIL' : 'WARN')
/** The percent above the entry that earns `gain` dollars on `units` (quantity times multiplier), so a dollar target can be placed as the percent the engine keeps. */
export function pctForGain(inst: Instrument, price: Px, units: number, gain: number): number | null {
  const px = targetPrice({ qtyMode: 'MAN', qty: 0, capital: 0, limit: null, targetPct: null, targetGain: gain }, inst, price, units)
  return px === null || price <= 0 ? null : px / price - 1
}
/** The sell price for the target, on the tick grid and rounded up so it never earns less than asked. */
function targetPrice(input: PreflightInput, inst: Instrument, price: Px, units: number): Px | null {
  if (price <= 0) return null
  const gain = input.targetGain ?? null
  if (gain !== null && gain > 0) return units >= 1 ? roundToTick(inst, price + Math.ceil((gain * 1_000_000) / units), 'up') : null
  return input.targetPct !== null && input.targetPct > 0 ? roundToTick(inst, Math.round(price * (1 + input.targetPct)), 'up') : null
}
function resolve(input: PreflightInput, ctx: PreflightContext, price: Px): Resolved {
  const multiplier = ctx.inst.multiplier
  const sized = size({ levelCapital: input.capital, allocation: 1, price, multiplier, mode: 'DOWN', cap: ctx.maxQty })
  const qty = input.qtyMode === 'AUTO' ? sized.qty : Math.trunc(input.qty)
  const targetPx = targetPrice(input, ctx.inst, price, qty * multiplier)
  return {
    qty, price, cost: mul(price, qty * multiplier), oneContract: sized.onePx, leftOver: input.qtyMode === 'AUTO' ? sized.leftOver : null, capped: input.qtyMode === 'AUTO' && sized.capped,
    targetPx, targetGain: targetPx === null ? null : mul(targetPx - price, qty * multiplier),
  }
}
interface Work { readonly input: PreflightInput; readonly ctx: PreflightContext; readonly limit: Px | null; readonly r: Resolved; readonly tick: Px; readonly capital: Px }
type Rule = (w: Work) => Check
const fatFinger: Rule = ({ limit, ctx }) => check('fat_finger', limit === null || Math.abs(limit - ctx.mid) <= ctx.mid * ctx.fatFingerPct ? 'PASS' : 'FAIL', { limit: limit === null ? 'MKT' : fmtPx(limit), mid: fmtPx(ctx.mid), band_pct: ctx.fatFingerPct * 100 })
const tickGrid: Rule = ({ input, limit, tick }) => check('tick_grid', input.limit === null || limit === input.limit ? 'PASS' : 'WARN', { snapped: limit === null ? null : fmtPx(limit), tick: fmtPx(tick) })
const capitalRule: Rule = ({ r, capital }) => check('capital', r.cost > capital ? 'FAIL' : r.capped ? 'WARN' : 'PASS', { cost: fmtPx(r.cost), capital: fmtPx(capital), capped: r.capped })
const buyingPower: Rule = ({ r, ctx }) => check('buying_power', ctx.buyingPower === null || r.cost <= ctx.buyingPower ? 'PASS' : 'FAIL', { cost: fmtPx(r.cost), buying_power: ctx.buyingPower === null ? null : fmtPx(ctx.buyingPower) })
const maxPositions: Rule = ({ ctx }) => check('max_positions', !ctx.countsAgainstPositions || ctx.openTrades < ctx.maxPositions ? 'PASS' : 'FAIL', { open: ctx.openTrades, max: ctx.maxPositions })
const quantity: Rule = ({ input, r }) => check('quantity', Number.isInteger(r.qty) && r.qty >= 1 ? 'PASS' : 'FAIL', { qty: r.qty, mode: input.qtyMode, one_contract: fmtPx(r.oneContract) })
const RULES: readonly Rule[] = [
  ({ ctx }) => check('venue_ready', ctx.venueState === 'READY' ? 'PASS' : 'FAIL', { state: ctx.venueState }),
  ({ ctx }) => check('kill_switch', ctx.killSwitch ? 'FAIL' : 'PASS'),
  ({ ctx }) => check('feed_fresh', feedResult(ctx.feedQuality), { quality: ctx.feedQuality }),
  ({ ctx }) => check('quote_present', ctx.bid > 0 && ctx.ask > 0 ? 'PASS' : 'FAIL', { bid: fmtPx(ctx.bid), ask: fmtPx(ctx.ask) }),
  tickGrid, fatFinger, quantity,
  ({ r, ctx }) => check('max_qty', r.qty <= ctx.maxQty ? 'PASS' : 'FAIL', { qty: r.qty, max: ctx.maxQty }),
  capitalRule, buyingPower, maxPositions,
  ({ ctx }) => check('entry_limits', ctx.entryRefusal === null ? 'PASS' : 'FAIL', { code: ctx.entryRefusal?.code ?? null, reason: ctx.entryRefusal?.message ?? null }),
]
/** The checks for one BUY, in the order the owner reads them: the first failure names why the button is blocked. */
export function runPreflight(input: PreflightInput, ctx: PreflightContext): PreflightResult {
  const tick = tickFor(ctx.inst, ctx.ask > 0 ? ctx.ask : ctx.mid)
  const limit = input.limit === null ? null : roundToTick(ctx.inst, input.limit, 'down')
  const r = resolve(input, ctx, limit ?? ctx.ask)
  const checks = RULES.map((rule) => rule({ input, ctx, limit, r, tick, capital: Math.round(input.capital * CAPITAL_MICRO) }))
  const blocked = checks.filter((c) => c.result === 'FAIL').map((c) => c.name)
  return { checks, blocked, canSubmit: blocked.length === 0, resolved: r, tick }
}
