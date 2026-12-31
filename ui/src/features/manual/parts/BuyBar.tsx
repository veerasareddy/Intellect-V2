import { useEffect, useRef } from 'react'
import { CommandBanner } from '@/shared/CommandBanner'
import { useNow } from '@/shared/useNow'
import { money, price } from '@/shared/positions/words'
import type { BuyState } from '../logic/buyButton'
import type { Followed, Placed } from '../logic/follow'
import { routeWords, type Route } from '../logic/route'
import type { Entry } from '../useEntry'
import { ARM_WINDOW_S, type OrderFlow, type Staged } from '../useOrderFlow'
import styles from './BuyBar.module.css'

interface BuyProps {
  readonly buy: BuyState
  readonly flow: OrderFlow
  readonly route: Route
  readonly entry: Entry
  readonly quick: boolean
  /** What became of the last order placed here. */
  readonly followed: Followed | null
  /** Why no entry may be made now; null where one may. */
  readonly lock: string | null
  /** What the ticket lacks. */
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

function Armed({ staged, flow }: { staged: Staged; flow: OrderFlow }) {
  const now = useNow(500).getTime()
  // An order on its way is no longer armed, so this is only ever shown before the sending.
  const focus = useSendFocus(false)
  const left = Math.max(0, Math.ceil(ARM_WINDOW_S - (now - staged.at) / 1000))
  return (
    <div ref={focus.block} className={styles.armed} role="status">
      <strong>ARMED</strong> {staged.ticket.qty} at {price(staged.ticket.limit_px ?? null)}, cost {money(staged.result.summary.cost)}. Press <kbd>Enter</kbd> to send, <kbd>Esc</kbd> to cancel. Disarms in {left}s.
      <div className={styles.row}>
        {/* Space would press the button too; only Enter and a click send, as the text above says. */}
        <button ref={focus.send} type="button" onClick={(e) => { if (e.detail <= 1) flow.commit() }} onKeyDown={(e) => { if (e.key === ' ') e.preventDefault() }}>Send now</button>
        <button type="button" onClick={flow.cancel}>Disarm</button>
      </div>
    </div>
  )
}

function Result({ placed, followed, onDismiss }: { placed: Placed; followed: Followed; onDismiss: () => void }) {
  return (
    <div className={styles.result} role="status" data-tone={followed.tone}>
      <div><strong>{followed.label}</strong> {placed.summary}</div>
      <div className={styles.meta}>Accepted by Intellect in {placed.ackMs} ms · trade {placed.tradeId}</div>
      <div className={styles.meta}>{followed.detail}</div>
      <button type="button" aria-label="Dismiss" onClick={onDismiss}>✕</button>
    </div>
  )
}

/** BUY, with why it is off: the lock first, else what the ticket lacks. */
function BuyButton({ buy, flow, route, lock }: Pick<BuyProps, 'buy' | 'flow' | 'route' | 'lock'>) {
  const enabled = buy.enabled && lock === null
  // The second click of a double click is not a second press.
  return <button type="button" className={styles.buy} data-tone={buy.tone} data-real={route.real} disabled={!enabled} title={lock ?? (enabled ? undefined : buy.label)} onClick={(e) => { if (e.detail <= 1) flow.press() }}>{route.real && enabled ? 'REAL ORDER · ' : ''}{buy.label}</button>
}

/** The BUY button, what it will do, and what happened to the last order. */
export function BuyBar({ buy, flow, route, entry, quick, followed, lock, reason, onQuick }: BuyProps) {
  const why = lock ?? reason
  return (
    <div className={styles.bar}>
      {why ? <p className={styles.reason}>{why}</p> : null}
      <CommandBanner banner={entry.refusal} onClose={entry.clearRefusal} />
      <BuyButton buy={buy} flow={flow} route={route} lock={lock} />
      <p className={styles.route} data-real={route.real}>Sends to <strong>{routeWords(route)}</strong></p>
      <div className={styles.row}>
        <label className={styles.quick} title={route.real ? 'Quick mode is not available on a live account: every real order is confirmed.' : 'Skips the confirmation. Every safety check still runs when the order is sent.'}>
          <input type="checkbox" checked={quick && !route.real} disabled={route.real} onChange={(e) => { onQuick(e.target.checked) }} /> Quick mode
        </label>
        <span className={styles.keys}><kbd>B</kbd> arm · <kbd>Enter</kbd> send</span>
      </div>
      {route.real ? <p className={styles.reason}>Quick mode is off on a live account: every real order is confirmed.</p> : null}
      {flow.staged?.mode === 'armed' ? <Armed staged={flow.staged} flow={flow} /> : null}
      {flow.notice ? <p className={styles.notice} role="status">{flow.notice}</p> : null}
      {flow.error ? <p className={styles.error} role="alert">{flow.error}<button type="button" aria-label="Dismiss" onClick={flow.dismiss}>✕</button></p> : null}
      {entry.placed && followed ? <Result placed={entry.placed} followed={followed} onDismiss={entry.clearPlaced} /> : null}
    </div>
  )
}
