import type { ReactNode } from 'react'
import type { Step } from './stepTypes'
import styles from './Steps.module.css'
const MARK: Readonly<Record<Step['tone'], { text: string; word: string }>> = { ok: { text: '✓', word: 'fine' }, bad: { text: '!', word: 'has a problem' }, off: { text: '–', word: 'off' } }
interface Props {
  readonly label: string
  readonly steps: readonly Step[]
  readonly current: string
  readonly onCurrent: (key: string) => void
  /** The open step's own form. */
  readonly children: ReactNode
}
/** An editor in steps: a rail of every step with what it says now and whether it is fine, and only the open step's form beside it. */
export function Steps({ label, steps, current, onCurrent, children }: Props) {
  const active = steps.find((s) => s.key === current) ?? steps[0]
  return (
    <div className={styles.steps}>
      <div role="tablist" aria-label={label} aria-orientation="vertical" className={styles.rail}>
        {steps.map((s, i) => (
          <button key={s.key} type="button" role="tab" id={`step-${s.key}`} aria-selected={s.key === active?.key} aria-controls="step-panel" className={styles.step} data-tone={s.tone} onClick={() => { onCurrent(s.key) }}>
            <i aria-hidden="true">{i + 1}</i>
            <span><b>{s.title}</b><small>{s.summary}</small></span>
            <em role="img" aria-label={MARK[s.tone].word}>{MARK[s.tone].text}</em>
          </button>
        ))}
      </div>
      <div role="tabpanel" id="step-panel" aria-labelledby={active ? `step-${active.key}` : undefined} className={styles.panel}>{children}</div>
    </div>
  )
}
