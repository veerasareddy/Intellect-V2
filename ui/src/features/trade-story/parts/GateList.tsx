import type { JudgedGate } from '@/contract/types'
import { currencyIn } from '../logic/values'
import { conditionRows, gateLabel, valueRows } from '../logic/words'
import styles from './GateList.module.css'

const MARK: Readonly<Record<JudgedGate['verdict'], string>> = { PASS: '✓', FAIL: '✕', SKIP: '–' }

const VERDICT: Readonly<Record<JudgedGate['verdict'], string>> = { PASS: 'Passed', FAIL: 'Failed', SKIP: 'Not used' }

/** Every gate of a decision in the order it was evaluated, each with its result in words and the values it compared. */
export function GateList({ gates }: { readonly gates: readonly JudgedGate[] }) {
  if (gates.length === 0) return <p className={styles.none}>No gate was checked.</p>
  return (
    <ol className={styles.list} aria-label="Decision gates">
      {gates.map((g, i) => ({ g, i, money: currencyIn(Object.values(g.values)) })).map(({ g, i, money }) => (
        <li key={g.gate} className={styles.gate} data-result={g.verdict}>
          <div className={styles.head}>
            <span className={styles.step}>{i + 1}</span>
            <span className={styles.name}>{gateLabel(g.gate)}</span>
            <span className={styles.result}><span aria-hidden="true">{MARK[g.verdict]}</span> {VERDICT[g.verdict]}</span>
          </div>
          <dl className={styles.values}>
            {[...valueRows(g.values, money), ...conditionRows(g.conditions, money)].map(([k, v], at) => <div key={`${String(at)} ${k}`} className={styles.pair}><dt>{k}</dt><dd>{v}</dd></div>)}
          </dl>
        </li>
      ))}
    </ol>
  )
}
