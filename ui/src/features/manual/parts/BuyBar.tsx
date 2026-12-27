import { useEffect, useRef } from 'react'
import type { Manual } from '@/data/manual'
import { useNow } from '@/shared/useNow'
import type { BuyState } from '../logic/buyButton'
import type { Followed, Placed } from '../logic/follow'
import type { OrderFlow, Staged } from '../useOrderFlow'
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
/**
 * While an order is armed the focus is on Send now, so that Enter presses exactly the button the owner sees it on, and no
 * other control. When the order is disarmed the focus goes back to where it was. After a sending it does not: a further Enter
 * there, on BUY above all, would be a second order.
 */
function useSendFocus(sending: boolean) {
  const block = useRef<HTMLDivElement>(null)
  const send = useRef<HTMLButtonElement>(null)
  const sent = useRef(sending)
  sent.current = sending
  useEffect(() => {
    const before = document.activeElement
    const own = block.current
    send.current?.focus()
    return () => {
      const now = document.activeElement
      // Only if the focus is still ours to give back: the owner may have disarmed by going to another control.
      const lost = now === document.body || own?.contains(now) === true
      if (!sent.current && lost && before instanceof HTMLElement && before.isConnected) before.focus()
    }
  }, [])
  return { block, send }
}
function Armed({ staged, flow, armWindowS }: { staged: Staged; flow: OrderFlow; armWindowS: number }) {
  const now = useNow(500).getTime()
  const focus = useSendFocus(flow.busy)
  const left = Math.max(0, Math.ceil(armWindowS - (now - staged.at) / 1000))
  return (
    <div ref={focus.block} className={styles.armed} role="status">
      <strong>ARMED</strong> {String(staged.result.resolved.qty)} at {staged.result.resolved.price}, cost {staged.result.resolved.cost}. Press <kbd>Enter</kbd> to send, <kbd>Esc</kbd> to cancel. Disarms in {left}s.
      <div className={styles.row}>
        {/* Space would press the button too; only Enter and a click send, as the text above says. */}
        <button ref={focus.send} type="button" onClick={flow.commit} onKeyDown={(e) => { if (e.key === ' ') e.preventDefault() }}>Send now</button>
        <button type="button" onClick={flow.cancel}>Disarm</button>
      </div>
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
/** BUY, with why it is off: the engine's lock first, else what the ticket lacks. */
function BuyButton({ buy, flow, route }: Pick<BuyProps, 'buy' | 'flow' | 'route'>) {
  const enabled = buy.enabled && flow.lock === null
  return <button type="button" className={styles.buy} data-tone={buy.tone} data-real={route.real_money} disabled={!enabled} title={flow.lock ?? (enabled ? undefined : buy.label)} onClick={flow.press}>{route.real_money && enabled ? 'REAL ORDER · ' : ''}{buy.label}</button>
}
/** The BUY button, what it will do, and what happened to the last order: armed, sent, working, filled, protected. */
export function BuyBar({ buy, flow, route, quick, armWindowS, followed, reason, onQuick }: BuyProps) {
  const why = flow.lock ?? reason
  return (
    <div className={styles.bar}>
      {why ? <p className={styles.reason}>{why}</p> : null}
      <BuyButton buy={buy} flow={flow} route={route} />
      <p className={styles.route} data-real={route.real_money}>Sends to <strong>{route.destination}</strong>{route.real_money ? ' · REAL MONEY' : ''}</p>
      <div className={styles.row}>
        <label className={styles.quick} title={route.real_money ? 'Quick mode is not available on a live account: every real order is confirmed.' : 'Skips the confirmation. Every safety check still runs when the order is sent.'}>
          <input type="checkbox" checked={quick && !route.real_money} disabled={route.real_money} onChange={(e) => { onQuick(e.target.checked) }} /> Quick mode
        </label>
        <span className={styles.keys}><kbd>B</kbd> arm · <kbd>Enter</kbd> send</span>
      </div>
      {flow.staged?.mode === 'armed' ? <Armed staged={flow.staged} flow={flow} armWindowS={armWindowS} /> : null}
      {flow.notice ? <p className={styles.notice} role="status">{flow.notice}</p> : null}
      {flow.error ? <p className={styles.error} role="alert">{flow.error}<button type="button" aria-label="Dismiss" onClick={flow.dismiss}>✕</button></p> : null}
      {flow.placed ? <Result placed={flow.placed} followed={followed} onDismiss={flow.dismiss} /> : null}
    </div>
  )
}
