// Choosing a strike for the chart: the strikes of one side, the one at the money to start on, and what
// the state of its history means in words.
import type { StrikeHistory, Strikes } from '@/contract/types'

export type Side = StrikeHistory['side']
export const onSide = (list: Strikes, side: Side): readonly StrikeHistory[] => list.strikes.filter((s) => s.side === side)

const atMoney = (s: StrikeHistory, atm: string | null): boolean => atm !== null && Number(s.strike) === Number(atm)

/** The strike the engine calls at the money, or the first one while it names none. */
export function starting(list: Strikes, side: Side): StrikeHistory | null {
  const own = onSide(list, side)
  return own.find((s) => atMoney(s, list.atm_strike)) ?? own[0] ?? null
}

const STATE_TEXT: Readonly<Record<StrikeHistory['state'], string>> = {
  COMPLETE: 'Complete history',
  FILLING: 'History is still being filled',
  GAPPED: 'History has a gap that is being repaired',
  LISTED_LATE: 'Listed late, so it has less history than five sessions',
  VENDOR_UNAVAILABLE: 'The data vendor has no history for it',
  UNFILLED: 'No history yet',
}
export const stateText = (s: StrikeHistory['state']): string => STATE_TEXT[s]

/** Where a strike sits against the money, for the picker: "5955 (at the money)", "5960", "5900 · listed late". */
export function optionLabel(s: StrikeHistory, atm: string | null): string {
  const money = atMoney(s, atm) ? ' (at the money)' : ''
  return `${String(Number(s.strike))}${money}${s.state === 'COMPLETE' ? '' : ` · ${s.state.toLowerCase().replaceAll('_', ' ')}`}`
}
