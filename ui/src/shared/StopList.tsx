// What is open, as the engine listed it (19 §4). It decides nothing and works nothing out.
import type { StopList as List, StopOrder, StopPosition } from '@/contract/types'
import { atStopText, haltText, orderStateText, protectionOf, unprotectedFirst, venuesText } from './stopWords'
import styles from './StopDialog.module.css'

// The contract gives a position and an order only ids, so they are shown small and never taken apart.
function Position({ position }: { position: StopPosition }) {
  const { text, unprotected } = protectionOf(position.protection)
  return (
    <li className={styles.row} data-unprotected={unprotected || undefined}>
      <span className={styles.what}>{position.side} {position.qty}{position.simulated && ' · Simulated'}</span>
      <span className={styles.id}>{position.position}</span>
      <span>{unprotected && <strong className={styles.mark}>NOT PROTECTED </strong>}{text}</span>
    </li>
  )
}

function Order({ order }: { order: StopOrder }) {
  return (
    <li className={styles.row}>
      <span className={styles.what}>{order.side} {order.open_qty}{order.simulated && ' · Simulated'}</span>
      <span className={styles.id}>{order.contract} · {order.account}</span>
      <span>{orderStateText(order.state)}. {atStopText(order.at_stop)}</span>
    </li>
  )
}

export function StopList({ list, played }: { list: List; played: boolean }) {
  const known = list.state_known
  return (
    <>
      {!known && <p className={styles.bad}>Intellect does not know everything that is open.{!played && ' Check at your broker.'}</p>}
      {list.halt !== null && <p className={styles.bad}>{haltText(list.halt)}</p>}
      {list.venues_not_ready.length > 0 && <p className={styles.bad}>Not ready, so what is open there may be missing: {venuesText(list.venues_not_ready)}.</p>}
      {list.in_session_window && <p className={styles.note}>The trading session is running now.</p>}
      <h3 className={styles.heading}>Open positions</h3>
      {list.positions.length === 0 ? <p className={styles.note}>{known ? 'No position is open.' : 'No position is listed.'}</p> : (
        <ul className={styles.rows} aria-label="Open positions">
          {unprotectedFirst(list.positions).map((position) => <Position key={position.position} position={position} />)}
        </ul>
      )}
      <h3 className={styles.heading}>Orders that can still fill</h3>
      {list.orders.length === 0 ? <p className={styles.note}>{known ? 'No order can still fill.' : 'No order is listed.'}</p> : (
        <ul className={styles.rows} aria-label="Orders that can still fill">
          {list.orders.map((order) => <Order key={order.order_id} order={order} />)}
        </ul>
      )}
      {list.fees_not_final > 0 && <p className={styles.note}>Fees that are not final yet: {list.fees_not_final}.</p>}
    </>
  )
}
