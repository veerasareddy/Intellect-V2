// Pre-flight for one manual spread (19-api POST /v1/spreads/preflight, REQ-UI-028, 14 §1-§3). Everything on screen is worked out
// here in integer micro-units: the net price, the most that can be lost and made, the break-evens, the quantity from the wealth
// plan, and every check. A spread is sent only as one native combo; a venue that cannot is refused here, never legged into.
import type { Instrument } from './contract/instrument'
import { fmtPx, type Px } from './contract/money'
import { roundToTick, tickFor } from './contract/tick'
import type { Check, CheckResult } from './preflight'
import { size } from './pipeline'
import { payoffCurve, type PayoffPoint } from './spreadPayoff'
export type SpreadStructure = 'CREDIT_SPREAD' | 'DEBIT_SPREAD' | 'IRON_CONDOR' | 'STRADDLE' | 'STRANGLE'
export type PriceMode = 'NATURAL' | 'MID' | 'CUSTOM'
export interface LegQuote { readonly contract: string; readonly side: 'BUY' | 'SELL'; readonly ratio: number; readonly right: 'C' | 'P'; readonly strike: Px; readonly bid: Px; readonly ask: Px; readonly mid: Px }
export interface SpreadInput {
  readonly structure: SpreadStructure
  readonly legs: readonly LegQuote[]
  readonly width: Px
  readonly priceMode: PriceMode
  /** The net price the owner typed, used when the mode is CUSTOM. */
  readonly customNet: Px | null
  /** AUTO sizes from the wealth plan, AMOUNT from the dollars the owner is willing to risk, MAN is the quantity typed. */
  readonly qtyMode: 'AUTO' | 'AMOUNT' | 'MAN'
  readonly qty: number
  /** Dollars of the wealth plan's sizing capital this spread may risk. */
  readonly planCapital: number
  /** Dollars the owner is willing to lose on this spread, used when the mode is AMOUNT. */
  readonly amount: number
}
export interface SpreadContext {
  readonly inst: Instrument
  readonly venueState: string
  readonly combo: boolean
  readonly killSwitch: boolean
  readonly feedQuality: string
  /** The first configured entry limit that would refuse this spread, or null. */
  readonly entryRefusal: { readonly code: string; readonly message: string } | null
  readonly buyingPower: Px | null
  readonly maxQty: number
  readonly planKnown: boolean
  readonly takeProfitPct: number
  readonly stopLossPct: number
}
export interface SpreadResolved {
  readonly credit: boolean
  readonly net: Px
  readonly natural: Px
  readonly mid: Px
  readonly qty: number
  readonly maxLossUnit: Px
  readonly maxLoss: Px
  readonly maxProfit: Px | null
  readonly breakevens: Px[]
  readonly takeProfitNet: Px
  readonly stopLossNet: Px | null
  readonly leftOver: Px | null
  /** True when the quantity was cut down to the maximum allowed per order. */
  readonly capped: boolean
  /** The result at expiry across the price of the underlying. */
  readonly payoff: PayoffPoint[]
}
export interface SpreadPreflightResult { readonly checks: Check[]; readonly blocked: string[]; readonly canSubmit: boolean; readonly resolved: SpreadResolved; readonly tick: Px }
const check = (name: string, result: CheckResult, values: Record<string, unknown> = {}): Check => ({ name, result, values })
const feedResult = (q: string): CheckResult => (q === 'LIVE' ? 'PASS' : q === 'STALE' || q === 'DOWN' ? 'FAIL' : 'WARN')
/** Credit structures are sold for a credit; debit structures, straddles and strangles are bought for a debit. */
export const isCredit = (s: SpreadStructure): boolean => s === 'CREDIT_SPREAD' || s === 'IRON_CONDOR'
const sum = (xs: readonly number[]): number => xs.reduce((a, b) => a + b, 0)
/** What the combo nets if every leg crosses the market (natural), or trades at its middle (mid), as a positive price. */
function netPrice(legs: readonly LegQuote[], credit: boolean, basis: 'natural' | 'mid'): Px {
  const leg = (l: LegQuote): number => (basis === 'mid' ? l.mid : l.side === 'SELL' ? l.bid : l.ask)
  const received = sum(legs.filter((l) => l.side === 'SELL').map((l) => leg(l) * l.ratio))
  const paid = sum(legs.filter((l) => l.side === 'BUY').map((l) => leg(l) * l.ratio))
  return Math.max(0, credit ? received - paid : paid - received)
}
/** The break-even prices of the structure at expiry, from its strikes and its net price. */
export function breakevens(structure: SpreadStructure, legs: readonly LegQuote[], net: Px): Px[] {
  const short = (right: 'C' | 'P'): Px | undefined => legs.find((l) => l.side === 'SELL' && l.right === right)?.strike
  const long = (right: 'C' | 'P'): Px | undefined => legs.find((l) => l.side === 'BUY' && l.right === right)?.strike
  const only = (v: Px | undefined, f: (s: Px) => Px): Px[] => (v === undefined ? [] : [f(v)])
  switch (structure) {
    case 'CREDIT_SPREAD': return [...only(short('P'), (s) => s - net), ...only(short('C'), (s) => s + net)]
    case 'DEBIT_SPREAD': return [...only(long('P'), (s) => s - net), ...only(long('C'), (s) => s + net)]
    case 'IRON_CONDOR': return [...only(short('P'), (s) => s - net), ...only(short('C'), (s) => s + net)]
    case 'STRADDLE': case 'STRANGLE': return [...only(long('P'), (s) => s - net), ...only(long('C'), (s) => s + net)]
  }
}
/** The natural price, the mid price, and the net price the order will rest at, on the tick grid. */
function prices(input: SpreadInput, ctx: SpreadContext, credit: boolean): { natural: Px; mid: Px; net: Px } {
  const natural = netPrice(input.legs, credit, 'natural'), mid = netPrice(input.legs, credit, 'mid')
  const wanted = input.priceMode === 'NATURAL' ? natural : input.priceMode === 'MID' ? mid : (input.customNet ?? 0)
  return { natural, mid, net: Math.max(0, roundToTick(ctx.inst, wanted, 'down')) }
}
/** The dollars a quantity is sized from: the plan's sizing capital, or the amount the owner chose. */
const budgetOf = (input: SpreadInput): number => (input.qtyMode === 'AMOUNT' ? input.amount : input.planCapital)
/** The most one unit can lose and make, and the quantity: sized from the plan or from the owner's amount, or as typed. */
function risk(input: SpreadInput, ctx: SpreadContext, credit: boolean, net: Px): { lossUnit: number; profitUnit: number | null; qty: number; sizedCost: number; capped: boolean } {
  const mult = ctx.inst.multiplier
  const lossUnit = credit ? Math.max(0, input.width - net) * mult : net * mult
  const sized = size({ levelCapital: budgetOf(input), allocation: 1, price: lossUnit / mult, multiplier: mult, mode: 'DOWN', cap: ctx.maxQty })
  const bounded = input.structure !== 'STRADDLE' && input.structure !== 'STRANGLE'
  const profitUnit = !bounded ? null : credit ? net * mult : Math.max(0, input.width - net) * mult
  return { lossUnit, profitUnit, qty: input.qtyMode === 'MAN' ? Math.trunc(input.qty) : sized.qty, sizedCost: sized.cost, capped: input.qtyMode !== 'MAN' && sized.capped }
}
function resolve(input: SpreadInput, ctx: SpreadContext): SpreadResolved {
  const credit = isCredit(input.structure)
  const { natural, mid, net } = prices(input, ctx, credit)
  const { lossUnit, profitUnit, qty, sizedCost, capped } = risk(input, ctx, credit, net)
  return {
    credit, net, natural, mid, qty, maxLossUnit: Math.round(lossUnit), maxLoss: Math.round(lossUnit * qty), maxProfit: profitUnit === null ? null : Math.round(profitUnit * qty),
    breakevens: breakevens(input.structure, input.legs, net), takeProfitNet: credit ? Math.round(net * (1 - ctx.takeProfitPct)) : Math.round(net * (1 + ctx.takeProfitPct)),
    stopLossNet: credit ? Math.round(net * (1 + ctx.stopLossPct)) : Math.round(net * (1 - ctx.stopLossPct)), leftOver: input.qtyMode === 'MAN' ? null : Math.round(budgetOf(input) * 1_000_000 - sizedCost), capped,
    payoff: payoffCurve(input.legs, net, credit, Math.max(0, qty), ctx.inst.multiplier),
  }
}
const quoted = (l: LegQuote): boolean => l.bid > 0 && l.ask > 0
interface Work { readonly input: SpreadInput; readonly ctx: SpreadContext; readonly r: SpreadResolved }
type Rule = (w: Work) => Check
/** A net price must be above zero, and a vertical's cannot be more than its width: a credit above the width would be a free lunch, a debit above it a sure loss. */
const priceRule: Rule = ({ input, r }) => {
  const bounded = r.net > 0 && (!r.credit || r.net <= input.width) && (input.structure !== 'DEBIT_SPREAD' || r.net < input.width)
  return check('price', bounded ? 'PASS' : 'FAIL', { net: fmtPx(r.net), width: fmtPx(input.width), credit: r.credit })
}
const RULES: readonly Rule[] = [
  ({ ctx }) => check('venue_ready', ctx.venueState === 'READY' ? 'PASS' : 'FAIL', { state: ctx.venueState }),
  ({ ctx }) => check('kill_switch', ctx.killSwitch ? 'FAIL' : 'PASS'),
  ({ ctx }) => check('combo_supported', ctx.combo ? 'PASS' : 'FAIL', { venue_state: ctx.venueState }),
  ({ ctx }) => check('feed_fresh', feedResult(ctx.feedQuality), { quality: ctx.feedQuality }),
  ({ input }) => check('quotes_present', input.legs.length > 0 && input.legs.every(quoted) ? 'PASS' : 'FAIL', { legs: input.legs.length, quoted: input.legs.filter(quoted).length }),
  priceRule,
  ({ input, r }) => check('quantity', Number.isInteger(r.qty) && r.qty >= 1 ? 'PASS' : 'FAIL', { qty: r.qty, mode: input.qtyMode, loss_per_unit: fmtPx(r.maxLossUnit), budget: budgetOf(input) }),
  ({ ctx, r }) => check('max_qty', r.qty <= ctx.maxQty ? 'PASS' : 'FAIL', { qty: r.qty, max: ctx.maxQty }),
  ({ ctx }) => check('wealth_plan', ctx.planKnown ? 'PASS' : 'FAIL'),
  ({ input, r }) => check('plan_capital', input.qtyMode === 'MAN' && r.maxLoss > input.planCapital * 1_000_000 ? 'WARN' : 'PASS', { max_loss: fmtPx(r.maxLoss), plan_capital: input.planCapital }),
  ({ ctx }) => check('entry_limits', ctx.entryRefusal === null ? 'PASS' : 'FAIL', { code: ctx.entryRefusal?.code ?? null, reason: ctx.entryRefusal?.message ?? null }),
  ({ ctx, r }) => check('buying_power', ctx.buyingPower === null || r.maxLoss <= ctx.buyingPower ? 'PASS' : 'FAIL', { max_loss: fmtPx(r.maxLoss), buying_power: ctx.buyingPower === null ? null : fmtPx(ctx.buyingPower) }),
]
/** The checks for one spread, in the order the owner reads them. The first failure names why the button is blocked. */
export function runSpreadPreflight(input: SpreadInput, ctx: SpreadContext): SpreadPreflightResult {
  const r = resolve(input, ctx)
  const tick = tickFor(ctx.inst, Math.max(1, r.net))
  const checks = RULES.map((rule) => rule({ input, ctx, r }))
  const blocked = checks.filter((c) => c.result === 'FAIL').map((c) => c.name)
  return { checks, blocked, canSubmit: blocked.length === 0, resolved: r, tick }
}
