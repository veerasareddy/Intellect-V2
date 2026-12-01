import type { Positions } from '@/data/positions'
import { formatHold } from '@/shared/duration'
import { etClock } from '@/shared/etTime'
import { formatMoney } from '@/shared/money'
import { Panel } from '@/shared/Panel'
import { timeToClose } from '../logic/time'
import styles from './SessionPulse.module.css'
function Tile({ label, value }: { label: string; value: string }) {
  return <div className={styles.tile}><div className={styles.cap}>{label}</div><div className={styles.val}>{value}</div></div>
}
/** The session in numbers, and the latest fills. */
export function SessionPulse({ summary: s, pulse }: { summary: Positions['summary']; pulse: Positions['pulse'] }) {
  return (
    <Panel title="Session pulse">
      <div className={styles.clock}><div className={styles.cap}>{s.market_open ? 'Market open · time left' : 'Market closed'}</div><div className={styles.time}>{timeToClose(s.seconds_to_close, s.market_open)}</div></div>
      <div className={styles.grid}>
        <Tile label="Contracts" value={`×${String(s.contracts)}`} />
        <Tile label="Average hold" value={formatHold(s.avg_hold_s)} />
        <Tile label="Fills" value={String(pulse.fills)} />
        <Tile label="Events" value={String(pulse.events)} />
      </div>
      <h3 className={styles.h}>Recent fills</h3>
      {pulse.recent_fills.length === 0 ? <p className={styles.none}>No fills yet.</p> : (
        <ul className={styles.fills} aria-label="Recent fills">
          {pulse.recent_fills.map((f) => (
            <li key={`${f.ts}${f.contract}${f.side}${String(f.qty)}`}><span className={styles.side} data-side={f.side}>{f.side}</span><span>{f.contract} ×{f.qty}</span><span className={styles.at}>{etClock(f.ts)}</span><span className={styles.px}>{formatMoney(f.price, f.currency)}</span></li>
          ))}
        </ul>
      )}
    </Panel>
  )
}
