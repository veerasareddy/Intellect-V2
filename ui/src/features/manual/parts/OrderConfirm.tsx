import { useEffect, useId, useRef } from 'react'
import { money, price } from '@/shared/positions/words'
import { routeWords, type Route } from '../logic/route'
import type { Staged } from '../useOrderFlow'
import styles from './OrderConfirm.module.css'

interface ConfirmProps { readonly staged: Staged | null; readonly route: Route; readonly label: string; readonly busy: boolean; readonly notice: string | null; readonly onConfirm: () => void; readonly onCancel: () => void }

/** A live account by the page's word or by the check's: either one is enough to say real money. */
const isReal = (staged: Staged | null, route: Route): boolean => route.real || (staged?.result.route.manual_route === 'ACCOUNT' && staged.result.route.real_money)

function Summary({ staged, route, label }: { staged: Staged; route: Route; label: string }) {
  const { summary } = staged.result
  const { qty, limit_px: limit, target } = staged.ticket
  const sells = summary.target_px ? `sell at ${price(summary.target_px)}, would earn ${money(summary.target_gain)}` : null
  return (
    <dl className={styles.summary}>
      <div><dt>Route</dt><dd>{routeWords(route)}</dd></div>
      <div><dt>Contract</dt><dd>{label}</dd></div>
      <div><dt>Buy</dt><dd><strong>{qty}</strong> {qty === '1' ? 'contract' : 'contracts'} limit {price(limit ?? null)}</dd></div>
      <div><dt>Cost</dt><dd><strong>{money(summary.cost)}</strong></dd></div>
      <div><dt>Most you can lose</dt><dd>{money(summary.max_loss)}</dd></div>
      <div><dt>Target</dt><dd>{target.enabled ? (sells ?? '—') : 'none: you manage the exit'}</dd></div>
    </dl>
  )
}

/**
 * The one confirmation step (REQ-UI-019): the whole order in words, where it goes, and what it can cost. On a live account it is
 * red and begins REAL ORDER. If the market moves while it is open, the order is not sent and the new numbers are shown here.
 */
export function OrderConfirm({ staged, route, label, busy, notice, onConfirm, onCancel }: ConfirmProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const open = staged?.mode === 'confirm'
  const real = isReal(staged, route)
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])
  return (
    <dialog ref={ref} className={styles.dialog} data-real={real} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onCancel() }}>
      <h2 id={titleId} className={styles.title}>{real ? 'REAL ORDER. ' : ''}Confirm BUY</h2>
      {real ? <p className={styles.real}>This is a live account. The order uses real money.</p> : null}
      {notice && open ? <p className={styles.notice} role="alert">{notice}</p> : null}
      {staged ? <Summary staged={staged} route={route} label={label} /> : null}
      {staged?.result.warnings.map((w) => <p key={w.reason_code} className={styles.warn}>{w.message}</p>)}
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={onCancel} disabled={busy}>Cancel</button>
        {/* The second click of a double click never answers words that the first one has just changed. */}
        <button type="button" className={styles.confirm} data-real={real} onClick={(e) => { if (e.detail <= 1) onConfirm() }} disabled={busy} autoFocus>{busy ? 'Sending…' : real ? 'REAL ORDER: Buy' : 'Confirm BUY'}</button>
      </div>
    </dialog>
  )
}
