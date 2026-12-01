// Choosing a strike for the chart: the strikes of one side, the one nearest the money to start on, and what the state of its history means in words.
import type { StrikeEntry, StrikeList } from '@/data/strikes'
export type Side = 'CALL' | 'PUT'
export const onSide = (list: StrikeList, side: Side): readonly StrikeEntry[] => list.strikes.filter((s) => s.side === side)
/** The strike nearest the money, or the first one when two are as near. */
export function nearest(list: StrikeList, side: Side): StrikeEntry | null {
  return [...onSide(list, side)].sort((a, b) => Math.abs(a.strike - list.atm) - Math.abs(b.strike - list.atm) || a.strike - b.strike)[0] ?? null
}
const STATE_TEXT: Readonly<Record<StrikeEntry['state'], string>> = {
  COMPLETE: 'Complete history',
  FILLING: 'History is still being filled',
  GAPPED: 'History has a gap that is being repaired',
  LISTED_LATE: 'Listed late, so it has less history than five sessions',
  VENDOR_UNAVAILABLE: 'The data vendor has no history for it',
  UNFILLED: 'No history yet',
}
export const stateText = (s: StrikeEntry['state']): string => STATE_TEXT[s]
/** Where a strike sits against the money, for the picker: "5955 (at the money)", "5960", "5900 · Listed late". */
export function optionLabel(s: StrikeEntry, atm: number, step: number): string {
  const money = Math.abs(s.strike - atm) < step / 2 ? ' (at the money)' : ''
  return `${String(s.strike)}${money}${s.state === 'COMPLETE' ? '' : ` · ${s.state === 'LISTED_LATE' ? 'listed late' : s.state.toLowerCase().replace('_', ' ')}`}`
}
/** The gap between neighbouring strikes of the list. */
export const stepOf = (list: StrikeList): number => {
  const xs = [...new Set(list.strikes.map((s) => s.strike))].sort((a, b) => a - b)
  return xs.length < 2 ? 1 : Math.min(...xs.slice(1).map((x, i) => x - (xs[i] ?? x)))
}
