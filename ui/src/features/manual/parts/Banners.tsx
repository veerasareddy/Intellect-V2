import type { Manual } from '@/data/manual'
import styles from './Banners.module.css'
interface BannersProps { readonly data: Manual; readonly stale: boolean; readonly switching: string | null; readonly switchError: string | null }
interface Item { readonly key: string; readonly tone: 'info' | 'warn' | 'bad'; readonly text: string }
const HEALTH_TEXT: Readonly<Record<string, string>> = {
  DELAYED: 'The option chain is delayed. Prices may lag the market.',
  STALE: 'The option chain is stale. Prices on screen may be old, and BUY is blocked until the feed is live.',
  FROZEN: 'The option chain is frozen. BUY is blocked until the feed is live.',
}
function items({ data, stale, switching, switchError }: BannersProps): Item[] {
  const out: Item[] = []
  if (switching) out.push({ key: 'switching', tone: 'info', text: `Switching to ${switching}…` })
  if (switchError) out.push({ key: 'switch-error', tone: 'bad', text: switchError })
  if (data.kill_switch) out.push({ key: 'kill', tone: 'bad', text: 'The kill switch is on. New entries are blocked; exits and cancels still work.' })
  if (!data.route.broker_connected) out.push({ key: 'broker', tone: 'bad', text: `The broker is ${data.route.venue_state.toLowerCase().replace(/_/g, ' ')}. Orders cannot be sent.` })
  const health = data.chain ? HEALTH_TEXT[data.chain.health] : undefined
  if (health) out.push({ key: 'health', tone: 'warn', text: health })
  if (stale) out.push({ key: 'stale', tone: 'warn', text: 'Showing the last figures received. The latest update failed, so prices may have moved.' })
  return out
}
/** Everything that changes what the owner can safely do, said once at the top, in words. */
export function Banners(props: BannersProps) {
  const list = items(props)
  if (list.length === 0) return null
  return <div className={styles.list}>{list.map((i) => <p key={i.key} className={styles.item} data-tone={i.tone} role={i.tone === 'bad' ? 'alert' : 'status'}>{i.text}</p>)}</div>
}
