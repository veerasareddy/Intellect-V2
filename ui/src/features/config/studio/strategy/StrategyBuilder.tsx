import { useState } from 'react'
import { strategyBodyOf, type Catalogue, type Check, type DefinitionDetail, type DefinitionRow, type StrategyBody } from '@/data/studio'
import { Steps } from '@/shared/Steps'
import { DraftBar } from '../builder/DraftBar'
import { Publish } from '../publish/Publish'
import type { Result } from '../lifecycle'
import { where } from '../builder/logic/where'
import { Summary } from '../builder/Summary'
import { useDraft } from '../builder/useDraft'
import { ChecksSection } from './ChecksSection'
import { gateOf, type GateName } from './logic/strategy'
import { strategySteps, type StrategyStep } from './logic/steps'
import { BuySection, ProtectSection, SizeSection } from './PlanSections'
import { TimingSection } from './TimingSection'
import { TriggerSection } from './TriggerSection'
import builder from '../builder/Builder.module.css'
import styles from './Strategy.module.css'
const TITLE: Readonly<Record<string, string>> = { scanners: 'Trigger', when: 'Timing', 'only_if.CALL': 'Market check, for calls', 'only_if.PUT': 'Market check, for puts', confirm: 'Strike check (VOG)', buy: 'Order, buy', size: 'Order, size', protect: 'Exit' }
interface FormProps { readonly step: StrategyStep; readonly body: StrategyBody; readonly edit: (b: StrategyBody) => void; readonly catalogue: Catalogue; readonly scanners: readonly DefinitionRow[]; readonly issues: (section: string) => Check['issues'] }
/** The form of the open step. */
function StepForm({ step, body, edit, catalogue, scanners, issues }: FormProps) {
  const part = catalogue.strategy
  if (step === 'trigger') return <TriggerSection body={body} onChange={edit} scanners={scanners} issues={issues('scanners')} />
  if (step === 'timing') return <TimingSection body={body} onChange={edit} part={part} issues={issues('when')} />
  if (step === 'checks') return <ChecksSection body={body} onChange={edit} catalogue={catalogue} issues={issues} />
  if (step === 'exit') return <ProtectSection body={body} onChange={edit} part={part} issues={issues('protect')} />
  return (
    <>
      <BuySection body={body} onChange={edit} part={part} issues={issues('buy')} />
      <SizeSection body={body} onChange={edit} part={part} issues={issues('size')} />
    </>
  )
}
interface Props { readonly def: DefinitionDetail; readonly catalogue: Catalogue; readonly scanners: readonly DefinitionRow[]; readonly onSaved: () => void; readonly onDone: () => void; readonly onDiscarded: (r: Result) => void; readonly onApplied: (r: Result) => void }
/**
 * The strategy editor, in the order a strategy acts: the trigger (which scanners wake it, which sides it trades), the timing, the checks (what must be true before it buys),
 * the order (how the strike is chosen, priced and sized) and the exit. Only the trigger needs the owner's input: everything else is already set to the V1 defaults. One step is
 * open at a time; the rail shows what each says and where something needs fixing. Every change is kept as a draft and checked by the engine; nothing here runs until it is applied.
 */
export function StrategyBuilder({ def, catalogue, scanners, onSaved, onDone, onDiscarded, onApplied }: Props) {
  const part = catalogue.strategy
  const { body, edit, undo, discard, edited, canUndo, check, state, problem } = useDraft<StrategyBody>(def, strategyBodyOf(def, part.starting), onSaved)
  const [step, setStep] = useState<StrategyStep>('trigger')
  const all = check?.issues ?? []
  const issues = (section: string): Check['issues'] => all.filter((i) => i.section === section)
  const locate = (i: Check['issues'][number]): string => {
    const section = i.section ?? ''
    const gate = section.startsWith('only_if.') ? (section.slice(8) as GateName) : section === 'confirm' ? 'CONFIRM' : null
    return `${TITLE[section] ?? 'The strategy'}${gate !== null && i.path.length > 0 ? ` › ${where(gateOf(body, gate).root, i.path)}` : ''}`
  }
  return (
    <section className={builder.builder} aria-label="Strategy builder">
      <DraftBar title="Editing" state={state} canUndo={canUndo} onUndo={undo} />
      {problem ? <p className={builder.issue} role="alert">{problem}</p> : null}
      <p className={styles.lead}>Only the trigger needs you. Everything else is already set to the V1 defaults: change only what you want to.</p>
      <Steps label="Strategy steps" steps={strategySteps(body, all, scanners, part.default_amount)} current={step} onCurrent={(k) => { setStep(k as StrategyStep) }}>
        <StepForm step={step} body={body} edit={edit} catalogue={catalogue} scanners={scanners} issues={issues} />
      </Steps>
      <Summary check={check} strike={catalogue.strike_source} locate={locate} />
      <Publish def={def} catalogue={catalogue} check={check} state={state} edited={edited} onDone={onDone} discard={discard} onDiscarded={onDiscarded} onApplied={onApplied} />
    </section>
  )
}
