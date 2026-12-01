// The cards of the decision: signal, strategy, VOG, option and sizing. They read only what the engine
// journaled with the decision; a card with nothing recorded is not built.
import { parseContractId } from '@engine/contract/contractId'
import type { DecisionView } from '@engine/contract/live'
import type { Trade } from '@engine/authority'
import { emptyCard, money, num, pct, text, type Card, type Check, type MathRow } from './types'
import { currencyOf, money2, n, s, shortContract, words, type Payload } from './util'
const EARLY_GATES = ['session_window', 'signal_cooling', 'strategy_rules', 'strike_selection']
const gateValues = (d: DecisionView, id: string): Payload => d.gates.find((g) => g.gate === id)?.values ?? {}
const okOf = (result: string): boolean | null => (result === 'PASS' ? true : result === 'FAIL' ? false : null)
const detail = (values: Payload): string => Object.entries(values).map(([k, v]) => `${k.replace(/_/g, ' ')} ${String(v)}`).join(' · ')

export function signalCard(d: DecisionView, trigger: string | null): Card {
  const c = emptyCard('signal', '📡', 'Scanner signal', d.ts)
  const symbol = d.contract ? parseContractId(d.contract).symbol : null
  c.chips = [text('Scanner', d.source, 'gold'), text('Lane', d.lane), text('Symbol', symbol, 'cyan'), text('Direction', d.direction, d.direction === 'CALL' ? 'good' : 'bad'), text('Trigger', trigger)]
  return c
}
export function strategyCard(d: DecisionView): Card {
  const early = d.gates.filter((g) => EARLY_GATES.includes(g.gate))
  const failed = early.some((g) => g.result === 'FAIL')
  const c = emptyCard('strategy', '✅', 'Strategy engine', d.ts, failed ? 'bad' : 'ok')
  c.chips = [text('Strategy', d.lane, 'gold'), text('Decision', failed ? 'FAIL' : 'PASS', failed ? 'bad' : 'good'), text('Book', d.book)]
  c.checks = early.map((g): Check => ({ label: words(g.gate), ok: okOf(g.result), detail: detail(g.values) }))
  return c
}
export function vogCard(d: DecisionView): Card | null {
  const gate = d.gates.find((g) => g.gate === 'vog')
  if (!gate) return null
  const c = emptyCard('vog', '🎯', 'Option gate (VOG)', d.ts, gate.result === 'PASS' ? 'ok' : gate.result === 'FAIL' ? 'bad' : 'info')
  const i = d.indicators
  c.chips = [text('Outcome', d.vog, d.vog === 'GO' ? 'good' : d.vog === 'NO_GO' ? 'bad' : 'warn'), num('Bars', n(i.bars), 0), num('EMA 8', n(i.ema8), 3), num('EMA 21', n(i.ema21), 3), num('EMA 50', n(i.ema50), 3), num('SMA 18', n(i.sma18), 3)]
  c.checks = d.vogChecks.map((v): Check => ({ label: v.label, ok: okOf(v.status), detail: v.detail }))
  if (c.checks.length === 0) c.checks = d.vogReasons.map((r): Check => ({ label: words(r), ok: d.vog === 'BYPASSED' ? null : false, detail: '' }))
  return c
}
export function optionCard(d: DecisionView): Card | null {
  if (!d.contract) return null
  const parsed = parseContractId(d.contract)
  const cur = currencyOf(d.contract)
  const c = emptyCard('option', '🎯', 'Option selection', d.ts)
  c.chips = [text('Selected', shortContract(d.contract), 'cyan'), text('Type', parsed.right === 'C' ? 'CALL' : 'PUT', parsed.right === 'C' ? 'good' : 'bad'), num('Strike', parsed.strike / 1e6, 0, 'gold'), text('Expiry', parsed.expiry)]
  const o = d.snapshot?.option
  if (o) c.chips.push(num('Delta', o.delta, 3), pct('IV', o.iv * 100, 1), money('Bid', o.bid, cur), money('Ask', o.ask, cur), money('Spread', o.ask - o.bid, cur), num('Gamma', o.gamma, 4), num('Theta', o.theta, 3))
  const atm = d.snapshot?.spot?.atm
  if (atm !== undefined) c.chips.push(num('Strike minus ATM', parsed.strike / 1e6 - atm, 0))
  c.chips.push(text('Selection', s(gateValues(d, 'strike_selection').source)))
  return c
}
/** What the sizer journaled with the decision: every figure of the calculation, so nothing is worked out again here. */
interface Journaled { capital: number; allocation: number; budget: number; price: number; multiplier: number; oneContract: number; raw: number; floorQty: number; rounding: string; cap: number; capped: boolean; qty: number; cost: number; leftOver: number }
function journaled(v: Payload): Journaled | null {
  const x = { capped: v.capped === true, capital: n(v.capital), allocation: n(v.allocation), budget: n(v.budget), price: n(v.price), multiplier: n(v.multiplier), oneContract: n(v.one_contract), raw: n(v.raw), floorQty: n(v.floor_qty), rounding: s(v.rounding), cap: n(v.cap), qty: n(v.qty), cost: n(v.cost), leftOver: n(v.left_over) }
  return Object.values(x).every((value) => value !== null) ? (x as Journaled) : null
}
const fixed = (amount: number, currency: string): MathRow['value'] => ({ kind: 'money', amount, currency })
/** The equation, one step to a line: budget, price, multiplier, one contract, how many fit, how many are ordered, what it costs, what is left. */
function sizingMath(j: Journaled, currency: string): MathRow[] {
  const capText = j.cap <= 0 ? ', no cap' : j.capped ? `, then capped at ${String(j.cap)}` : `, cap ${String(j.cap)} not reached`
  const left: MathRow = j.leftOver >= 0
    ? { label: 'Left unspent', value: fixed(j.leftOver, currency), note: `${money2(j.budget, currency)} − ${money2(j.cost, currency)}` }
    : { label: 'Over the budget', value: fixed(-j.leftOver, currency), note: `${money2(j.cost, currency)} − ${money2(j.budget, currency)}, because rounding ${j.rounding} buys a whole extra contract`, tone: 'warn' }
  return [
    { label: '1  Wealth deployable', value: fixed(j.budget, currency), note: `${money2(j.capital, currency)} level capital × ${String(Math.round(j.allocation * 100))}% allocation`, tone: 'gold' },
    { label: '2  Option price', value: fixed(j.price, currency), note: 'the limit price at the decision' },
    { label: '3  Multiplier', value: { kind: 'number', value: j.multiplier, digits: 0 }, note: 'units of the underlying in one contract' },
    { label: '4  One contract costs', value: fixed(j.oneContract, currency), note: `${money2(j.price, currency)} × ${String(j.multiplier)}` },
    { label: '5  Contracts that fit', value: { kind: 'number', value: j.raw, digits: 2 }, note: `${money2(j.budget, currency)} ÷ ${money2(j.oneContract, currency)}` },
    { label: '6  Contracts ordered', value: { kind: 'number', value: j.qty, digits: 0 }, note: `${j.raw.toFixed(2)} rounded ${j.rounding}${capText}`, tone: 'gold' },
    { label: '7  Total cost', value: fixed(j.cost, currency), note: `${String(j.qty)} × ${money2(j.oneContract, currency)}; the most a long option can lose` },
    { ...left, label: `8  ${left.label}` },
  ]
}
const ALLOCATION = 'wealth.allocation_pct'
const sizingChips = (d: DecisionView, t: Trade, capital: number | null): Card['chips'] => {
  const alloc = n(t.cfg[ALLOCATION])
  const cap = n(t.cfg['wealth.max_contracts_cap'])
  return [text('Wealth plan', t.wealthPlan, 'gold'), money('Level capital', capital, currencyOf(d.contract)), pct('Allocation', alloc === null ? null : alloc * 100, 0), text('Rounding', s(t.cfg['wealth.rounding_mode'])), text('Contract cap', cap === null || cap <= 0 ? 'none' : String(cap))]
}
export function sizingCard(d: DecisionView, t: Trade): Card | null {
  const gate = d.gates.find((g) => g.gate === 'sizing')
  if (!gate || !d.contract) return null
  const currency = currencyOf(d.contract)
  const c = emptyCard('sizing', '💰', 'Pre-trade calculation', d.ts, gate.result === 'FAIL' ? 'bad' : 'ok')
  c.chips = sizingChips(d, t, n(gate.values.capital))
  const j = journaled(gate.values)
  if (j === null) return c
  c.math = sizingMath(j, currency)
  if (j.leftOver < 0) c.callouts.push({ tone: 'warn', text: `Rounding ${j.rounding} ordered ${String(j.qty)} contracts for ${money2(j.cost, currency)}, which is ${money2(-j.leftOver, currency)} more than the ${money2(j.budget, currency)} deployable. Rounding DOWN would have ordered ${String(j.floorQty)} for ${money2(j.floorQty * j.oneContract, currency)}.` })
  if (j.qty < 1) c.callouts.push({ tone: 'bad', text: `One contract costs ${money2(j.oneContract, currency)} but only ${money2(j.budget, currency)} is deployable, so nothing is bought. The most that could be paid for the option is ${money2(j.budget / j.multiplier, currency)}.` })
  return c
}
