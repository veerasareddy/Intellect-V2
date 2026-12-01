import { useState } from 'react'
import { scannerBodyOf, type Catalogue, type DefinitionDetail, type ScannerBody, type ScannerGroup } from '@/data/studio'
import { Steps } from '@/shared/Steps'
import { ConditionTree } from './ConditionTree'
import { DraftBar } from './DraftBar'
import { Publish } from '../publish/Publish'
import type { Result } from '../lifecycle'
import { families } from './logic/families'
import { emptyRoot, looksAtStrike } from './logic/tree'
import { scannerSteps, stepOfIssue } from './logic/steps'
import { where } from './logic/where'
import { SignalFields } from './SignalFields'
import { StepIssues } from './StepIssues'
import { StrikeFilter } from './StrikeFilter'
import { Summary } from './Summary'
import { useDraft } from './useDraft'
import styles from './Builder.module.css'
/** What a new scanner starts with, so every field the engine asks for already has a sensible value to change. */
const STARTING = { cooldown_seconds: 60, strike: { price_min: 2.5, price_max: 5, delta_min: 0.1, delta_max: 0.7 } } as const
const startingBody = (def: DefinitionDetail): ScannerBody => { const b = scannerBodyOf(def); return { ...STARTING, ...b, root: b.root ?? emptyRoot() } }
/**
 * The scanner editor, in steps: the signal (a call or a put on an instrument), the conditions (built from the rule catalogue as sentences, in groups of all, any or none),
 * and the strike limits when a condition looks at the option strike. Every change is kept as a draft and checked by the engine; nothing here runs until it is previewed and applied.
 */
export function ScannerBuilder({ def, catalogue, onSaved, onDone, onDiscarded, onApplied }: { readonly def: DefinitionDetail; readonly catalogue: Catalogue; readonly onSaved: () => void; readonly onDone: () => void; readonly onDiscarded: (r: Result) => void; readonly onApplied: (r: Result) => void }) {
  const { body, edit, undo, discard, edited, canUndo, check, state, problem } = useDraft<ScannerBody>(def, startingBody(def), onSaved)
  const [step, setStep] = useState('signal')
  const root: ScannerGroup = body.root ?? emptyRoot()
  const issues = check?.issues ?? []
  const here = issues.filter((i) => stepOfIssue(i) === step)
  return (
    <section className={styles.builder} aria-label="Scanner builder">
      <DraftBar title="Editing" state={state} canUndo={canUndo} onUndo={undo} />
      {problem ? <p className={styles.issue} role="alert">{problem}</p> : null}
      <Steps label="Scanner steps" steps={scannerSteps(body, issues, looksAtStrike(root, catalogue.strike_source), catalogue)} current={step} onCurrent={setStep}>
        <StepIssues issues={here.filter((i) => i.path.length === 0)} />
        {step === 'signal' ? <SignalFields body={body} catalogue={catalogue} onChange={edit} /> : null}
        {step === 'indicators' ? <ConditionTree root={root} onChange={(next) => { edit({ ...body, root: next }) }} catalogue={catalogue} issues={issues} trade={body.trade ?? ''} families={families(catalogue)} /> : null}
        {step === 'strikes' ? <StrikeFilter body={body} onChange={edit} /> : null}
      </Steps>
      <Summary check={check} strike={catalogue.strike_source} locate={(i) => where(root, i.path)} />
      <Publish def={def} catalogue={catalogue} check={check} state={state} edited={edited} onDone={onDone} discard={discard} onDiscarded={onDiscarded} onApplied={onApplied} />
    </section>
  )
}
