import type { TradeStory } from '@/data/decisions'
import { etClock } from '@/shared/etTime'
import styles from './ReceiptTable.module.css'
type Receipt = TradeStory['receipt']
const CHECK = { true: '✓ within', false: '✕ outside', null: '—' } as const
/** What the configuration said at entry against what the engine observed, and every change made after entry. */
export function ReceiptTable({ receipt }: { receipt: Receipt }) {
  return (
    <div>
      <p className={styles.version}>Configuration version <strong>v{receipt.config_version}</strong>{receipt.decision_id ? '' : receipt.origin === 'MANUAL' ? ' · manual order, no decision' : ' · no decision record stored'}</p>
      <table className={styles.table}>
        <thead><tr><th scope="col">Setting</th><th scope="col">Configured</th><th scope="col">Observed</th><th scope="col">Check</th></tr></thead>
        <tbody>
          {receipt.rows.map((r) => (
            <tr key={r.setting} data-within={String(r.within)}>
              <th scope="row">{r.setting}</th><td>{r.configured}</td><td>{r.observed}</td><td className={styles.check}>{CHECK[String(r.within) as keyof typeof CHECK]}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <h4 className={styles.sub}>Changes after entry</h4>
      {receipt.adjustments.length === 0 ? <p className={styles.none}>None. The trade ran as configured.</p> : (
        <ul className={styles.changes}>{receipt.adjustments.map((a) => <li key={`${a.ts}${a.text}`}><span>{etClock(a.ts)}</span> {a.text}</li>)}</ul>
      )}
    </div>
  )
}
