import type { Manual } from '@/data/manual'
import styles from './Banners.module.css'
interface BannersProps { readonly data: Manual; readonly inApp: boolean; readonly stale: boolean;readonly switching: string | null; readonly switchError: string | null }
interface Item { readonly key: string; readonly tone: 'info' | 'warn' | 'bad'; readonly text: string }
/** Inside the app the chart and the chain mark their own age; only the old sample data below is meant here. */
const oldText = (inApp: boolean): string => (inApp ? 'The ticket, orders and positions below are not up to date.' : 'Showing the last figures received. The latest update failed, so prices may have moved.')
function items({ data, inApp, stale, switching, switchError }: BannersProps): Item[] {
  const out: Item[] = []
  if (switching) out.push({ key: 'switching', tone: 'info', text: `Switching to ${switching}…` })
  if (switchError) out.push({ key: 'switch-error', tone: 'bad', text: switchError })
  if (data.kill_switch) out.push({ key: 'kill', tone: 'bad', text: 'The kill switch is on. New entries are blocked; exits and cancels still work.' })
  if (!data.route.broker_connected) out.push({ key: 'broker', tone: 'bad', text: `The broker is ${data.route.venue_state.toLowerCase().replace(/_/g, ' ')}. Orders cannot be sent.` })
  if (stale) out.push({ key: 'stale', tone: 'warn', text: oldText(inApp) })
  return out
}
/** Everything that changes what the owner can safely do, said once at the top, in words. */
export function Banners(props: BannersProps) {
  const list = items(props)
  if (list.length === 0) return null
  return <div className={styles.list}>{list.map((i) => <p key={i.key} className={styles.item} data-tone={i.tone} role={i.tone === 'bad' ? 'alert' : 'status'}>{i.text}</p>)}</div>
}
