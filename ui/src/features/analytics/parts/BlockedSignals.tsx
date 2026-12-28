import type { Statistics } from '@/contract/types'
import { percentWritten } from '@/shared/decimal'
import { Panel } from '@/shared/Panel'
import styles from './Tables.module.css'

/** The signals the engine refused, by the reason it gave. Each refusal is a decision with its own record in Trade Story. */
export function BlockedSignals({ data }: { data: Statistics }) {
  const { total, reasons } = data.blocked
  return (
    <Panel title="Blocked signals" headerRight={`${String(total)} in range`}>
      <p className={styles.caption}>Informs: <strong>whether to loosen or keep a gate</strong>.</p>
      {reasons.length === 0 ? <p className={styles.empty}>No signal was blocked in this range and book.</p> : (
        <div className={styles.scroll} tabIndex={0} role="region" aria-label="Blocked signals table">
          <table className={styles.table}>
            <thead><tr><th>Reason</th><th>Signals</th><th>Share</th></tr></thead>
            <tbody>{reasons.map((r) => <tr key={r.reason.reason_code}><th scope="row">{r.reason.message}<span className={styles.note}> {r.reason.reason_code}</span></th><td>{r.signals}</td><td>{percentWritten(r.share_pct, 0)}</td></tr>)}</tbody>
          </table>
        </div>
      )}
    </Panel>
  )
}
