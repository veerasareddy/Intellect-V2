import type { Manual } from '@/data/manual'
import { useNow } from '@/shared/useNow'
import type { BuyState } from '../logic/buyButton'
import type { Followed, Placed } from '../logic/follow'
import type { OrderFlow } from '../useOrderFlow'
import styles from './BuyBar.module.css'
interface BuyProps {
  readonly buy: BuyState
  readonly flow: OrderFlow
  readonly route: Manual['route']
  readonly quick: boolean
  readonly armWindowS: number
  readonly followed: Followed | null
  readonly reason: string | null
  readonly onQuick: (on: boolean) => void
}
function Armed({ flow, armWindowS }: { flow: OrderFlow; armWindowS: number }) {
  const now = useNow(500).getTime()
  const s = flow.staged
  if (s?.mode !== 'armed') return null
  const left = Math.max(0, Math.ceil(armWindowS - (now - s.at) / 1000))
  return (
    <div className={styles.armed} role="status">
      <strong>ARMED</strong> {String(s.result.resolved.qty)} at {s.result.resolved.price}, cost {s.result.resolved.cost}. Press <kbd>Enter</kbd> to send, <kbd>Esc</kbd> to cancel. Disarms in {left}s.
      <div className={styles.row}><button type="button" onClick={flow.commit}>Send now</button><button type="button" onClick={flow.cancel}>Disarm</button></div>
    </div>
  )
}
function Result({ placed, followed, onDismiss }: { placed: Placed; followed: Followed | null; onDismiss: () => void }) {
  return (
    <div className={styles.result} role="status" data-tone={followed?.tone ?? 'info'}>
      <div><strong>{followed?.label ?? 'SENT'}</strong> {placed.summary}</div>
      <div className={styles.meta}>Accepted by the engine in {placed.ackMs} ms{placed.tradeId ? ` · trade ${placed.tradeId}` : ''}</div>
      {followed ? <div className={styles.meta}>{followed.detail}</div> : null}
      <button type="button" aria-label="Dismiss" onClick={onDismiss}>✕</button>
    </div>
  )
}
/** The BUY button, what it will do, and what happened to the last order: armed, sent, working, filled, protected. */
export function BuyBar({ buy, flow, route, quick, armWindowS, followed, reason, onQuick }: BuyProps) {
  return (
    <div className={styles.bar}>
      {reason ? <p className={styles.reason}>{reason}</p> : null}
      <button type="button" className={styles.buy} data-tone={buy.tone} data-real={route.real_money} disabled={!buy.enabled} onClick={flow.press}>{route.real_money && buy.enabled ? 'REAL ORDER · ' : ''}{buy.label}</button>
      <p className={styles.route} data-real={route.real_money}>Sends to <strong>{route.destination}</strong>{route.real_money ? ' · REAL MONEY' : ''}</p>
      <div className={styles.row}>
        <label className={styles.quick} title={route.real_money ? 'Quick mode is not available on a live account: every real order is confirmed.' : 'Skips the confirmation. Every safety check still runs when the order is sent.'}>
          <input type="checkbox" checked={quick && !route.real_money} disabled={route.real_money} onChange={(e) => { onQuick(e.target.checked) }} /> Quick mode
        </label>
        <span className={styles.keys}><kbd>B</kbd> arm · <kbd>Enter</kbd> send</span>
      </div>
      <Armed flow={flow} armWindowS={armWindowS} />
      {flow.notice ? <p className={styles.notice} role="status">{flow.notice}</p> : null}
      {flow.error ? <p className={styles.error} role="alert">{flow.error}<button type="button" aria-label="Dismiss" onClick={flow.dismiss}>✕</button></p> : null}
      {flow.placed ? <Result placed={flow.placed} followed={followed} onDismiss={flow.dismiss} /> : null}
    </div>
  )
}
