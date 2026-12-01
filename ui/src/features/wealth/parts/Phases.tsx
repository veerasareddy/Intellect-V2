import type { Wealth } from '@/data/wealth'
import { Panel } from '@/shared/Panel'
import { whole } from '../logic/format'
import styles from './Phases.module.css'
/** The plan's phases as the plan states them. The current phase is marked. */
export function Phases({ w }: { w: Wealth }) {
  return (
    <Panel title="Phase breakdown">
      <table className={styles.table}>
        <thead><tr><th>Phase</th><th>Stages</th><th>Start</th><th>End</th><th>Profit</th></tr></thead>
        <tbody>
          {w.phases.map((p) => (
            <tr key={p.phase} aria-current={p.phase === w.progress.phase ? 'true' : undefined}>
              <th scope="row">{p.phase === w.progress.phase ? '⚡ ' : ''}{p.phase}</th>
              <td>{p.stages}</td><td>{whole(p.start, w.currency)}</td><td>{whole(p.end, w.currency)}</td><td className={styles.profit}>{whole(p.profit, w.currency)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Panel>
  )
}
