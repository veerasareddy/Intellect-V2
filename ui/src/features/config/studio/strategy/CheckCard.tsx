import { useMemo, type ReactNode } from 'react'
import type { Catalogue, Check, Gate, ScannerGroup } from '@/data/studio'
import { ConditionTree } from '../builder/ConditionTree'
import { describeGroup } from '../builder/logic/describe'
import { scoped } from '../builder/logic/scope'
import { Choice } from './Field'
import styles from './Strategy.module.css'
interface Props {
  readonly title: string
  readonly why: string
  readonly gate: Gate
  readonly catalogue: Catalogue
  /** What this check may look at: the market (instruments and the VIX) or the strike's own chart. */
  readonly allow: readonly ('instrument' | 'vix' | 'strike')[]
  readonly issues: Check['issues']
  readonly onPreset: (preset: Gate['preset']) => void
  readonly onConditions: (root: ScannerGroup) => void
  readonly children?: ReactNode
}
const PRESETS = [{ value: 'OFF', label: 'Off' }, { value: 'STANDARD', label: 'Standard' }, { value: 'STRICT', label: 'Strict' }, { value: 'CUSTOM', label: 'Custom' }] as const
/** One check of a strategy: Off, Standard, Strict or Custom, what it checks in plain lines, and the condition editor folded away under Edit. */
export function CheckCard({ title, why, gate, catalogue, allow, issues, onPreset, onConditions, children }: Props) {
  const here = useMemo(() => scoped(catalogue, allow), [catalogue, allow])
  const lines = useMemo(() => describeGroup(gate.root, catalogue), [gate.root, catalogue])
  const inside = issues.filter((i) => i.path.length > 0)
  return (
    <section className={styles.card} aria-label={title} data-bad={issues.length > 0}>
      <header className={styles.cardHead}>
        <h5>{title}</h5>
        <Choice label={`${title}: preset`} value={gate.preset} options={PRESETS.map((p) => ({ ...p, ...(p.value === 'CUSTOM' && gate.preset !== 'CUSTOM' ? { off: 'Change a condition under Edit and it becomes Custom.' } : {}) }))} onChange={onPreset} />
      </header>
      <p className={styles.why}>{why}</p>
      {issues.filter((i) => i.path.length === 0).map((i) => <p key={i.code} className={styles.issue} role="alert">{i.message}</p>)}
      {gate.preset === 'OFF' ? <p className={styles.off}>Off: nothing is checked here.</p> : (
        <>
          <ul className={styles.checkList} aria-label="What it checks">
            {lines.map((l, i) => <li key={i} data-indent={l.indent}>{l.text}</li>)}
          </ul>
          <details className={styles.edit} open={gate.preset === 'CUSTOM' ? true : undefined}>
            <summary>Edit these checks</summary>
            <ConditionTree root={gate.root} onChange={onConditions} catalogue={here} issues={inside} trade="" />
          </details>
        </>
      )}
      {children}
    </section>
  )
}
