import type { Broker } from '@/data/settings'
import { useCommandLock } from '@/shared/locks'
import styles from './Cards.module.css'
interface Props { readonly b: Broker; readonly busy: boolean; readonly onConnect: () => void; readonly onDisconnect: () => void }
/** Why this broker cannot be disconnected right now, in words, or null: it is where orders or prices come from, or it holds open trades. */
function stayReason(b: Broker): string | null {
  if (b.sends_orders || b.gives_prices) return `It is your ${b.sends_orders && b.gives_prices ? 'order and price broker' : b.sends_orders ? 'order broker' : 'price broker'}. Choose another one first, under Where orders and prices go.`
  if (b.open_trades > 0) return `${String(b.open_trades)} ${b.open_trades === 1 ? 'trade is' : 'trades are'} open here, so it cannot be disconnected yet. Close ${b.open_trades === 1 ? 'it' : 'them'} first.`
  return null
}
function Summary({ b }: { b: Broker }) {
  if (b.state === 'NOT_CONNECTED') return <p className={styles.line}>{b.tagline}</p>
  return (
    <>
      <p className={styles.line}>{b.environment === 'live' ? <span className={styles.real}>REAL MONEY</span> : <span className={styles.paper}>PAPER</span>} account {b.account}</p>
      {b.sends_orders || b.gives_prices ? <p className={styles.roles}>{b.sends_orders ? <span>Sends your orders</span> : null}{b.gives_prices ? <span>Gives your prices</span> : null}</p> : null}
    </>
  )
}
/** One broker: whether it is connected, which account, what it serves, and the one button that matters next. */
export function BrokerCard({ b, busy, onConnect, onDisconnect }: Props) {
  const on = b.state !== 'NOT_CONNECTED'
  const stay = stayReason(b)
  const lock = useCommandLock()
  return (
    <article className={styles.card} data-state={b.state} aria-label={`${b.label} connection`}>
      <header className={styles.head}><strong>{b.label}</strong><span className={styles.state} data-state={b.state}>{b.state_text}</span></header>
      <Summary b={b} />
      <div className={styles.actions}>
        <button type="button" className={styles.primary} {...lock(busy)} onClick={onConnect} aria-label={`${on ? 'Reconnect' : 'Connect'} ${b.label}`}>{on ? 'Reconnect' : 'Connect'}</button>
        {on ? <button type="button" className={styles.quiet} {...lock(busy || stay !== null, stay ?? undefined)} onClick={onDisconnect} aria-label={`Disconnect ${b.label}`}>Disconnect</button> : null}
      </div>
      {on && stay !== null ? <p className={styles.hint}>{stay}</p> : null}
    </article>
  )
}
