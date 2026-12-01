import { useEffect, useId, useRef } from 'react'
import type { Manual } from '@/data/manual'
import { dollars } from '../logic/format'
import type { Staged } from '../useOrderFlow'
import styles from './OrderConfirm.module.css'
interface ConfirmProps { readonly staged: Staged | null; readonly route: Manual['route']; readonly currency: string; readonly label: string; readonly busy: boolean; readonly notice: string | null; readonly onConfirm: () => void; readonly onCancel: () => void }
function Summary({ staged, route, currency, label }: { staged: Staged; route: Manual['route']; currency: string; label: string }) {
  const r = staged.result.resolved
  const how = staged.request.order_type === 'MKT' ? `at market (about ${dollars(r.price, currency)})` : `limit ${dollars(r.price, currency)}`
  const target = r.target_px ? `sell at ${dollars(r.target_px, currency)}, would earn ${r.target_gain === null ? '—' : dollars(r.target_gain, currency)}` : 'none: you manage the exit'
  return (
    <dl className={styles.summary}>
      <div><dt>Route</dt><dd>{route.destination}</dd></div>
      <div><dt>Contract</dt><dd>{label}</dd></div>
      <div><dt>Buy</dt><dd><strong>{r.qty}</strong> {r.qty === 1 ? 'contract' : 'contracts'} {how}</dd></div>
      <div><dt>Cost</dt><dd><strong>{dollars(r.cost, currency)}</strong></dd></div>
      <div><dt>Most you can lose</dt><dd>{dollars(r.max_loss, currency)}</dd></div>
      <div><dt>Target</dt><dd>{target}</dd></div>
    </dl>
  )
}
/**
 * The one confirmation step (REQ-UI-019): the whole order in words, where it goes, and what it can cost. On a live account it is
 * red and begins REAL ORDER. If the market moves while it is open, the order is not sent and the new numbers are shown here.
 */
export function OrderConfirm({ staged, route, currency, label, busy, notice, onConfirm, onCancel }: ConfirmProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const open = staged?.mode === 'confirm'
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])
  const warnings = staged?.result.checks.filter((c) => c.result === 'WARN') ?? []
  return (
    <dialog ref={ref} className={styles.dialog} data-real={route.real_money} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onCancel() }}>
      <h2 id={titleId} className={styles.title}>{route.real_money ? 'REAL ORDER. ' : ''}Confirm BUY</h2>
      {route.real_money ? <p className={styles.real}>This is a live account. The order uses real money.</p> : null}
      {notice && open ? <p className={styles.notice} role="alert">{notice}</p> : null}
      {staged ? <Summary staged={staged} route={route} currency={currency} label={label} /> : null}
      {warnings.map((w) => <p key={w.name} className={styles.warn}>{w.label}: {w.detail}</p>)}
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={onCancel} disabled={busy}>Cancel</button>
        <button type="button" className={styles.confirm} data-real={route.real_money} onClick={onConfirm} disabled={busy} autoFocus>{busy ? 'Sending…' : route.real_money ? 'REAL ORDER: Buy' : 'Confirm BUY'}</button>
      </div>
    </dialog>
  )
}
