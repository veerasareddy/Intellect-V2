// Option history state of one contract, recomputed from its stored bars and never trusted from memory (REQ-MD-018, 11 §4a, ADR-0017). The OSS, the VOG and the Moxy
// aggregate read only COMPLETE contracts. COMPLETE means all four: at least the minimum bars, history reaching back over the retention window (5 sessions, REQ-MD-007)
// or to the contract's listing time when that is later, no hole in the bars, and a newest bar that is current. Nothing is ever filled in with invented bars.
import { RETENTION_START, type OptState } from './market'
export type HistoryState = 'COMPLETE' | 'FILLING' | 'GAPPED' | 'LISTED_LATE' | 'VENDOR_UNAVAILABLE' | 'UNFILLED'
export interface HistoryRules {
  /** The lane's VOG minimum bars of the series' own frame. */
  readonly minBars: number
  /** Where the retention window begins: the open of the oldest session kept. */
  readonly windowStart: number
  /** How long one bar is, in milliseconds. */
  readonly barMs: number
  /** The newest bar may be this old, in minutes, and still count as current. */
  readonly maxAgeMin: number
}
export interface History {
  readonly state: HistoryState
  readonly bars: number
  /** Trading days the bars cover. */
  readonly sessions: number
  /** Why, in words, when it is not COMPLETE. */
  readonly reason: string | null
}
const DAY_MS = 86_400_000
const dayOf = (t: number): number => Math.floor(t / DAY_MS)
/** Bars with a hole between them on the same day: a stretch with no bar. A gap overnight or over a weekend is the market being closed, not a hole. */
function holes(times: readonly number[], barMs: number): number {
  return times.reduce((n, t, i) => { const before = times[i - 1]; return before !== undefined && dayOf(before) === dayOf(t) && t - before > barMs * 1.5 ? n + 1 : n }, 0)
}
/** The state of one contract from the start times of its stored bars (oldest first), when it was listed, and the time now. */
export function historyOf(times: readonly number[], listedAt: number, now: number, rules: HistoryRules): History {
  const bars = times.length
  const first = times[0]
  const last = times[bars - 1]
  if (first === undefined || last === undefined) return { state: 'UNFILLED', bars: 0, sessions: 0, reason: 'No bars yet.' }
  const sessions = new Set(times.map(dayOf)).size
  const base = { bars, sessions }
  const listedLate = listedAt > rules.windowStart + rules.barMs
  if (bars < rules.minBars) return { ...base, state: listedLate ? 'LISTED_LATE' : 'FILLING', reason: `${String(bars)} of ${String(rules.minBars)} bars${listedLate ? '; listed late, so scanned once it has them' : ''}.` }
  const hole = holes(times, rules.barMs)
  if (hole > 0) return { ...base, state: 'GAPPED', reason: `${String(hole)} ${hole === 1 ? 'hole' : 'holes'} in the bars.` }
  const age = (now - last) / 60_000
  if (age > rules.maxAgeMin) return { ...base, state: 'GAPPED', reason: `The newest bar is ${String(Math.round(age))} minutes old.` }
  if (first > Math.max(rules.windowStart, listedAt) + rules.barMs) return { ...base, state: 'FILLING', reason: 'History does not yet reach back over the whole window.' }
  return { ...base, state: 'COMPLETE', reason: null }
}
/** Readiness of an instrument (REQ-MD-022): the share of fillable contracts that are COMPLETE. A contract listed late or one no vendor can supply is named and left out of the count. */
export function readiness(states: readonly HistoryState[]): { fillable: number; complete: number; pct: number | null } {
  const fillable = states.filter((s) => s !== 'LISTED_LATE' && s !== 'VENDOR_UNAVAILABLE').length
  const complete = states.filter((s) => s === 'COMPLETE').length
  return { fillable, complete, pct: fillable === 0 ? null : Math.round((complete / fillable) * 1000) / 10 }
}
/** The rules in force for an option's 2-minute bars: the lane's minimum, the five-session window, and a newest bar no older than the configured minutes. */
export const rulesFor = (minBars: number, maxAgeMin: number): HistoryRules => ({ minBars, windowStart: RETENTION_START, barMs: 120_000, maxAgeMin })
/** The state of one simulated option, from the bars it has stored. */
export const historyOfOption = (o: OptState, now: number, rules: HistoryRules): History => historyOf(o.bars['2m'].bars.map((b) => b.t), o.listedAt, now, rules)
