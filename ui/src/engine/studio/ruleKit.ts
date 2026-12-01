// The small pieces every rule is built from (12 §9.2, REQ-STU-004). A rule is judged on completed bars only, and a value that is not there is `null`, which the evaluator
// reads as SKIP and never as PASS. Nothing here knows about market data sources or time frames.
import type { Bar } from '../indicators'
/** One condition on one bar: true (PASS), false (FAIL) or null (SKIP, the data to judge it is not there). */
export type Tri = boolean | null
/** A rule that cannot be judged at all with the data it was given, and why. */
export interface Skipped { readonly skip: string }
export type Judge = (i: number) => Tri
export type Params = Readonly<Record<string, unknown>>
/** Builds the judge for one rule over the completed bars of one chart, or says it cannot. */
export type Builder = (p: Params, bars: Bar[]) => Judge | Skipped
export const isSkipped = (v: unknown): v is Skipped => typeof v === 'object' && v !== null && 'skip' in v
export const num = (p: Params, key: string): number => { const v = p[key]; return typeof v === 'number' ? v : Number.NaN }
export const str = (p: Params, key: string): string => { const v = p[key]; return typeof v === 'string' ? v : '' }
/** The value at an index, or NaN when there is none (before the start, or not yet seeded). */
export const at = (a: readonly number[], i: number): number => a[i] ?? Number.NaN
export const closes = (bars: Bar[]): number[] => bars.map((b) => b.c)
export const hasVolume = (bars: Bar[]): boolean => bars.some((b) => (b.v ?? 0) > 0)
export const NO_VOLUME: Skipped = { skip: 'NO_VOLUME: the feed supplies no volume for this chart, so this condition cannot be judged.' }
const ok = (...v: number[]): boolean => v.every((x) => Number.isFinite(x))
/** `x` is above or below `y`; null when either is missing. */
export const side = (x: number, y: number, relation: string): Tri => (ok(x, y) ? (relation === 'above' ? x > y : x < y) : null)
/** The line `x` moved from one side of `y` to the other between two bars. Touching counts as the old side, so a cross is one bar and only one. */
export const cross = (x0: number, y0: number, x1: number, y1: number, direction: string): Tri => {
  if (!ok(x0, y0, x1, y1)) return null
  return direction === 'above' ? x0 <= y0 && x1 > y1 : x0 >= y0 && x1 < y1
}
/** True when any bar of the last `bars` judged true; SKIP when none did and one could not be judged. */
export function within(judge: Judge, i: number, bars: number): Tri {
  let missing = false
  for (let j = i - bars + 1; j <= i; j++) { const r = judge(j); if (r === true) return true; if (r === null) missing = true }
  return missing ? null : false
}
/** True when every bar of the last `bars` judged true; SKIP when one could not be judged and none failed. */
export function holds(judge: Judge, i: number, bars: number): Tri {
  let missing = false
  for (let j = i - bars + 1; j <= i; j++) { const r = judge(j); if (r === false) return false; if (r === null) missing = true }
  return missing ? null : true
}
