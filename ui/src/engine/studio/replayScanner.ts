// Replaying a scanner over the recorded bars (REQ-STU-006, REQ-SIG-003, REQ-SIG-010): it is judged once at every close of its smallest time frame, on completed bars only,
// and fires at most one strike per direction, the one nearest the middle of its premium band, with its cooldown kept per contract. Read-only: nothing is placed or sent.
import type { Bar } from '../indicators'
import { STRIKE } from './catalogue'
import { Evaluator, frameMs, type Feed, type Recording, type Verdict } from './evaluate'
import type { ReplayView, StrikeChart } from './replay'
import { isSkipped } from './ruleKit'
import { leaves, rootOf, strikeOf, text, type Group } from './scannerCheck'
import type { Body } from './types'

/** One time the scanner fired. `contract` is null for a scanner that does not look at option strikes: the strategy that hears it picks the strike. */
export interface Fire { readonly ts: number; readonly contract: string | null; readonly strike: number | null; readonly premium: number | null; readonly recorded: readonly Recording[] }
/** How one condition fared over the replay, by its place in the tree. */
export interface Tally { readonly gate: string; readonly path: readonly number[]; readonly type: string; readonly on: string; readonly frame: string; pass: number; fail: number; skip: number; not_evaluated: number }
export interface ScannerReplay {
  readonly fires: Fire[]
  /** Moments the scanner was judged, moments its conditions were all true, and moments the cooldown held a fire back. */
  moments: number
  passed: number
  cooled: number
  readonly skipped: Map<string, number>
  readonly tally: Map<string, Tally>
  readonly side: 'CALL' | 'PUT'
  readonly trade: string
}
/** The reason code of a recorded SKIP: the word before the colon. */
export const codeOf = (reason: string | undefined): string => (reason ?? 'NO_VALUE').split(':')[0] ?? 'NO_VALUE'
/** The close of the last bar that had closed by `t`, and when. */
export function closeAt(bars: readonly Bar[], size: number, t: number): { c: number; n: number; end: number } | null {
  let lo = 0, hi = bars.length - 1, found = -1
  while (lo <= hi) { const mid = (lo + hi) >> 1; if ((bars[mid]?.t ?? Number.POSITIVE_INFINITY) + size <= t) { found = mid; lo = mid + 1 } else hi = mid - 1 }
  const b = bars[found]
  return b === undefined ? null : { c: b.c, n: found + 1, end: b.t + size }
}
/** Every moment a replay judges: each close of the step inside each session, up to the latest recorded moment. */
export function momentsOf(view: ReplayView, step: number): number[] {
  return view.sessions.flatMap((s) => { const out: number[] = []; for (let t = s.open + step; t <= Math.min(s.close, view.now); t += step) out.push(t); return out })
}
export function tallyInto(into: Map<string, Tally>, gate: string, recorded: readonly Recording[]): void {
  for (const r of recorded) {
    const key = `${gate}:${r.path.join('.')}`
    const t = into.get(key) ?? { gate, path: r.path, type: r.type, on: r.on, frame: r.frame, pass: 0, fail: 0, skip: 0, not_evaluated: 0 }
    if (r.result === 'PASS') t.pass++; else if (r.result === 'FAIL') t.fail++; else if (r.result === 'SKIP') t.skip++; else t.not_evaluated++
    into.set(key, t)
  }
}
/** The feed of one replay: an instrument's or the VIX's chart, or the chart of the strike `scope` names. */
export function feedOf(view: ReplayView, strikes: readonly StrikeChart[]): Feed {
  const byContract = new Map(strikes.map((s) => [s.contract, s]))
  return { bars: (on, frame, scope) => (on === STRIKE ? (byContract.get(scope)?.bars(frame) ?? { skip: 'NO_STRIKE: no option strike was chosen to look at.' }) : view.chart(on, frame)) }
}
const stepOf = (root: Group): number => leaves(root).map((l) => frameMs(l.frame)).filter((x) => Number.isFinite(x)).reduce((m, x) => Math.min(m, x), 120_000)
/** One judged candidate: the strike it was judged on (none for a scanner that does not look at strikes), its premium, and every condition's result. */
interface Judged { readonly verdict: Verdict; readonly sc: StrikeChart | null; readonly premium: number | null; readonly recorded: readonly Recording[] }
function firstSkip(recorded: readonly Recording[]): string | undefined { return recorded.find((r) => r.result === 'SKIP')?.reason }
/** The strikes of the scanner's side whose premium and delta are inside its bands at `t`, with their premium. */
function inBand(strikes: readonly StrikeChart[], body: Body, t: number): { sc: StrikeChart; premium: number }[] {
  const band = strikeOf(body)
  return strikes.flatMap((sc) => {
    const bars = sc.bars('2m')
    const px = isSkipped(bars) ? null : closeAt(bars, 120_000, t)
    const d = sc.deltaAt(t)
    return px !== null && px.c >= band.price_min && px.c <= band.price_max && d >= band.delta_min && d <= band.delta_max ? [{ sc, premium: px.c }] : []
  })
}
/** Every candidate judged at `t`: each strike in the bands, or the one chart when the scanner does not look at strikes. */
function judgeAt(ev: Evaluator, root: Group, body: Body, strikes: readonly StrikeChart[], t: number): Judged[] {
  if (strikes.length === 0) { const e = ev.run(root, t); return [{ verdict: e.verdict, sc: null, premium: null, recorded: e.recorded }] }
  return inBand(strikes, body, t).map((c) => { const e = ev.run(root, t, c.sc.contract); return { verdict: e.verdict, sc: c.sc, premium: c.premium, recorded: e.recorded } })
}
/** The strike nearest the middle of the premium band (REQ-SIG-003); the lower strike when two are as near. */
function nearestMiddle(from: readonly Judged[], body: Body): Judged | undefined {
  const band = strikeOf(body), mid = (band.price_min + band.price_max) / 2
  const away = (j: Judged): number => Math.abs((j.premium ?? mid) - mid)
  return [...from].sort((a, b) => away(a) - away(b) || (a.sc?.strike ?? 0) - (b.sc?.strike ?? 0))[0]
}
export const count = (m: Map<string, number>, key: string): void => { m.set(key, (m.get(key) ?? 0) + 1) }
const keyOf = (j: Judged): string => j.sc?.contract ?? ''
/** A moment nothing passed: name why when it was not simply that the conditions were false (data missing, or no strike inside the bands). */
function noteMiss(skipped: Map<string, number>, judged: readonly Judged[], looksAtStrikes: boolean): void {
  const skip = judged.find((j) => j.verdict === 'SKIP')
  if (skip !== undefined) count(skipped, codeOf(firstSkip(skip.recorded)))
  else if (looksAtStrikes && judged.length === 0) count(skipped, 'NO_STRIKE_IN_BAND')
}
/** Replays a scanner draft or version over the recorded bars. `body` is assumed to have passed its check. */
export function replayScanner(body: Body, view: ReplayView): ScannerReplay {
  const root = rootOf(body)
  const side = body.direction === 'PUT' ? 'PUT' : 'CALL'
  const trade = text(body.trade)
  const strikes = leaves(root).some((l) => l.on === STRIKE) ? view.strikes(trade, side === 'PUT' ? 'P' : 'C') : []
  const ev = new Evaluator(feedOf(view, strikes))
  const out: ScannerReplay = { fires: [], moments: 0, passed: 0, cooled: 0, skipped: new Map(), tally: new Map(), side, trade }
  const cooldown = (typeof body.cooldown_seconds === 'number' ? body.cooldown_seconds : 60) * 1000
  const last = new Map<string, number>()
  for (const t of momentsOf(view, stepOf(root))) {
    out.moments++
    const judged = judgeAt(ev, root, body, strikes, t)
    judged.forEach((j) => { tallyInto(out.tally, 'signal', j.recorded) })
    const passing = judged.filter((j) => j.verdict === 'PASS')
    if (passing.length === 0) { noteMiss(out.skipped, judged, strikes.length > 0); continue }
    out.passed++
    const best = nearestMiddle(passing.filter((j) => t - (last.get(keyOf(j)) ?? Number.NEGATIVE_INFINITY) >= cooldown), body)
    if (best === undefined) { out.cooled++; continue }
    last.set(keyOf(best), t)
    out.fires.push({ ts: t, contract: best.sc?.contract ?? null, strike: best.sc?.strike ?? null, premium: best.premium, recorded: best.recorded })
  }
  return out
}
