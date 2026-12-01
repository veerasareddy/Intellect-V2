import { useEffect, useId, useRef } from 'react'
import type { LedgerCheck } from '@/data/wealth'
import styles from './VerifyDialog.module.css'
interface VerifyDialogProps { readonly open: boolean; readonly plan: string; readonly checks: readonly LedgerCheck[] | null; readonly problem: string | null; readonly onClose: () => void }
/** The ledger recomputed from its postings and compared with what the page shows. Each check names what it proves and what it found. */
export function VerifyDialog({ open, plan, checks, problem, onClose }: VerifyDialogProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])
  const failed = checks?.filter((c) => !c.ok).length ?? 0
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <h2 id={titleId} className={styles.title}>Verify ledger · {plan}</h2>
      {problem ? <p className={styles.problem} role="alert">{problem}</p> : null}
      {!problem && checks === null ? <p className={styles.note} role="status">Recomputing the ledger…</p> : null}
      {checks ? (
        <>
          <p className={styles.summary} data-ok={failed === 0} role="status">{failed === 0 ? `All ${String(checks.length)} checks pass.` : `${String(failed)} of ${String(checks.length)} checks failed.`}</p>
          <ul className={styles.list}>{checks.map((c) => <li key={c.check} data-ok={c.ok}><strong>{c.ok ? 'PASS' : 'FAIL'}</strong><span>{c.check}<em>{c.detail}</em></span></li>)}</ul>
        </>
      ) : null}
      <div className={styles.actions}><button type="button" className={styles.close} onClick={onClose}>Close</button></div>
    </dialog>
  )
}
