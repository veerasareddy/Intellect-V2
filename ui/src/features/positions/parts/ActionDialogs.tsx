import { useEffect, useId, useRef, useState } from 'react'
import { useCommandLock } from '@/shared/locks'
import { PriceDialog } from '@/shared/PriceDialog'
import { priceFormOf, subjectOf, type Plan, type Seen } from '../logic/plan'
import type { Actions } from '../useActions'
import styles from '@/shared/ConfirmDialog.module.css'
import own from './ActionDialogs.module.css'

/** A confirmation in words, with the second word some of them need. Nothing is sent until it is pressed. */
function Confirm({ plan, changed, onConfirm, onCancel }: { plan: Plan | null; changed: boolean; onConfirm: (ticked: boolean) => void; onCancel: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const lock = useCommandLock()
  // A tick is given to the words it stood under: new words start without one.
  const words = JSON.stringify([plan?.message, plan?.box])
  const [tickedFor, setTickedFor] = useState<string | null>(null)
  const ticked = tickedFor === words
  const open = plan !== null
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) { setTickedFor(null); dialog.showModal() }
    if (!open && dialog.open) dialog.close()
  }, [open])
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onCancel() }}>
      <h2 id={titleId} className={styles.title}>{plan?.title}</h2>
      {changed ? <p className={own.changed} role="alert">What you hold changed while you read. Nothing was sent: read it again.</p> : null}
      <p className={styles.message}>{plan?.message}</p>
      {plan?.box === undefined ? null : <label className={own.box}><input type="checkbox" checked={ticked} onChange={(e) => { setTickedFor(e.target.checked ? words : null) }} />{plan.box}</label>}
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={onCancel}>Cancel</button>
        {/* The second click of a double click never answers words that the first one has just changed. */}
        <button type="button" className={styles.confirm} data-danger={plan?.danger ?? false} {...lock()} onClick={(e) => { if (e.detail <= 1) onConfirm(ticked) }}>{plan?.confirmLabel}</button>
      </div>
    </dialog>
  )
}

type Form = NonNullable<ReturnType<typeof priceFormOf>>
const CLOSED: Pick<Form, 'title' | 'context' | 'priceLabel' | 'initialPrice' | 'initialQty' | 'atMost' | 'submitLabel'> = {
  title: '', context: '', priceLabel: '', initialPrice: '', submitLabel: '',
}

function Price({ actions, seen }: { actions: Actions; seen: Seen }) {
  const { action, send, dismiss } = actions
  const form = action === null ? null : priceFormOf(action, seen)
  const { title, context, priceLabel, initialPrice, initialQty, atMost, submitLabel } = form ?? CLOSED
  return (
    <PriceDialog open={form !== null} title={title} context={context} priceLabel={priceLabel} initialPrice={initialPrice}
      {...(initialQty === undefined ? {} : { initialQty })} {...(atMost === undefined ? {} : { atMost })} submitLabel={submitLabel} busy={false} onCancel={dismiss}
      onSubmit={(price, qty) => {
        if (!form || action === null) return
        if (send(subjectOf(action, seen), form.label, (e) => form.run(e, String(price), qty === undefined ? null : String(qty)))) dismiss()
      }} />
  )
}

/** Whichever dialog the open action needs. A confirmation keeps the words it was opened with. */
export function ActionDialogs({ actions, seen }: { actions: Actions; seen: Seen }) {
  const { plan, changed, confirm, dismiss } = actions
  return (
    <>
      <Confirm plan={plan} changed={changed} onCancel={dismiss} onConfirm={confirm} />
      <Price actions={actions} seen={seen} />
    </>
  )
}
