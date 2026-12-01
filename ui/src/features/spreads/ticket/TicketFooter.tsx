import { summaryOf } from '../logic/confirm'
import type { Staged } from './useTicket'
import type { SpreadCheckState } from './usePreflightSpread'
import styles from './TicketFooter.module.css'
interface Props {
  readonly check: SpreadCheckState
  readonly staged: Staged | null
  readonly busy: boolean
  readonly notice: string | null
  readonly realMoney: boolean
  readonly currency: string
  readonly onReview: () => void
  readonly onBack: () => void
  readonly onSend: () => void
}
function Confirming({ staged, currency, realMoney }: Pick<Props, 'staged' | 'currency' | 'realMoney'>) {
  if (!staged) return null
  const s = summaryOf(staged.result.resolved, currency)
  return (
    <p className={styles.sentence} data-real={realMoney}>
      {realMoney ? <strong>REAL ORDER. </strong> : null}
      <strong>{s.action}</strong> {staged.request.symbol} {staged.request.structure.toLowerCase().replace(/_/g, ' ')} {s.price} as one combo. {s.risk}; {s.profit}.
    </p>
  )
}
function reasonBlocked(check: SpreadCheckState): string | null {
  if (check.status === 'ready') return check.result.can_submit ? null : (check.result.blocking?.label ?? 'The checks do not pass')
  return check.status === 'refused' ? check.message : null
}
/** The two presses: review the spread, then confirm it. Nothing is sent by the first press, and a spread the checks block cannot be reviewed. */
export function TicketFooter({ check, staged, busy, notice, realMoney, currency, onReview, onBack, onSend }: Props) {
  const blocked = reasonBlocked(check)
  const canReview = check.status === 'ready' && check.result.can_submit && !check.pending
  return (
    <footer className={styles.footer}>
      {notice ? <p className={styles.notice} role="alert">{notice}</p> : null}
      <Confirming staged={staged} currency={currency} realMoney={realMoney} />
      {!staged && blocked ? <p className={styles.blocked} role="status">Cannot send: {blocked}</p> : null}
      {staged ? (
        <div className={styles.actions}>
          <button type="button" className={styles.cancel} onClick={onBack} disabled={busy}>Back</button>
          <button type="button" className={styles.send} data-real={realMoney} onClick={onSend} disabled={busy} autoFocus>{busy ? 'Sending…' : realMoney ? 'REAL ORDER: confirm and send' : 'Confirm and send'}</button>
        </div>
      ) : (
        <button type="button" className={styles.review} data-real={realMoney} onClick={onReview} disabled={!canReview}>Review spread</button>
      )}
    </footer>
  )
}
