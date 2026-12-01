import type { Analytics } from '@/data/analytics'
import { Panel } from '@/shared/Panel'
import { percent } from '../logic/format'
import styles from './Tables.module.css'
/** The signals the engine refused, by the reason it gave. Each refusal is a decision with its own record in Trade Story. */
export function BlockedSignals({ data }: { data: Analytics }) {
  const { total, reasons } = data.blocked
  return (
    <Panel title="Blocked signals" headerRight={`${String(total)} in range`}>
      <p className={styles.caption}>Informs: <strong>whether to loosen or keep a gate</strong>.</p>
      {reasons.length === 0 ? <p className={styles.empty}>No signal was blocked in this range and book.</p> : (
        <div className={styles.scroll}>
          <table className={styles.table}>
            <thead><tr><th>Reason</th><th>Signals</th><th>Share</th></tr></thead>
            <tbody>{reasons.map((r) => <tr key={r.reason_code}><th scope="row">{r.reason_text ?? r.reason_code}<span className={styles.note}> {r.reason_code}</span></th><td>{r.count}</td><td>{percent(r.share, 0)}</td></tr>)}</tbody>
          </table>
        </div>
      )}
    </Panel>
  )
}
