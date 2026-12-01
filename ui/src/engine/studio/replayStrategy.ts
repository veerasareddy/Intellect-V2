// Replaying a strategy over the recorded bars (REQ-STU-006, REQ-SIG-006): each signal its scanners fired is taken through the gates in the order the engine uses: trade window,
// cooling, "Only if" (the market must agree), strike selection, then "Confirm on the strike's chart" with its data rules. Read-only. The open-trade limit is not judged,
// because a preview places no trade that could stay open.
import { STRIKE } from './catalogue'
import { Evaluator, treeOf, type Recording, type Verdict } from './evaluate'
import { closeAt, codeOf, count, tallyInto, type Fire, type Tally } from './replayScanner'
import type { ReplayView, StrikeChart } from './replay'
import { isSkipped } from './ruleKit'
import { isRecord, text } from './scannerCheck'
import type { Body } from './types'

export type Outcome = 'SIGNAL' | 'ENTRY' | 'BYPASSED' | 'OUTSIDE_WINDOW' | 'COOLING' | 'ONLY_IF_FAILED' | 'ONLY_IF_SKIPPED' | 'NO_STRIKE' | 'NO_GO_WAIT' | 'NO_GO' | 'INSUFFICIENT_DATA'
export interface GateRun { readonly name: string; readonly verdict: Verdict; readonly recorded: readonly Recording[]; readonly note?: string }
export interface Event { readonly ts: number; readonly outcome: Outcome; readonly scanner: string; readonly contract: string | null; readonly strike: number | null; readonly premium: number | null; readonly gates: readonly GateRun[] }
/** A signal a scanner fired, with the scanner that fired it, what it trades and which side. */
export interface Heard extends Fire { readonly scanner: string; readonly trade: string; readonly side: 'CALL' | 'PUT' }
export interface StrategyReplay { readonly events: Event[]; readonly counts: Map<string, number>; readonly skipped: Map<string, number>; readonly tally: Map<string, Tally> }
const obj = (v: unknown): Record<string, unknown> => (isRecord(v) ? v : {})
const numOf = (v: unknown, fallback: number): number => (typeof v === 'number' ? v : fallback)
const zones = new Map<string, Intl.DateTimeFormat>()
/** Minutes after midnight at time `t` in the zone the windows are written in. */
function minuteOfDay(t: number, zone: string): number {
  const fmt = zones.get(zone) ?? new Intl.DateTimeFormat('en-GB', { timeZone: zone, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })
  zones.set(zone, fmt)
  const parts = fmt.formatToParts(t)
  return Number(parts.find((p) => p.type === 'hour')?.value ?? 0) * 60 + Number(parts.find((p) => p.type === 'minute')?.value ?? 0)
}
const minutes = (hhmm: unknown): number => { const m = /^(\d\d):(\d\d)$/.exec(typeof hhmm === 'string' ? hhmm : ''); return m === null ? Number.NaN : Number(m[1]) * 60 + Number(m[2]) }
const inWindow = (t: number, body: Body): boolean => {
  const at = minuteOfDay(t, text(body.time_zone))
  return (Array.isArray(body.windows) ? body.windows : []).map(obj).some((w) => at >= minutes(w.from) && at < minutes(w.to))
}
const side = (s: 'CALL' | 'PUT'): 'C' | 'P' => (s === 'PUT' ? 'P' : 'C')
interface Pick { readonly sc: StrikeChart; readonly premium: number | null }
export function replayStrategy(body: Body, view: ReplayView, heard: readonly Heard[]): StrategyReplay {
  return new Run(body, view).all(heard)
}
class Run {
  private readonly out: StrategyReplay = { events: [], counts: new Map(), skipped: new Map(), tally: new Map() }
  private readonly charts = new Map<string, StrikeChart>()
  private readonly loaded = new Map<string, StrikeChart[]>()
  private readonly wait = new Map<string, number>()
  private lastEntry = Number.NEGATIVE_INFINITY
  private readonly ev: Evaluator
  constructor(private readonly body: Body, private readonly view: ReplayView) {
    this.ev = new Evaluator({ bars: (on, frame, scope) => (on === STRIKE ? (this.charts.get(scope)?.bars(frame) ?? { skip: 'NO_STRIKE: no option strike was chosen to look at.' }) : view.chart(on, frame)) })
  }
  all(heard: readonly Heard[]): StrategyReplay {
    for (const h of [...heard].sort((a, b) => a.ts - b.ts || a.scanner.localeCompare(b.scanner))) {
      const e = this.decide(h)
      this.out.events.push(e)
      count(this.out.counts, e.outcome)
      if (e.outcome === 'ENTRY' || e.outcome === 'BYPASSED') this.lastEntry = e.ts
    }
    return this.out
  }
  private strikes(trade: string, s: 'CALL' | 'PUT'): StrikeChart[] {
    const key = `${trade}:${s}`
    const got = this.loaded.get(key) ?? [...this.view.strikes(trade, side(s))]
    this.loaded.set(key, got)
    got.forEach((c) => { this.charts.set(c.contract, c) })
    return got
  }
  private run(gate: string, tree: unknown, t: number, scope = ''): GateRun {
    const r = this.ev.run(treeOf(tree), t, scope)
    tallyInto(this.out.tally, gate, r.recorded)
    if (r.verdict === 'SKIP') count(this.out.skipped, codeOf(r.recorded.find((x) => x.result === 'SKIP')?.reason))
    return { name: gate, verdict: r.verdict, recorded: r.recorded }
  }
  /** The strike the scanner named, or else the one of the strategy's side nearest the delta it aims for, among those that traded at `t`. */
  private pick(h: Heard): Pick | null {
    const all = this.strikes(h.trade, h.side)
    if (h.contract !== null) { const sc = all.find((c) => c.contract === h.contract); return sc === undefined ? null : { sc, premium: h.premium } }
    const target = numOf(obj(this.body.buy).target_delta, 0.3)
    const ranked = all.flatMap((sc) => { const b = sc.bars('2m'); const px = isSkipped(b) ? null : closeAt(b, 120_000, h.ts); return px === null || px.c <= 0 ? [] : [{ sc, premium: px.c, away: Math.abs(sc.deltaAt(h.ts) - target) }] }).filter((x) => Number.isFinite(x.away))
    return ranked.sort((a, b) => a.away - b.away || a.sc.strike - b.sc.strike)[0] ?? null
  }
  /** The VOG data rules (12 §6): enough bars, a recent newest bar, enough bars from this session. Names what is short, or nothing. */
  private short(sc: StrikeChart, t: number): string | null {
    const c = obj(this.body.confirm)
    const bars = sc.bars('2m')
    const have = isSkipped(bars) ? null : closeAt(bars, 120_000, t)
    const min = numOf(c.min_bars, 0)
    if (have === null || have.n < min) return `bars:${String(have?.n ?? 0)}/${String(min)}`
    if ((t - have.end) / 60_000 > numOf(c.max_last_bar_age_min, Number.POSITIVE_INFINITY)) return 'last_bar_age'
    const open = this.view.sessions.find((s) => t > s.open && t <= s.close)?.open ?? t
    const fresh = numOf(c.fresh_bars, 0)
    const inSession = isSkipped(bars) ? 0 : bars.filter((b) => b.t >= open && b.t + 120_000 <= t).length
    return inSession < fresh ? `fresh_bars:${String(inSession)}/${String(fresh)}` : null
  }
  /** VOG: GO, NO_GO (and the wait that follows), or INSUFFICIENT_DATA, which is a reject unless the strategy bypasses it. */
  private confirm(h: Heard, pick: Pick): { outcome: Outcome; gate: GateRun | null } {
    const c = obj(this.body.confirm)
    if (c.preset === undefined || c.preset === 'OFF') return { outcome: 'ENTRY', gate: null }
    const lack = this.short(pick.sc, h.ts)
    const insufficient = (gate: GateRun | null): { outcome: Outcome; gate: GateRun | null } => ({ outcome: c.bypass_when_short === true ? 'BYPASSED' : 'INSUFFICIENT_DATA', gate })
    if (lack !== null) { count(this.out.skipped, 'INSUFFICIENT_DATA'); return insufficient({ name: 'confirm', verdict: 'SKIP', recorded: [], note: lack }) }
    const gate = this.run('confirm', c.root, h.ts, pick.sc.contract)
    if (gate.verdict === 'PASS') return { outcome: 'ENTRY', gate }
    if (gate.verdict === 'SKIP') return insufficient(gate)
    this.wait.set(pick.sc.contract, h.ts + numOf(c.no_go_cooldown_s, 300) * 1000)
    return { outcome: 'NO_GO', gate }
  }
  private decide(h: Heard): Event {
    const base = { ts: h.ts, scanner: h.scanner, contract: h.contract, strike: h.strike, premium: h.premium }
    if (!inWindow(h.ts, this.body)) return { ...base, outcome: 'OUTSIDE_WINDOW', gates: [] }
    if (h.ts - this.lastEntry < numOf(this.body.cooldown_minutes, 0) * 60_000) return { ...base, outcome: 'COOLING', gates: [] }
    const only = obj(obj(this.body.only_if)[h.side])
    const gates: GateRun[] = []
    if (only.preset !== undefined && only.preset !== 'OFF') {
      const g = this.run('only_if', only.root, h.ts)
      gates.push(g)
      if (g.verdict !== 'PASS') return { ...base, outcome: g.verdict === 'FAIL' ? 'ONLY_IF_FAILED' : 'ONLY_IF_SKIPPED', gates }
    }
    const pick = this.pick(h)
    if (pick === null) return { ...base, outcome: 'NO_STRIKE', gates }
    const chosen = { ...base, contract: pick.sc.contract, strike: pick.sc.strike, premium: pick.premium }
    if (h.ts < (this.wait.get(pick.sc.contract) ?? Number.NEGATIVE_INFINITY)) return { ...chosen, outcome: 'NO_GO_WAIT', gates }
    const c = this.confirm(h, pick)
    return { ...chosen, outcome: c.outcome, gates: c.gate === null ? gates : [...gates, c.gate] }
  }
}
