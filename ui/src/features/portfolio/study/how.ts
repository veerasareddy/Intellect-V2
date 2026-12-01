import { exitView } from '@/shared/exits'
import type { TradeStudy } from '@/data/tradeStudy'
interface Step { readonly title: string; readonly text: string }
const words = (code: string): string => code.toLowerCase().replace(/_/g, ' ')
const VOG: Readonly<Record<string, string>> = { GO: 'The strike’s own chart agreed (VOG: go).', NO_GO: 'VOG said no-go.', BYPASSED: 'The strike’s own chart was not checked (VOG bypassed).', INSUFFICIENT_DATA: 'VOG had too little data.' }
/** How the trade was taken, in the order it happened: what started it, what checked it, how it was protected, and how it ended. Facts only: a fact the engine did not record is not written. */
export function howSteps(s: TradeStudy): Step[] {
  const first: Step = s.how.by_hand
    ? { title: 'Started by', text: 'You, by hand on the Manual page.' }
    : { title: 'Started by', text: `${s.how.scanner ?? 'A scanner'}${s.how.trigger === null ? '' : ` fired on ${words(s.how.trigger)}`}.` }
  const steps: Step[] = [first]
  if (!s.how.by_hand && s.how.vog !== null) steps.push({ title: 'Checked', text: VOG[s.how.vog] ?? `VOG: ${words(s.how.vog)}.` })
  const guard = [s.how.shield === null ? null : `${s.how.shield} shield`, s.how.target_pct === null ? null : `target +${String(s.how.target_pct)}%`].filter((x): x is string => x !== null)
  if (guard.length > 0) steps.push({ title: 'Protected by', text: `${guard.join(', ')}.` })
  steps.push({ title: 'Ended', text: `${exitView(s.exit_reason).label}.` })
  return steps
}
