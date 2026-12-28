import { useEffect, useId, useRef, useState, type SyntheticEvent } from 'react'
import { useCommandLock } from './locks'
import { parsePrice, parseQuantity } from './price'
import styles from './PriceDialog.module.css'
interface PriceDialogProps {
  readonly open: boolean
  readonly title: string
  readonly context: string
  readonly priceLabel: string
  readonly initialPrice: string
  readonly initialQty?: string
  /** A price and a quantity that may not be gone above, and why. */
  readonly atMost?: { readonly price: number; readonly qty: number; readonly why: string }
  readonly submitLabel: string
  readonly busy: boolean
  readonly onSubmit: (price: number, qty: number | undefined) => void
  readonly onCancel: () => void
}
/** A small form on the native <dialog>: a price, and optionally a quantity, each checked before anything is sent. */
export function PriceDialog({ open, title, context, priceLabel, initialPrice, initialQty, atMost, submitLabel, busy, onSubmit, onCancel }: PriceDialogProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const lock = useCommandLock()
  const [price, setPrice] = useState(initialPrice)
  const [qty, setQty] = useState(initialQty ?? '')
  const [problem, setProblem] = useState<string | null>(null)
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) { setPrice(initialPrice); setQty(initialQty ?? ''); setProblem(null); dialog.showModal() }
    if (!open && dialog.open) dialog.close()
  }, [open, initialPrice, initialQty])
  const submit = (event: SyntheticEvent): void => {
    event.preventDefault()
    const p = parsePrice(price)
    const q = initialQty === undefined ? null : parseQuantity(qty)
    if (!p.ok) { setProblem(p.message); return }
    if (q && !q.ok) { setProblem(q.message); return }
    if (atMost && (p.value > atMost.price || (q?.ok === true && q.value > atMost.qty))) { setProblem(atMost.why); return }
    onSubmit(p.value, q?.ok ? q.value : undefined)
  }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onCancel() }}>
      <form onSubmit={submit} noValidate>
        <h2 id={titleId} className={styles.title}>{title}</h2>
        <p className={styles.context}>{context}</p>
        <label className={styles.field}><span>{priceLabel}</span><input inputMode="decimal" autoFocus value={price} onChange={(e) => { setPrice(e.target.value) }} aria-invalid={problem !== null} /></label>
        {initialQty === undefined ? null : <label className={styles.field}><span>Quantity</span><input inputMode="numeric" value={qty} onChange={(e) => { setQty(e.target.value) }} /></label>}
        {problem ? <p className={styles.problem} role="alert">{problem}</p> : null}
        <div className={styles.actions}>
          <button type="button" className={styles.cancel} onClick={onCancel} disabled={busy}>Cancel</button>
          <button type="submit" className={styles.submit} {...lock(busy)}>{busy ? 'Sending…' : submitLabel}</button>
        </div>
      </form>
    </dialog>
  )
}
