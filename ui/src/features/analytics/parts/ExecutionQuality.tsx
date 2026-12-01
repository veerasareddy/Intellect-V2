import type { Analytics } from '@/data/analytics'
import { isSimulated } from '@/data/source'
import { Panel } from '@/shared/Panel'
import { milliseconds, ticks } from '../logic/format'
import styles from './Tables.module.css'
/** How well orders were filled against the limit, per broker, and how fast protection followed a fill. */
export function ExecutionQuality({ data }: { data: Analytics }) {
  const { brokers, protection } = data.execution
  return (
    <>
      <Panel title="Entry slippage by broker">
        <p className={styles.caption}>Informs: <strong>the entry discount, and which broker to use</strong>. Fill minus limit, in ticks: a minus sign is a better price than the limit asked for.</p>
        {brokers.length === 0 ? <p className={styles.empty}>No counted trades yet.</p> : (
          <div className={styles.scroll}>
            <table className={styles.table}>
              <thead><tr><th>Broker</th><th>Trades</th><th>Measured</th><th>Average slippage</th></tr></thead>
              <tbody>{brokers.map((b) => <tr key={b.venue}><th scope="row">{b.venue}</th><td>{b.trades}</td><td>{b.measured}</td><td>{ticks(b.avg_slippage_ticks)}</td></tr>)}</tbody>
            </table>
          </div>
        )}
      </Panel>
      <Panel title="Fill to protection">
        <p className={styles.caption}>Informs: <strong>how long a position runs unprotected</strong>. Time from the first fill until the venue acknowledged the protective order.</p>
        <div className={styles.scroll}>
          <table className={styles.table}>
            <thead><tr><th>Trades measured</th><th>Median (p50)</th><th>Slowest 1% (p99)</th></tr></thead>
            <tbody><tr><th scope="row">{protection.measured}</th><td>{milliseconds(protection.p50_ms)}</td><td>{milliseconds(protection.p99_ms)}</td></tr></tbody>
          </table>
        </div>
        {isSimulated() ? <p className={styles.note}>The simulated venue answers instantly, so these times are not a measure of a real broker.</p> : null}
      </Panel>
    </>
  )
}
