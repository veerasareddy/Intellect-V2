// Evaluating a tree of conditions at one moment (ADR-0022, 12 §9.2, REQ-STU-004, T-STU-006/007). One evaluator serves a scanner's signal, a strategy's two gates and the
// Preview, so they cannot disagree. A condition reads completed bars only; missing, too few or stale bars are SKIP and a SKIP is never a PASS. A group evaluates its members
// in written order and stops at the first one that settles it; every condition then is PASS, FAIL, SKIP or NOT_EVALUATED, and all of them are recorded.
import type { Bar } from '../indicators'
import { ruleSeries, type RuleSeries } from './rules'
import { isSkipped, type Skipped } from './ruleKit'
import { STRIKE } from './catalogue'
import { nodeOf, type Group, type Leaf, type Node } from './scannerCheck'

export type Verdict = 'PASS' | 'FAIL' | 'SKIP'
export type Recorded = Verdict | 'NOT_EVALUATED'
/** What the market data can supply: the completed bars of a chart, or why it cannot. The chart is what a condition looks at (`on`) on one time frame; `scope` says which option strike `STRIKE` is. */
export interface Feed { bars(on: string, frame: string, scope: string): Bar[] | Skipped }
/** One condition's result, and where it is in the tree (the same `path` the check reports). `reason` is set for SKIP. */
export interface Recording { readonly path: readonly number[]; readonly on: string; readonly frame: string; readonly type: string; readonly result: Recorded; readonly reason?: string }
export interface Evaluation { readonly verdict: Verdict; readonly recorded: readonly Recording[] }
const UNITS: Readonly<Record<string, number>> = { m: 60_000, h: 3_600_000, d: 86_400_000 }
/** The length of a time frame such as `2m`, `1h` or `1d` in milliseconds, or NaN. */
export const frameMs = (frame: string): number => { const m = /^(\d+)([mhd])$/.exec(frame); return m === null ? Number.NaN : Number(m[1]) * (UNITS[m[2] ?? ''] ?? Number.NaN) }
/** A newest completed bar that closed more than this many frames ago is stale. */
const STALE_FRAMES = 3
/** The index of the last bar that had closed by `now`, or -1. Bars are in time order, `t` is the open. */
function lastClosed(bars: readonly Bar[], size: number, now: number): number {
  let lo = 0, hi = bars.length - 1, found = -1
  while (lo <= hi) { const mid = (lo + hi) >> 1; if ((bars[mid]?.t ?? Number.POSITIVE_INFINITY) + size <= now) { found = mid; lo = mid + 1 } else hi = mid - 1 }
  return found
}
interface Cached { readonly bars: Bar[]; readonly series: RuleSeries | Skipped }
export class Evaluator {
  private readonly cache = new Map<string, Cached | Skipped>()
  constructor(private readonly feed: Feed) {}
  private lookup(leaf: Leaf, scope: string): Cached | Skipped {
    const key = `${leaf.on === STRIKE ? scope : ''}|${leaf.on}|${leaf.frame}|${leaf.type}|${JSON.stringify(leaf.params)}`
    const hit = this.cache.get(key)
    if (hit !== undefined) return hit
    const bars = this.feed.bars(leaf.on, leaf.frame, scope)
    const made: Cached | Skipped = isSkipped(bars) ? bars : { bars, series: ruleSeries(leaf.type, leaf.params, bars) }
    this.cache.set(key, made)
    return made
  }
  /** One condition as of `now`: the result on the last bar that had closed by then. */
  private judge(leaf: Leaf, now: number, scope: string): { verdict: Verdict; reason?: string } {
    const size = frameMs(leaf.frame)
    if (!Number.isFinite(size)) return { verdict: 'SKIP', reason: `FRAME_UNKNOWN: "${leaf.frame}" is not a time frame.` }
    const got = this.lookup(leaf, scope)
    if (isSkipped(got)) return { verdict: 'SKIP', reason: got.skip }
    if (isSkipped(got.series)) return { verdict: 'SKIP', reason: got.series.skip }
    const i = lastClosed(got.bars, size, now)
    if (i < 0) return { verdict: 'SKIP', reason: 'NO_BARS: no completed bar yet.' }
    const closed = (got.bars[i]?.t ?? 0) + size
    if (now - closed > STALE_FRAMES * size) return { verdict: 'SKIP', reason: `STALE: the newest completed ${leaf.frame} bar closed ${String(Math.round((now - closed) / 60_000))} minutes ago.` }
    if (i + 1 < got.series.warmup) return { verdict: 'SKIP', reason: `INSUFFICIENT_BARS: needs ${String(got.series.warmup)} completed bars, has ${String(i + 1)}.` }
    const r = got.series.values[i]
    return r === null || r === undefined ? { verdict: 'SKIP', reason: 'NO_VALUE: the indicator has no value on this bar.' } : { verdict: r ? 'PASS' : 'FAIL' }
  }
  /** Evaluates a group or a condition. `out` is filled in written order; a condition not reached is NOT_EVALUATED. */
  private node(n: Node, path: readonly number[], now: number, scope: string, out: Recording[]): Verdict {
    if ('op' in n) return this.group(n, path, now, scope, out)
    const r = this.judge(n, now, scope)
    out.push({ path, on: n.on, frame: n.frame, type: n.type, result: r.verdict, ...(r.reason === undefined ? {} : { reason: r.reason }) })
    return r.verdict
  }
  /** ALL: every member PASS. NOT: every member FAIL (none is true). Both settle on the first member that is not. ANY: the first member that is PASS; a SKIP member does not block a later PASS. */
  private group(g: Group, path: readonly number[], now: number, scope: string, out: Recording[]): Verdict {
    const seen: Verdict[] = []
    let settled = false
    for (const [i, child] of g.items.entries()) {
      if (settled) { markNotEvaluated(child, [...path, i], out); continue }
      const raw = this.node(child, [...path, i], now, scope, out)
      const r = g.op === 'NOT' ? flip(raw) : raw
      seen.push(r)
      settled = g.op === 'ANY' ? r === 'PASS' : r !== 'PASS'
    }
    return g.op === 'ANY' ? (seen.includes('PASS') ? 'PASS' : seen.includes('SKIP') ? 'SKIP' : 'FAIL') : (seen.find((r) => r !== 'PASS') ?? 'PASS')
  }
  /** The verdict of a whole tree as of `now`, and every condition's recorded result. `scope` names the option strike that `STRIKE` means. */
  run(root: Group, now: number, scope = ''): Evaluation {
    const recorded: Recording[] = []
    return { verdict: this.group(root, [], now, scope, recorded), recorded }
  }
}
const flip = (v: Verdict): Verdict => (v === 'PASS' ? 'FAIL' : v === 'FAIL' ? 'PASS' : 'SKIP')
function markNotEvaluated(n: Node, path: readonly number[], out: Recording[]): void {
  if ('op' in n) { n.items.forEach((c, i) => { markNotEvaluated(c, [...path, i], out) }); return }
  out.push({ path, on: n.on, frame: n.frame, type: n.type, result: 'NOT_EVALUATED' })
}
/** A stored condition tree, or an empty group when it is not one. */
export const treeOf = (v: unknown): Group => { const n = nodeOf(v); return n !== null && 'op' in n ? n : { op: 'ALL', items: [] } }
