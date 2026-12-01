import type { Catalogue, Check, ScannerBody } from '@/data/studio'
import { toneOf, type Step } from '@/shared/stepTypes'
import { usedFamilies } from './families'
import { countConditions, emptyRoot } from './tree'
type ScannerStep = 'signal' | 'indicators' | 'strikes'
const SIGNAL = new Set(['UNKNOWN_SYMBOL', 'DIRECTION_REQUIRED', 'COOLDOWN_INVALID'])
const STRIKES = new Set(['STRIKE_PRICE_INVALID', 'STRIKE_DELTA_INVALID'])
/** Which step of the scanner editor a problem belongs to, so each step can say there is something to fix in it. */
export const stepOfIssue = (issue: Check['issues'][number]): ScannerStep => (SIGNAL.has(issue.code) ? 'signal' : STRIKES.has(issue.code) ? 'strikes' : 'indicators')
const word = (n: number, one: string, many: string): string => `${String(n)} ${n === 1 ? one : many}`
/** The steps of the scanner editor in order: the signal, the conditions, and the strike limits only when a condition looks at the option strike. */
export function scannerSteps(body: ScannerBody, issues: Check['issues'], looksAtStrike: boolean, catalogue: Pick<Catalogue, 'rules'>): Step[] {
  const bad = (s: ScannerStep): number => issues.filter((i) => stepOfIssue(i) === s).length
  const side = body.direction === 'CALL' ? 'Buy a call' : body.direction === 'PUT' ? 'Buy a put' : 'Side not chosen'
  const root = body.root ?? emptyRoot()
  const n = countConditions(root)
  const used = usedFamilies(root, catalogue)
  const steps: Step[] = [
    { key: 'signal', title: 'Signal', summary: `${side} on ${body.trade === undefined || body.trade === '' ? 'no instrument yet' : body.trade}`, tone: toneOf(bad('signal')) },
    { key: 'indicators', title: 'Indicators', summary: n === 0 ? 'None yet' : `${used.join(' · ')} (${word(n, 'condition', 'conditions')})`, tone: toneOf(bad('indicators')) },
  ]
  if (looksAtStrike && body.strike) steps.push({ key: 'strikes', title: 'Strikes', summary: `premium ${String(body.strike.price_min)}–${String(body.strike.price_max)}, delta ${String(body.strike.delta_min)}–${String(body.strike.delta_max)}`, tone: toneOf(bad('strikes')) })
  return steps
}
