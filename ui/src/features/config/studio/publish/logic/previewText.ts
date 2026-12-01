// What a preview says, in the owner's words (REQ-STU-016: the screen shows what the engine returned; it evaluates nothing). Pure functions over the engine's answer.
import type { Preview, PreviewOutcome, PreviewTally } from '@/data/studioPublish'
export const OUTCOME_TEXT: Readonly<Record<PreviewOutcome, string>> = {
  SIGNAL: 'Fired',
  ENTRY: 'Would enter',
  BYPASSED: 'Would enter, strike check bypassed',
  OUTSIDE_WINDOW: 'Outside its trade windows',
  COOLING: 'Waiting after its last entry',
  ONLY_IF_FAILED: 'Market check said no',
  ONLY_IF_SKIPPED: 'Market check could not be judged',
  NO_STRIKE: 'No strike found',
  NO_GO_WAIT: 'Waiting after a NO-GO',
  NO_GO: 'Strike check said NO-GO',
  INSUFFICIENT_DATA: 'Strike had too little data',
}
/** Why a moment could not be judged, in plain words. A code the screen does not know is shown as the engine sent it. */
const SKIP_TEXT: Readonly<Record<string, string>> = {
  INSUFFICIENT_BARS: 'Not enough completed bars yet, as at the start of the replay',
  STALE: 'The newest bar was too old to use, as at the start of a session',
  NO_BARS: 'No completed bar yet',
  NO_VALUE: 'The indicator had no value on that bar',
  FRAME_NOT_BUILT: 'The simulator builds 1m to 15m bars. A 30m, 1h or 1d condition cannot be judged yet',
  NOT_BUILT: 'The trend decision is not built into the simulator yet',
  NO_VOLUME: 'The feed supplies no volume, so a volume condition cannot be judged',
  NO_STRIKE_IN_BAND: 'No strike was inside the premium and delta limits',
  NO_STRIKE: 'No option strike was chosen to look at',
  INSUFFICIENT_DATA: 'A strike had too little history for the strike check',
}
export const skipText = (code: string): string => SKIP_TEXT[code] ?? code
const GATE_TEXT: Readonly<Record<string, string>> = { signal: 'Scanner conditions', only_if: 'Market check', confirm: 'Strike check' }
export const gateText = (name: string): string => GATE_TEXT[name] ?? name
const count = (p: Preview, key: string): number => p.counts.find((c) => c.key === key)?.count ?? 0
const plural = (n: number, one: string, many: string): string => `${String(n)} ${n === 1 ? one : many}`
/** How many times the draft fired (a scanner) or entered (a strategy). */
const results = (p: Preview): number => (p.kind === 'SCANNER' ? count(p, 'fired') : count(p, 'ENTRY') + count(p, 'BYPASSED'))
export function headline(p: Preview): string {
  const span = `in the last ${plural(p.sessions, 'session', 'sessions')}`
  const n = results(p)
  if (p.kind === 'SCANNER') return n === 0 ? `It would not have fired ${span}.` : `It would have fired ${plural(n, 'time', 'times')} ${span}.`
  const heard = count(p, 'heard')
  if (heard === 0) return `The scanners it listens to did not fire ${span}, so it would not have entered anything.`
  return n === 0 ? `It would not have entered a trade ${span}. It heard ${plural(heard, 'signal', 'signals')}.` : `It would have entered ${plural(n, 'trade', 'trades')} ${span}, from ${plural(heard, 'signal', 'signals')}.`
}
const SCANNER_LINES: readonly (readonly [string, string])[] = [['moments', 'moments judged'], ['passed', 'with every condition true'], ['cooled', 'held back by the cooldown'], ['fired', 'fired']]
/** The steps a draft went through, each with its count; a step nothing reached is left out. */
export function funnel(p: Preview): { readonly key: string; readonly count: number; readonly text: string }[] {
  if (p.kind === 'SCANNER') return SCANNER_LINES.map(([key, text]) => ({ key, count: count(p, key), text }))
  const dropped = p.counts.filter((c) => c.key !== 'heard' && c.count > 0).map((c) => ({ key: c.key, count: c.count, text: OUTCOME_TEXT[c.key as PreviewOutcome].toLowerCase() }))
  return [{ key: 'heard', count: count(p, 'heard'), text: 'signals heard' }, ...dropped]
}
/** Which condition a tally row is: its name from the catalogue, and what it looked at. */
export function conditionText(t: PreviewTally, labelOf: (type: string) => string, strike: string): string {
  return `${labelOf(t.type)} · ${t.on === strike ? 'the option strike' : t.on} · ${t.frame}`
}
export const share = (n: number, total: number): string => (total === 0 ? '—' : `${String(Math.round((n / total) * 100))}%`)
