import type { Book } from '../useBook'
import styles from './Banners.module.css'

interface Item { readonly key: string; readonly tone: 'info' | 'warn' | 'bad'; readonly text: string }

function items({ mode, old, data, orders, route }: Book): Item[] {
  const out: Item[] = []
  if (mode?.kill_switch) out.push({ key: 'kill', tone: 'bad', text: 'The kill switch is on. New entries are blocked; exits and cancels still work.' })
  if (route.problem !== null) out.push({ key: 'route', tone: 'bad', text: route.problem })
  if (data === null || orders === null) out.push({ key: 'unread', tone: 'warn', text: 'Positions and orders have not been read. Do not take an empty list below as none.' })
  else if (old) out.push({ key: 'old', tone: 'warn', text: 'The orders and positions below are not up to date.' })
  return out
}

/** Everything that changes what the owner can safely do, said once at the top, in words. */
export function Banners({ book }: { readonly book: Book }) {
  const list = items(book)
  if (list.length === 0) return null
  return <div className={styles.list}>{list.map((i) => <p key={i.key} className={styles.item} data-tone={i.tone} role={i.tone === 'bad' ? 'alert' : 'status'}>{i.text}</p>)}</div>
}
