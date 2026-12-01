// Checking a strategy draft (ADR-0022, 12 §4 and §9, REQ-STU-003, 005, 014, REQ-SIG-004): the scanners it listens to, the sides it may trade, its trade windows, the
// two gates built from the same conditions as a scanner, how it buys, how it is protected and how it is sized. Pure: the same draft and the same surroundings always
// give the same answer. Nothing here evaluates a rule on market data.
import { hash32 } from '../rng'
import type { SourceKind } from './catalogue'
import { CONFIRM, ONLY_IF, type Side } from './presets'
import { at, isRecord, needsOf, nodeOf, sentence, text, walk, type Check, type Group, type Issue, type Limits, type Need, type Walk } from './scannerCheck'
import type { Body } from './types'
/** A scanner a strategy may listen to, as the registry knows it. */
export interface ScannerRef { readonly id: string; readonly name: string; readonly direction: string; readonly state: string }
/** What the shield a strategy picks does, as Config → Shields sets it, in words. A strategy chooses a shield; it does not own its numbers (13 §4). */
export type ShieldWords = Readonly<Record<string, string>>
/** `amount` is the custom amount the configuration holds (Manual ticket capital), which sizes a trade when the strategy names no wealth plan. */
export interface StrategyContext { readonly limits: Limits; readonly scanners: readonly ScannerRef[]; readonly plans: readonly string[]; readonly zones: readonly string[]; readonly shields: ShieldWords; readonly amount: number }
export const PRICE_BASES = ['BID', 'MID', 'ASK'] as const
export const SHIELDS = ['RAPID', 'DAY'] as const
export const DIRECTIONS = ['CALL', 'PUT', 'BOTH'] as const
const WORD: Readonly<Record<string, string>> = { CALL: 'calls', PUT: 'puts', BOTH: 'calls and puts', BID: 'the bid', MID: 'the middle of the bid and the ask', ASK: 'the ask' }
const NEVER_LISTENED = new Set(['RETIRING', 'ARCHIVED', 'PURGED'])
const obj = (v: unknown): Record<string, unknown> => (isRecord(v) ? v : {})
const num = (v: unknown): number => (typeof v === 'number' ? v : Number.NaN)
const inRange = (v: unknown, min: number, max: number, whole = false): boolean => typeof v === 'number' && Number.isFinite(v) && v >= min && v <= max && (!whole || Number.isInteger(v))
export const sidesOf = (direction: unknown): readonly Side[] => (direction === 'CALL' ? ['CALL'] : direction === 'PUT' ? ['PUT'] : direction === 'BOTH' ? ['CALL', 'PUT'] : [])
const minutes = (hhmm: unknown): number => { const m = /^([01]\d|2[0-3]):([0-5]\d)$/.exec(typeof hhmm === 'string' ? hhmm : ''); return m === null ? Number.NaN : Number(m[1]) * 60 + Number(m[2]) }
const listOf = (v: unknown): unknown[] => (Array.isArray(v) ? v : [])
const gateRoot = (g: Record<string, unknown>): Group => { const n = nodeOf(g.root); return n !== null && 'op' in n ? n : { op: 'ALL', items: [] } }
const section = (name: string, issues: readonly Issue[]): Issue[] => issues.map((i) => ({ ...i, section: name }))
const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b)
interface GateOut { readonly issues: Issue[]; readonly conditions: number; readonly depth: number; readonly needs: Need[]; readonly lines: string[] }
/** Where a gate is, what its conditions may look at, and what a Standard or Strict one must equal. */
interface GateSpec { readonly name: string; readonly label: string; readonly allow: readonly SourceKind[]; readonly expected: Record<string, unknown> | null }
const NONE: GateOut = { issues: [], conditions: 0, depth: 0, needs: [], lines: [] }
/** What a gate that is on must hold: at least one condition, no more than the quota, and exactly its preset when it says so. */
function holdIssues(g: Record<string, unknown>, spec: GateSpec, conditions: number, limits: Limits): Issue[] {
  const out: Issue[] = []
  if (conditions === 0) out.push(at([], 'GATE_EMPTY', `${spec.label} is on but has no condition. Add one, or turn it off.`))
  if (conditions > limits.maxConditions) out.push(at([], 'TOO_MANY_CONDITIONS', `${spec.label} may have ${String(limits.maxConditions)} conditions at most; this has ${String(conditions)}.`))
  const preset = g.preset
  if ((preset === 'STANDARD' || preset === 'STRICT') && !same(g.root, spec.expected?.[preset])) out.push(at([], 'PRESET_EDITED', `The conditions no longer match ${preset === 'STRICT' ? 'Strict' : 'Standard'}. Choose Custom, or pick the preset again.`))
  return out
}
/** One gate: its preset, its conditions and where they may look. An OFF gate is not looked into. */
function checkGate(g: Record<string, unknown>, spec: GateSpec, limits: Limits): GateOut {
  const preset = g.preset
  if (preset === 'OFF') return { ...NONE, lines: [`${spec.label}: off.`] }
  if (preset !== 'STANDARD' && preset !== 'STRICT' && preset !== 'CUSTOM') return { ...NONE, issues: section(spec.name, [at([], 'GATE_PRESET_INVALID', 'Choose Off, Standard, Strict or Custom.')]) }
  const root = gateRoot(g)
  const acc: Walk = { issues: [], conditions: 0, depth: 0 }
  walk(root, [], 1, { ...limits, allow: spec.allow }, acc)
  const out = [...acc.issues, ...holdIssues(g, spec, acc.conditions, limits)]
  return { issues: section(spec.name, out), conditions: acc.conditions, depth: acc.depth, needs: needsOf(root), lines: [`${spec.label} (${preset.toLowerCase()}): ${sentence(root, 0).join('\n')}`] }
}
function scannerIssues(b: Body, ctx: StrategyContext): Issue[] {
  const ids = listOf(b.scanner_ids)
  const out: Issue[] = []
  if (ids.length === 0) out.push(at([], 'NO_SCANNERS', 'Choose at least one scanner to listen to. A strategy that listens to nothing would never trade.'))
  const sides = sidesOf(b.direction)
  if (sides.length === 0) out.push(at([], 'DIRECTION_REQUIRED', 'Choose calls, puts or both.'))
  for (const id of ids) {
    const s = ctx.scanners.find((x) => x.id === id)
    if (s === undefined) out.push(at([], 'SCANNER_UNKNOWN', `There is no scanner "${text(id)}". Remove it from the list.`))
    else if (NEVER_LISTENED.has(s.state)) out.push(at([], 'SCANNER_RETIRED', `"${s.name}" is ${s.state === 'RETIRING' ? 'being retired' : 'archived'}. Remove it from the list.`))
    else if (sides.length > 0 && !sides.includes(s.direction as Side)) out.push(at([], 'SCANNER_OTHER_SIDE', `"${s.name}" buys ${WORD[s.direction] ?? 'nothing'}, which this strategy does not trade, so it would be ignored.`))
  }
  return section('scanners', out)
}
function windowIssues(b: Body, ctx: StrategyContext): Issue[] {
  const w = listOf(b.windows).map(obj)
  const out: Issue[] = []
  if (w.length === 0 || w.length > 6) out.push(at([], 'WINDOWS_COUNT', 'Give one to six trade windows.'))
  const spans = w.map((x) => ({ from: minutes(x.from), to: minutes(x.to) }))
  spans.forEach((x, i) => { if (!(x.from < x.to)) out.push(at([i], 'WINDOW_INVALID', 'A window runs from a time to a later time, written like 09:35.')) })
  const ok = spans.filter((x) => x.from < x.to).sort((a, c) => a.from - c.from)
  if (ok.some((x, i) => i > 0 && x.from < (ok[i - 1]?.to ?? 0))) out.push(at([], 'WINDOWS_OVERLAP', 'Two windows overlap. Join them into one.'))
  if (!ctx.zones.includes(text(b.time_zone))) out.push(at([], 'TIME_ZONE_UNKNOWN', 'Choose the time zone the windows are written in.'))
  return section('when', out)
}
function limitIssues(b: Body): Issue[] {
  const out: Issue[] = []
  if (!inRange(b.cooldown_minutes, 0, 240, true)) out.push(at([], 'COOLDOWN_INVALID', 'The cooldown must be a whole number of minutes from 0 to 240.'))
  if (!inRange(b.max_concurrent, 1, 10, true)) out.push(at([], 'MAX_CONCURRENT_INVALID', 'Open trades at once must be a whole number from 1 to 10.'))
  return section('when', out)
}
function confirmIssues(c: Record<string, unknown>): Issue[] {
  const out: Issue[] = []
  if (!inRange(c.min_bars, 50, 2500, true)) out.push(at([], 'CONFIRM_MIN_BARS', 'Bars needed must be a whole number from 50 to 2,500.'))
  if (!inRange(c.max_last_bar_age_min, 1, 60, true)) out.push(at([], 'CONFIRM_BAR_AGE', 'The newest bar may be 1 to 60 minutes old.'))
  if (!inRange(c.fresh_bars, 0, 50, true)) out.push(at([], 'CONFIRM_FRESH_BARS', 'Fresh bars must be a whole number from 0 to 50.'))
  if (!inRange(c.no_go_cooldown_s, 30, 3600, true)) out.push(at([], 'CONFIRM_NO_GO_WAIT', 'The wait after a NO-GO must be 30 to 3,600 seconds.'))
  if (typeof c.bypass_when_short !== 'boolean') out.push(at([], 'CONFIRM_BYPASS', 'Choose whether the strategy may go ahead when the strike has too little data.'))
  return section('confirm', out)
}
function buyIssues(b: Record<string, unknown>): Issue[] {
  const out: Issue[] = []
  if (!inRange(b.target_delta, 0.05, 0.7)) out.push(at([], 'DELTA_INVALID', 'The delta to aim for must be from 0.05 to 0.70.'))
  if (!(PRICE_BASES as readonly unknown[]).includes(b.price_basis)) out.push(at([], 'PRICE_BASIS_INVALID', 'Choose the bid, the middle or the ask.'))
  if (!inRange(b.discount_pct, 0, 0.3)) out.push(at([], 'DISCOUNT_INVALID', 'Below that price must be from 0% to 30%.'))
  if (!inRange(b.timeout_s, 30, 1800, true)) out.push(at([], 'TIMEOUT_INVALID', 'Cancel after must be a whole number of seconds from 30 to 1,800.'))
  return section('buy', out)
}
function protectIssues(p: Record<string, unknown>, size: Record<string, unknown>, ctx: StrategyContext): Issue[] {
  const out: Issue[] = []
  if (!(SHIELDS as readonly unknown[]).includes(p.shield)) out.push(at([], 'SHIELD_INVALID', 'Choose the Rapid or the Day shield.'))
  if (!inRange(p.target_pct, 0.01, 5)) out.push(at([], 'TARGET_INVALID', 'The profit target must be from 1% to 500%.'))
  const named = size.wealth_plan !== null && size.wealth_plan !== undefined
  const plan = !named || ctx.plans.includes(text(size.wealth_plan)) ? [] : [at([], 'WEALTH_PLAN_UNKNOWN', 'That wealth plan does not exist. Choose one, or leave it unset to use the configured amount.')]
  return [...section('protect', out), ...section('size', plan)]
}
const percent = (v: number): string => `${String(Math.round(v * 1000) / 10)}%`
function readsAs(b: Body, ctx: StrategyContext, gates: readonly GateOut[]): string {
  const names = listOf(b.scanner_ids).map((id) => ctx.scanners.find((s) => s.id === id)?.name ?? text(id))
  const w = listOf(b.windows).map(obj).map((x) => `${text(x.from)}–${text(x.to)}`).join(', ')
  const buy = obj(b.buy)
  const protect = obj(b.protect)
  const delta = num(buy.target_delta).toFixed(2)
  return [
    `Listens to ${names.length === 0 ? 'no scanner yet' : names.join(', ')}. Trades ${WORD[text(b.direction)] ?? 'a side not chosen yet'}.`,
    `Only during ${w === '' ? 'no window yet' : w} (${text(b.time_zone)}). Waits ${String(num(b.cooldown_minutes))} minutes between entries; at most ${String(num(b.max_concurrent))} open at once.`,
    ...gates.flatMap((g) => g.lines),
    `Buys the strike nearest delta ${delta} (a scanner that looks at option strikes picks its own). Limit at ${WORD[text(buy.price_basis)] ?? 'a price not chosen yet'}${num(buy.discount_pct) > 0 ? `, ${percent(num(buy.discount_pct))} below it` : ''}; cancelled if not filled in ${String(num(buy.timeout_s))} seconds.`,
    `Protected by the ${text(protect.shield)} shield (${ctx.shields[text(protect.shield)] ?? 'set in Config → Shields'}); profit target ${percent(num(protect.target_pct))}.`,
    obj(b.size).wealth_plan === null || obj(b.size).wealth_plan === undefined ? `Sized by the configured amount, $${ctx.amount.toLocaleString('en-US')} (Config → Manual ticket capital).` : `Sized by the wealth plan ${text(obj(b.size).wealth_plan)}.`,
  ].join('\n')
}
/** Every problem with a strategy draft, and what it reads as. */
export function checkStrategy(body: Body, ctx: StrategyContext): Check {
  const only = obj(body.only_if)
  const gates: { name: string; out: GateOut }[] = sidesOf(body.direction).map((s) => ({ name: `only_if.${s}`, out: checkGate(obj(only[s]), { name: `only_if.${s}`, label: `Only if, for ${s === 'CALL' ? 'calls' : 'puts'}`, allow: ['instrument', 'vix'], expected: ONLY_IF[s] }, ctx.limits) }))
  gates.push({ name: 'confirm', out: checkGate(obj(body.confirm), { name: 'confirm', label: "Confirm on the strike's chart", allow: ['strike'], expected: CONFIRM }, ctx.limits) })
  const issues = [...limitIssues(body), ...scannerIssues(body, ctx), ...windowIssues(body, ctx), ...gates.flatMap((g) => g.out.issues), ...confirmIssues(obj(body.confirm)), ...buyIssues(obj(body.buy)), ...protectIssues(obj(body.protect), obj(body.size), ctx)]
  const outs = gates.map((g) => g.out)
  return {
    valid: issues.length === 0, issues, conditions: outs.reduce((n, g) => n + g.conditions, 0), depth: outs.reduce((n, g) => Math.max(n, g.depth), 0), needs: outs.flatMap((g) => g.needs),
    looks_at_strike: obj(body.confirm).preset !== 'OFF', reads_as: readsAs(body, ctx, outs), draft_hash: hash32(JSON.stringify(body)).toString(16).padStart(8, '0'),
  }
}
