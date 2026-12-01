import type { TapeRow } from '@/data/decisions'
import { etClock } from '@/shared/etTime'
import styles from './SignalTape.module.css'
/** The latest signals, newest first, each with what became of it. */
export function SignalTape({ rows, onOpen }: { rows: readonly TapeRow[]; onOpen: (decisionId: string) => void }) {
  if (rows.length === 0) return <p className={styles.empty}>No signals yet today.</p>
  return (
    <ul className={styles.tape} aria-label="Signal tape">
      {rows.map((r) => (
        <li key={r.decision_id}>
          <button type="button" className={styles.row} data-ok={r.outcome === 'APPROVED'} onClick={() => { onOpen(r.decision_id) }}>
            <span className={styles.time}>{etClock(r.ts)}</span>
            <span className={styles.scanner}>{r.scanner}</span>
            <span className={styles.contract}>{r.contract}</span>
            <span className={styles.trigger}>{r.trigger}</span>
            <span className={styles.price}>{r.price}</span>
            <span className={styles.outcome}>{r.outcome === 'APPROVED' ? '✓ Approved' : `✕ ${r.reason_text ?? r.outcome}`}</span>
          </button>
        </li>
      ))}
    </ul>
  )
}
