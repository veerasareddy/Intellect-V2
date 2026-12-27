import { exitView } from '@/shared/exits'
import type { StudyView } from './view'

interface Step { readonly title: string; readonly text: string }
const words = (code: string): string => code.toLowerCase().replace(/_/g, ' ')
const VOG: Readonly<Record<string, string>> = { GO: 'The strike’s own chart agreed (VOG: go).', NO_GO: 'VOG said no-go.', BYPASSED: 'The strike’s own chart was not checked (VOG bypassed).', INSUFFICIENT_DATA: 'VOG had too little data.' }

function started({ by }: StudyView): string {
  if (by.kind === 'HAND') return 'You, by hand on the Manual page.'
  if (by.kind === 'OUTSIDE') return 'An order placed outside Intellect.'
  // The engine sends the trigger in words already; a code is written out.
  return `${by.scanner ?? 'A scanner'}${by.trigger === null ? '' : ` fired on ${by.trigger.includes(' ') ? by.trigger : words(by.trigger)}`}.`
}

/** How the trade was taken, in the order it happened: what started it, what checked it, how it was protected, and how it ended. Facts only: a fact the engine did not record is not written. */
export function howSteps(s: StudyView): Step[] {
  const steps: Step[] = [{ title: 'Started by', text: started(s) }]
  if (s.by.kind === 'SCANNER' && s.vog !== null) steps.push({ title: 'Checked', text: VOG[s.vog] ?? `VOG: ${words(s.vog)}.` })
  const guard = [s.shield === null ? null : `${s.shield} shield`, s.target === null ? null : `target ${s.target}`].filter((x): x is string => x !== null)
  if (guard.length > 0) steps.push({ title: 'Protected by', text: `${guard.join(', ')}.` })
  if (s.exit !== null) steps.push({ title: 'Ended', text: `${exitView(s.exitReason).label}.` })
  return steps
}
