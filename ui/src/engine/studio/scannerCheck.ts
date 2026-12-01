// Checking a scanner draft against the condition catalogue (ADR-0022, 12 §9.2, REQ-STU-003, 004, 014): the tree of conditions, what each one looks at and on which time
// frame, each setting's bounds, the strike filter when a condition looks at the option strike, the group depth and condition quotas, what data it needs, and the plain
// sentence it reads as. Pure: the same draft always gives the same answer. Nothing here evaluates a rule on market data.
import { hash32 } from '../rng'
import { FRAMES, ruleOf, sourceKind, STRIKE, warmupOf, type Param, type RuleType, type SourceKind } from './catalogue'
import type { Body } from './types'
/** What a tree is checked against. `allow` narrows what its conditions may look at: a strategy's Only-if group looks at the market, its Confirm group at the strike. */
export interface Limits { readonly maxDepth: number; readonly maxConditions: number; readonly symbols: readonly string[]; readonly allow?: readonly SourceKind[] }
/** One thing wrong, and where: `path` is the position in the tree (0 = the first item of the group, then its first item…); `section` names the part of a strategy it belongs to. */
export interface Issue { readonly path: readonly number[]; readonly code: string; readonly message: string; readonly section?: string }
/** The completed bars of one chart a scanner needs before it can speak. */
export interface Need { readonly on: string; readonly frame: string; readonly bars: number }
export interface Check { readonly valid: boolean; readonly issues: readonly Issue[]; readonly conditions: number; readonly depth: number; readonly needs: readonly Need[]; readonly looks_at_strike: boolean; readonly reads_as: string; readonly draft_hash: string }
type Params = Readonly<Record<string, unknown>>
export interface Leaf { readonly type: string; readonly on: string; readonly frame: string; readonly params: Params }
export interface Group { readonly op: 'ALL' | 'ANY' | 'NOT'; readonly items: readonly Node[] }
export type Node = Leaf | Group
export const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v)
const isGroup = (n: Node): n is Group => 'op' in n
export const text = (v: unknown): string => (typeof v === 'string' ? v : '')
/** Reads a stored node into a typed one, or nothing when it is not shaped like a condition or a group. */
export function nodeOf(v: unknown): Node | null {
  if (!isRecord(v)) return null
  if (v.op === 'ALL' || v.op === 'ANY' || v.op === 'NOT') return { op: v.op, items: Array.isArray(v.items) ? v.items.flatMap((i) => { const n = nodeOf(i); return n === null ? [] : [n] }) : [] }
  return typeof v.type === 'string' ? { type: v.type, on: text(v.on), frame: text(v.frame), params: isRecord(v.params) ? v.params : {} } : null
}
export const rootOf = (body: Body): Group => { const n = nodeOf(body.root); return n !== null && isGroup(n) ? n : { op: 'ALL', items: [] } }
export const leaves = (g: Group): Leaf[] => g.items.flatMap((i) => (isGroup(i) ? leaves(i) : [i]))
function numberIssue(p: Param, v: unknown): string | null {
  if (typeof v !== 'number' || !Number.isFinite(v)) return 'Type a number.'
  if (p.kind === 'int' && !Number.isInteger(v)) return 'Type a whole number.'
  if (p.min !== undefined && v < p.min) return `Must be at least ${String(p.min)}.`
  return p.max !== undefined && v > p.max ? `Must be at most ${String(p.max)}.` : null
}
function paramIssue(p: Param, v: unknown): string | null {
  if (p.kind === 'bool') return typeof v === 'boolean' ? null : 'Choose on or off.'
  if (p.kind === 'enum') return p.options?.some((o) => o.value === v) ? null : 'Choose one of the offered values.'
  return numberIssue(p, v)
}
export const at = (path: readonly number[], code: string, message: string): Issue => ({ path, code, message })
function whereIssues(leaf: Leaf, r: RuleType, path: readonly number[], limits: Limits): Issue[] {
  const kind = sourceKind(leaf.on)
  if (kind === null || (kind === 'instrument' && !limits.symbols.includes(leaf.on))) return [at(path, 'SOURCE_UNKNOWN', 'Choose what this condition looks at.')]
  if (!r.sources.includes(kind) || limits.allow?.includes(kind) === false) return [at(path, 'SOURCE_NOT_ALLOWED', `Here, this condition cannot look at ${kind === 'strike' ? 'the option strike' : kind === 'vix' ? 'the VIX' : leaf.on}.`)]
  return FRAMES[kind].some((f) => f.value === leaf.frame) ? [] : [at(path, 'FRAME_NOT_AVAILABLE', `${kind === 'strike' ? 'The option strike' : leaf.on} has no ${leaf.frame === '' ? 'time frame chosen' : `${leaf.frame} bars`}. Choose ${FRAMES[kind].map((f) => f.value).join(', ')}.`)]
}
function leafIssues(leaf: Leaf, path: readonly number[], limits: Limits): Issue[] {
  const r = ruleOf(leaf.type)
  if (!r) return [at(path, 'RULE_UNSUPPORTED', `The engine does not know a condition called "${leaf.type}".`)]
  const out: Issue[] = [...whereIssues(leaf, r, path, limits), ...r.params.flatMap((p) => { const why = paramIssue(p, leaf.params[p.key]); return why === null ? [] : [at(path, 'PARAM_INVALID', `${p.label}: ${why}`)] })]
  const { fast, slow, n, m } = leaf.params
  if (out.length === 0 && typeof fast === 'number' && typeof slow === 'number' && fast >= slow) out.push(at(path, 'FAST_NOT_BELOW_SLOW', 'The fast length must be shorter than the slow length.'))
  if (out.length === 0 && typeof n === 'number' && typeof m === 'number' && n > m) out.push(at(path, 'COUNT_ABOVE_WINDOW', 'The number of candles cannot be more than the candles looked at.'))
  return out
}
export interface Walk { issues: Issue[]; conditions: number; depth: number }
export function walk(node: Node, path: readonly number[], level: number, limits: Limits, acc: Walk): void {
  if (!isGroup(node)) { acc.conditions++; acc.issues.push(...leafIssues(node, path, limits)); return }
  acc.depth = Math.max(acc.depth, level)
  if (level > limits.maxDepth) acc.issues.push(at(path, 'GROUP_TOO_DEEP', `Groups can be nested ${String(limits.maxDepth)} deep at most.`))
  if (node.items.length === 0 && path.length > 0) acc.issues.push(at(path, 'EMPTY_GROUP', 'This group has nothing in it. Add a condition or remove the group.'))
  node.items.forEach((child, i) => { walk(child, [...path, i], level + 1, limits, acc) })
}
/** The bars of each chart the scanner reads, the most any condition on that chart needs. */
export function needsOf(root: Group): Need[] {
  const most = new Map<string, Need>()
  for (const l of leaves(root)) {
    const bars = warmupOf(l.type, l.params)
    const key = `${l.on}|${l.frame}`
    const old = most.get(key)
    if (l.on !== '' && l.frame !== '' && (old === undefined || bars > old.bars)) most.set(key, { on: l.on, frame: l.frame, bars })
  }
  return [...most.values()].sort((a, b) => a.on.localeCompare(b.on) || a.frame.localeCompare(b.frame))
}
export interface Strike { readonly price_min: number; readonly price_max: number; readonly delta_min: number; readonly delta_max: number }
const num = (v: unknown): number => (typeof v === 'number' ? v : Number.NaN)
export const strikeOf = (body: Body): Strike => {
  const s = isRecord(body.strike) ? body.strike : {}
  return { price_min: num(s.price_min), price_max: num(s.price_max), delta_min: num(s.delta_min), delta_max: num(s.delta_max) }
}
function strikeIssues(s: Strike): Issue[] {
  const out: Issue[] = []
  if (!(s.price_min >= 0.05) || !(s.price_max > s.price_min) || s.price_max > 100) out.push(at([], 'STRIKE_PRICE_INVALID', 'The premium band must run from at least 0.05 up to 100, with the top above the bottom.'))
  if (!(s.delta_min >= 0.05) || !(s.delta_max > s.delta_min) || s.delta_max > 0.95) out.push(at([], 'STRIKE_DELTA_INVALID', 'The delta range must run from at least 0.05 up to 0.95, with the top above the bottom.'))
  return out
}
const show = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean' ? String(v) : '')
const sourceWords = (on: string): string => (on === STRIKE ? 'The option strike' : on)
/** "1 bars" reads as "1 bar" and "1 Heikin-Ashi candles" as "1 Heikin-Ashi candle". */
const oneIsSingular = (t: string): string => t.replace(/\b1 ((?:[\w-]+ )?)(bars|candles)\b/g, (_m, mid: string, unit: string) => `1 ${mid}${unit.slice(0, -1)}`)
const PARAM_TEXT = (r: RuleType, params: Params): string => oneIsSingular(r.sentence.replace(/\{(\w+)\}/g, (_m, key: string) => {
  const p = r.params.find((x) => x.key === key)
  const v = params[key] ?? p?.default
  return p?.options?.find((o) => o.value === v)?.label ?? show(v)
}))
const JOIN: Readonly<Record<Group['op'], string>> = { ALL: 'all of these are true', ANY: 'any one of these is true', NOT: 'none of these is true' }
export function sentence(node: Node, indent: number): string[] {
  const pad = '  '.repeat(indent)
  if (!isGroup(node)) { const r = ruleOf(node.type); return [`${pad}• ${sourceWords(node.on)} · ${node.frame} · ${r ? PARAM_TEXT(r, node.params) : node.type}`] }
  return [`${pad}${node.items.length === 0 ? 'nothing yet' : JOIN[node.op]}:`, ...node.items.flatMap((i) => sentence(i, indent + 1))]
}
/** What a scanner draft reads as in plain words: the signal, the conditions indented as they are nested, and the strikes it scans when it looks at them. */
export function readsAs(body: Body): string {
  const trade = text(body.trade) === '' ? 'an instrument' : text(body.trade)
  const side = body.direction === 'PUT' ? 'a put' : body.direction === 'CALL' ? 'a call' : 'a call or a put'
  const lines = [`Buy ${side} on ${trade} when ${sentence(rootOf(body), 0).join('\n')}`]
  if (leaves(rootOf(body)).some((l) => l.on === STRIKE)) { const s = strikeOf(body); lines.push(`Strikes scanned: premium ${s.price_min.toFixed(2)} to ${s.price_max.toFixed(2)}, delta ${s.delta_min.toFixed(2)} to ${s.delta_max.toFixed(2)}.`) }
  return lines.join('\n')
}
/** Every problem with a scanner draft, and what it needs: how many conditions, how deep, which charts and how many completed bars of each. */
export function checkScanner(body: Body, limits: Limits): Check {
  const issues: Issue[] = []
  if (!limits.symbols.includes(text(body.trade))) issues.push(at([], 'UNKNOWN_SYMBOL', 'Choose the instrument whose options this scanner signals.'))
  if (body.direction !== 'CALL' && body.direction !== 'PUT') issues.push(at([], 'DIRECTION_REQUIRED', 'Choose whether it buys a call or a put.'))
  const cooldown = body.cooldown_seconds
  if (typeof cooldown !== 'number' || !Number.isInteger(cooldown) || cooldown < 10 || cooldown > 3600) issues.push(at([], 'COOLDOWN_INVALID', 'The cooldown must be a whole number of seconds from 10 to 3,600.'))
  const acc: Walk = { issues: [], conditions: 0, depth: 0 }
  const root = rootOf(body)
  walk(root, [], 1, limits, acc)
  issues.push(...acc.issues)
  const strike = leaves(root).some((l) => l.on === STRIKE)
  if (strike) issues.push(...strikeIssues(strikeOf(body)))
  if (acc.conditions === 0) issues.push(at([], 'NO_CONDITIONS', 'Add at least one condition. A scanner with no conditions would never fire.'))
  if (acc.conditions > limits.maxConditions) issues.push(at([], 'TOO_MANY_CONDITIONS', `A scanner may have ${String(limits.maxConditions)} conditions at most; this one has ${String(acc.conditions)}.`))
  return { valid: issues.length === 0, issues, conditions: acc.conditions, depth: acc.depth, needs: needsOf(root), looks_at_strike: strike, reads_as: readsAs(body), draft_hash: hash32(JSON.stringify(body)).toString(16).padStart(8, '0') }
}
