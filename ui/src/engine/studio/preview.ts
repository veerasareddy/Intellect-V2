// Preview (REQ-STU-006, 19-api): the draft run read-only over the last five sessions of recorded bars, so the owner sees what it would have done before it is applied.
// It places no order, sends no message and changes no subscription. The answer says which engine judged it (REPLAY) and that the bars are simulated.
import type { Check } from './scannerCheck'
import type { ReplayView } from './replay'
import { replayScanner, type Fire, type ScannerReplay, type Tally } from './replayScanner'
import { replayStrategy, type Event, type Heard, type Outcome } from './replayStrategy'
import type { Body, DefKind } from './types'

/** A scanner a strategy listens to, as it stands (its applied version, or its draft when it was never applied), and whether it passes its own check. */
export interface Listened { readonly id: string; readonly name: string; readonly body: Body; readonly valid: boolean }
export interface PreviewInput { readonly kind: DefKind; readonly body: Body; readonly check: Check; readonly view: ReplayView; readonly listened: readonly Listened[] }
export interface Skipped { readonly code: string; readonly count: number }
export interface PreviewResult {
  readonly engine: 'REPLAY'
  readonly label: string
  readonly kind: DefKind
  readonly draft_hash: string
  readonly sessions: number
  readonly from: number
  readonly to: number
  /** What happened, in the order the gates run: for a scanner `moments`, `passed`, `cooled`, `fired`; for a strategy `heard` and each outcome. */
  readonly counts: readonly { readonly key: string; readonly count: number }[]
  readonly samples: readonly Event[]
  readonly samples_total: number
  readonly skipped: readonly Skipped[]
  readonly conditions: readonly Tally[]
  readonly notes: readonly string[]
}
const LABEL = 'SIMULATED · replayed over the simulator\'s recorded bars'
const SAMPLE_LIMIT = 60
const QUIET: readonly Outcome[] = ['OUTSIDE_WINDOW', 'COOLING', 'NO_GO_WAIT']
const OUTCOMES: readonly Outcome[] = ['OUTSIDE_WINDOW', 'COOLING', 'ONLY_IF_FAILED', 'ONLY_IF_SKIPPED', 'NO_STRIKE', 'NO_GO_WAIT', 'NO_GO', 'INSUFFICIENT_DATA', 'BYPASSED', 'ENTRY']
const skippedList = (m: ReadonlyMap<string, number>): Skipped[] => [...m].map(([code, count]) => ({ code, count })).sort((a, b) => b.count - a.count || a.code.localeCompare(b.code))
const fireEvent = (f: Fire): Event => ({ ts: f.ts, outcome: 'SIGNAL', scanner: '', contract: f.contract, strike: f.strike, premium: f.premium, gates: [{ name: 'signal', verdict: 'PASS', recorded: f.recorded }] })
const tallies = (m: ReadonlyMap<string, Tally>): Tally[] => [...m.values()].sort((a, b) => a.gate.localeCompare(b.gate) || a.path.join('.').localeCompare(b.path.join('.'), undefined, { numeric: true }))
function scannerPart(r: ScannerReplay): Pick<PreviewResult, 'counts' | 'samples' | 'samples_total' | 'skipped' | 'conditions'> {
  const events = r.fires.map(fireEvent)
  return {
    counts: [{ key: 'moments', count: r.moments }, { key: 'passed', count: r.passed }, { key: 'cooled', count: r.cooled }, { key: 'fired', count: r.fires.length }],
    samples: events.slice(0, SAMPLE_LIMIT), samples_total: events.length, skipped: skippedList(r.skipped), conditions: tallies(r.tally),
  }
}
function strategyPart(input: PreviewInput, notes: string[]): Pick<PreviewResult, 'counts' | 'samples' | 'samples_total' | 'skipped' | 'conditions'> {
  const skipped = new Map<string, number>()
  const heard: Heard[] = input.listened.flatMap((s) => {
    if (!s.valid) { notes.push(`"${s.name}" does not pass its own check, so it was not replayed.`); return [] }
    const r = replayScanner(s.body, input.view)
    r.skipped.forEach((n, code) => { skipped.set(code, (skipped.get(code) ?? 0) + n) })
    return r.fires.map((f) => ({ ...f, scanner: s.name, trade: r.trade, side: r.side }))
  })
  const run = replayStrategy(input.body, input.view, heard)
  run.skipped.forEach((n, code) => { skipped.set(code, (skipped.get(code) ?? 0) + n) })
  const acted = (e: Event): boolean => e.outcome === 'ENTRY' || e.outcome === 'BYPASSED'
  const kept = run.events.filter((e) => !QUIET.includes(e.outcome))
  const shown = [...kept.filter(acted), ...kept.filter((e) => !acted(e))]
  return {
    counts: [{ key: 'heard', count: heard.length }, ...OUTCOMES.map((o) => ({ key: o, count: run.counts.get(o) ?? 0 }))],
    samples: shown.slice(0, SAMPLE_LIMIT), samples_total: shown.length, skipped: skippedList(skipped), conditions: tallies(run.tally),
  }
}
/** Runs a draft that passed its check over the recorded bars. */
export function runPreview(input: PreviewInput): PreviewResult {
  const { view } = input
  const notes: string[] = []
  const done = view.sessions.filter((s) => s.open < view.now)
  const part = input.kind === 'SCANNER' ? scannerPart(replayScanner(input.body, view)) : strategyPart(input, notes)
  if (input.kind === 'STRATEGY') notes.push('The limit on open trades is not judged: a preview places no trade that could stay open.')
  return { engine: 'REPLAY', label: LABEL, kind: input.kind, draft_hash: input.check.draft_hash, sessions: done.length, from: done[0]?.open ?? view.now, to: Math.min(view.now, done[done.length - 1]?.close ?? view.now), notes, ...part }
}
