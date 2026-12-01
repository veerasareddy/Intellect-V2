import type { Decision } from '@/data/decisions'
import { gateLabel, gateValues, RESULT_MARK } from '../logic/gates'
import styles from './GateList.module.css'
/** Every gate of a decision in the order it was evaluated, each with its result in words and the values it compared. */
export function GateList({ decision }: { decision: Decision }) {
  return (
    <ol className={styles.list} aria-label="Decision gates">
      {decision.gates.map((g, i) => (
        <li key={g.gate} className={styles.gate} data-result={g.result}>
          <div className={styles.head}>
            <span className={styles.step}>{i + 1}</span>
            <span className={styles.name}>{gateLabel(g.gate)}</span>
            <span className={styles.result}><span aria-hidden="true">{RESULT_MARK[g.result]}</span> {g.result}</span>
          </div>
          <dl className={styles.values}>
            {gateValues(g).map(([k, v]) => <div key={k} className={styles.pair}><dt>{k}</dt><dd>{v}</dd></div>)}
          </dl>
        </li>
      ))}
    </ol>
  )
}
