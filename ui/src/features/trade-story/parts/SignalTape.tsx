import type { TapeRow } from '@/contract/types'
import { written } from '@/shared/decimal'
import { etClock } from '@/shared/etTime'
import { contractWords, OUTCOME } from '../logic/words'
import styles from './SignalTape.module.css'

/** What became of a signal: approved, the engine's reason, or that no strategy listens to it. */
function fate({ decision }: TapeRow): string {
  if (decision === null) return 'No strategy listens'
  if (decision.outcome === 'APPROVED' || decision.ended_by === null) return OUTCOME[decision.outcome]
  return `✕ ${decision.ended_by.message}`
}

function Cells({ row }: { readonly row: TapeRow }) {
  return (
    <>
      <span className={styles.time}>{etClock(row.at)}</span>
      <span className={styles.scanner}>{row.scanner.name}</span>
      <span className={styles.contract}>{contractWords(row.contract)}</span>
      <span className={styles.trigger}>—</span>
      <span className={styles.price}>{written(row.price)}</span>
      <span className={styles.outcome}>{fate(row)}</span>
    </>
  )
}

/** The latest signals, newest first, each with what became of it. */
export function SignalTape({ rows, cut, onOpen }: { readonly rows: readonly TapeRow[]; readonly cut: string | null; readonly onOpen: (decisionId: string) => void }) {
  // `cut` is said where the engine sent only the newest and none of them is of this instrument.
  if (rows.length === 0) return <p className={styles.empty}>{cut ?? 'No signals yet today.'}</p>
  return (
    <ul className={styles.tape} aria-label="Signal tape">
      {rows.map((r) => {
        const id = r.decision?.decision_id
        return (
          <li key={`${r.at} ${r.scanner.id} ${r.contract_id ?? ''} ${id ?? ''}`}>
            {id === undefined
              ? <div className={styles.row} data-ok={false}><Cells row={r} /></div>
              : <button type="button" className={styles.row} data-ok={r.decision?.outcome === 'APPROVED'} onClick={() => { onOpen(id) }}><Cells row={r} /></button>}
          </li>
        )
      })}
    </ul>
  )
}
