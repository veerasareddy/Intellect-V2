import { useEffect, useId, useRef, useState, type SyntheticEvent } from 'react'
import type { ResetPreview } from '@/data/wealth'
import { useCommandLock } from '@/shared/locks'
import { formatMoney } from '@/shared/money'
import type { Dialog } from '../useOwner'
import type { OwnerKind } from '../logic/ownerForm'
import styles from './OwnerDialog.module.css'
type Mode = 'withdraw' | 'adjust' | 'reset'
interface OwnerDialogProps {
  readonly mode: Mode | null
  readonly plan: string
  readonly currency: string
  readonly book: number
  readonly busy: boolean
  readonly problem: string | null
  readonly preview: ResetPreview | null
  readonly onSubmit: (kind: OwnerKind, amount: string, reason: string) => void
  readonly onCancel: () => void
}
const TITLE: Readonly<Record<Mode, string>> = { withdraw: 'Withdraw from the plan', adjust: 'Adjust the plan book', reset: 'Reset the plan' }
export const isOwnerMode = (dialog: Dialog | null): dialog is Mode => dialog === 'withdraw' || dialog === 'adjust' || dialog === 'reset'
function Preview({ preview, currency }: { preview: ResetPreview | null; currency: string }) {
  if (!preview) return <p className={styles.note}>Working out what a reset would post…</p>
  return <p className={styles.note} data-testid="reset-preview">A reset posts {formatMoney(preview.posting, currency, { sign: true })} and leaves book capital at {formatMoney(preview.book_after, currency)}, back at stage {String(preview.stage_after)}. Sizing credit is cleared. Every earlier posting stays in the journal.</p>
}
/** One form on the native <dialog> for the owner's three wealth actions. A reason is always required; the engine checks every rule again. */
export function OwnerDialog({ mode, plan, currency, book, busy, problem, preview, onSubmit, onCancel }: OwnerDialogProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const lock = useCommandLock()
  const titleId = useId()
  const [amount, setAmount] = useState('')
  const [reason, setReason] = useState('')
  const [kind, setKind] = useState<'MANUAL_ADJUST' | 'REPAIR'>('MANUAL_ADJUST')
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (mode !== null && !dialog.open) { setAmount(''); setReason(''); setKind('MANUAL_ADJUST'); dialog.showModal() }
    if (mode === null && dialog.open) dialog.close()
  }, [mode])
  const submit = (event: SyntheticEvent): void => {
    event.preventDefault()
    if (mode !== null) onSubmit(mode === 'withdraw' ? 'WITHDRAWAL' : mode === 'reset' ? 'RESET' : kind, amount, reason)
  }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onCancel() }}>
      <form onSubmit={submit} noValidate>
        <h2 id={titleId} className={styles.title}>{mode ? TITLE[mode] : ''}</h2>
        <p className={styles.context}>{plan} · book capital {formatMoney(book, currency)}</p>
        {mode === 'adjust' ? (
          <label className={styles.field}><span>Kind</span>
            <select value={kind} onChange={(e) => { setKind(e.target.value === 'REPAIR' ? 'REPAIR' : 'MANUAL_ADJUST') }}><option value="MANUAL_ADJUST">Manual adjustment</option><option value="REPAIR">Repair</option></select>
          </label>
        ) : null}
        {mode === 'reset' ? <Preview preview={preview} currency={currency} /> : (
          <label className={styles.field}><span>{mode === 'withdraw' ? `Amount to withdraw (${currency})` : `Amount (${currency}); a minus sign takes money out`}</span><input inputMode="decimal" autoFocus value={amount} onChange={(e) => { setAmount(e.target.value) }} aria-invalid={problem !== null} /></label>
        )}
        <label className={styles.field}><span>Reason (required, at least 5 characters)</span><input value={reason} onChange={(e) => { setReason(e.target.value) }} aria-invalid={problem !== null} maxLength={200} /></label>
        {problem ? <p className={styles.problem} role="alert">{problem}</p> : null}
        <div className={styles.actions}>
          <button type="button" className={styles.cancel} onClick={onCancel} disabled={busy}>Cancel</button>
          <button type="submit" className={styles.submit} data-danger={mode === 'reset'} {...lock(busy || (mode === 'reset' && preview === null))}>{busy ? 'Sending…' : mode === 'reset' ? 'Reset plan' : mode === 'withdraw' ? 'Withdraw' : 'Post adjustment'}</button>
        </div>
      </form>
    </dialog>
  )
}
