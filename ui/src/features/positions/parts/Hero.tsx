import type { PositionRow, Positions } from '@/data/positions'
import { useCommandLock } from '@/shared/locks'
import { MetricTile } from '@/shared/MetricTile'
import { pnlTone } from '@/shared/tone'
import { totalText } from '../logic/money'
import { timeToClose } from '../logic/time'
import styles from './Hero.module.css'
interface HeroProps { readonly summary: Positions['summary']; readonly rows: readonly PositionRow[]; readonly busy: boolean; readonly onFlattenAll: () => void; readonly onCancelAll: () => void }
const toneOf = (pnl: number, count: number): 'good' | 'bad' | 'muted' => (count === 0 ? 'muted' : pnlTone(pnl) === 'good' ? 'good' : pnlTone(pnl) === 'bad' ? 'bad' : 'muted')
/** The page at a glance, and the two buttons that act on everything: close all positions, cancel all orders. */
export function Hero({ summary: s, rows, busy, onFlattenAll, onCancelAll }: HeroProps) {
  const deployed = rows.length === 0 ? '—' : `${totalText(s.deployed, rows, { whole: true })} → ${totalText(s.value_now, rows, { whole: true })}`
  const lock = useCommandLock()
  return (
    <section className={styles.hero} aria-label="Positions at a glance">
      <MetricTile value={totalText(s.net_pnl, rows, { sign: true })} label="Net P/L" tone={toneOf(s.net_pnl, rows.length)} sub="measured at the bid" />
      <MetricTile value={String(s.positions)} label="Positions" />
      <MetricTile value={String(s.working_orders)} label="Working orders" tone="gold" />
      <MetricTile value={deployed} label="Deployed → now" />
      <MetricTile value={rows.length === 0 ? '—' : totalText(s.if_targets_fill, rows, { sign: true, whole: true })} label="If targets fill" tone={rows.length === 0 ? 'muted' : 'good'} />
      <MetricTile value={timeToClose(s.seconds_to_close, s.market_open)} label="Time left" tone={s.market_open ? 'neutral' : 'muted'} />
      <div className={styles.buttons}>
        <button type="button" className={styles.close} {...lock(busy || rows.length === 0, rows.length === 0 ? 'No position is open.' : undefined)} onClick={onFlattenAll}>Close all</button>
        <button type="button" className={styles.cancel} {...lock(busy || s.working_orders === 0, s.working_orders === 0 ? 'No order is working.' : undefined)}onClick={onCancelAll}>✕ Cancel all</button>
      </div>
    </section>
  )
}
