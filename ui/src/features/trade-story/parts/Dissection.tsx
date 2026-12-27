import { useState } from 'react'
import { etClockMs } from '@/shared/etTime'
import { spanMs, stepsFor, withGaps, type DetailMode, type ShownStep } from '../logic/dissection'
import { formatDelta, spanText } from '../logic/delta'
import type { Phase as StoryPhase, Step as StoryStep } from '../story/view'
import { ViewPills } from './ViewPills'
import styles from './Dissection.module.css'
const MARK: Readonly<Record<StoryStep['tone'], string>> = { ok: '✓', bad: '✕', warn: '!', info: '•' }
interface RowProps { readonly shown: ShownStep; readonly phase: StoryPhase | undefined; readonly anchor: boolean }
function Row({ shown, phase, anchor }: RowProps) {
  const { step } = shown
  return (
    <li className={styles.step} data-tone={step.tone} data-bookkeeping={step.bookkeeping} id={anchor && phase ? `phase-${phase.key}` : undefined}>
      <div className={styles.line}>
        <span className={styles.n}>{step.n}</span>
        <time className={styles.time} dateTime={step.ts}>{etClockMs(step.ts)}</time>
        <span className={styles.delta} title="Time since the step before">{formatDelta(shown.gapMs)}</span>
        <span className={styles.title}><span className={styles.mark} aria-hidden="true">{MARK[step.tone]}</span> {step.title}</span>
        {phase ? <span className={styles.phaseTag} title={phase.title}><span aria-hidden="true">{phase.icon}</span> {phase.title}</span> : null}
      </div>
      {step.facts.length ? <dl className={styles.facts}>{step.facts.map((f) => <div key={f.label} className={styles.fact}><dt>{f.label}</dt><dd>{f.value}</dd></div>)}</dl> : null}
    </li>
  )
}
interface DissectionProps { readonly phases: readonly StoryPhase[]; readonly steps: readonly StoryStep[] }
/** The whole trade as one list in the order it happened: the exact time, the gap since the step before, and the facts of that step. */
export function Dissection({ phases, steps }: DissectionProps) {
  const [mode, setMode] = useState<DetailMode>('all')
  const shown = withGaps(stepsFor(steps, mode))
  const jump = (key: string): void => { document.getElementById(`phase-${key}`)?.scrollIntoView({ block: 'start' }) }
  return (
    <div>
      <div className={styles.bar}>
        <p className={styles.summary}>{shown.length} of {steps.length} steps over <strong>{spanText(spanMs(steps))}</strong>. Every time is New York time (ET), to the millisecond.</p>
        <ViewPills label="Detail" current={mode} onChange={setMode} pills={[{ key: 'all', label: 'Every step', count: steps.length }, { key: 'key', label: 'Key steps', count: stepsFor(steps, 'key').length }]} />
      </div>
      <nav className={styles.jump} aria-label="Jump to a phase">
        {phases.filter((p) => shown.some((s) => s.step.phase === p.key)).map((p) => <button key={p.key} type="button" onClick={() => { jump(p.key) }}><span aria-hidden="true">{p.icon}</span> {p.title}</button>)}
      </nav>
      <ol className={styles.steps} aria-label="Trade steps">
        {shown.map((s, i) => <Row key={s.step.n} shown={s} phase={phases.find((p) => p.key === s.step.phase)} anchor={shown.findIndex((x) => x.step.phase === s.step.phase) === i} />)}
      </ol>
    </div>
  )
}
