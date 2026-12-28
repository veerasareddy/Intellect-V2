import type { Statistics } from '@/contract/types'
import { venueName } from '@/shared/figures'
import { Panel } from '@/shared/Panel'
import { milliseconds, ticks } from '../logic/format'
import styles from './Tables.module.css'

/** How well orders were filled against the limit, per broker, and how fast protection followed a fill. */
export function ExecutionQuality({ data }: { data: Statistics }) {
  const { brokers, fill_to_protection: protection } = data.execution
  return (
    <>
      <Panel title="Entry slippage by broker">
        <p className={styles.caption}>Informs: <strong>the entry discount, and which broker to use</strong>. Fill minus limit, in ticks: a minus sign is a better price than the limit asked for.</p>
        {brokers.length === 0 ? <p className={styles.empty}>No counted trades yet.</p> : (
          <div className={styles.scroll} tabIndex={0} role="region" aria-label="Entry slippage table">
            <table className={styles.table}>
              <thead><tr><th>Broker</th><th>Trades</th><th>Measured</th><th>Average slippage</th></tr></thead>
              <tbody>{brokers.map((b) => <tr key={b.venue}><th scope="row">{venueName(b.venue)}</th><td>{b.trades}</td><td>{b.slippage?.entries ?? '—'}</td><td>{ticks(b.slippage?.avg_ticks ?? null)}</td></tr>)}</tbody>
            </table>
          </div>
        )}
      </Panel>
      <Panel title="Fill to protection">
        <p className={styles.caption}>Informs: <strong>how long a position runs unprotected</strong>. Time from the first fill until the venue acknowledged the protective order.</p>
        <div className={styles.scroll} tabIndex={0} role="region" aria-label="Fill to protection table">
          <table className={styles.table}>
            <thead><tr><th>Trades measured</th><th>Median (p50)</th><th>Slowest 1% (p99)</th></tr></thead>
            <tbody><tr><th scope="row">{protection?.trades ?? '—'}</th><td>{milliseconds(protection?.p50_ms ?? null)}</td><td>{milliseconds(protection?.p99_ms ?? null)}</td></tr></tbody>
          </table>
        </div>
        {brokers.some((b) => b.venue === 'sim') ? <p className={styles.note}>The simulated venue answers instantly, so its times are not a measure of a real broker.</p> : null}
      </Panel>
    </>
  )
}
