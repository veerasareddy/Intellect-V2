import type { Manual } from '@/data/manual'
import styles from './RouteChips.module.css'
interface Props { readonly data: Manual; readonly onBroker: (id: string | null) => void; readonly onLegend: () => void }
/**
 * Where a manual order goes (REQ-UI-050), in the page header: any connected broker can be chosen for this order (the order broker set in
 * Config is the starting choice, and the engine's own orders always use it), LIVE in red when it is real money, and a Dry Run chip that says
 * what Dry Run covers: automated entries only. A manual order reaches the broker either way.
 */
export function RouteChips({ data, onBroker, onLegend }: Props) {
  const r = data.route
  return (
    <>
      <span className={styles.route} data-real={r.real_money} data-ready={r.broker_connected}>
        <b>Send to</b>
        <select className={styles.pick} aria-label="Send this order to" value={r.venue_id} onChange={(e) => { onBroker(r.choices.find((c) => c.id === e.target.value)?.is_default ? null : e.target.value) }}>
          {r.choices.map((c) => <option key={c.id} value={c.id}>{c.label}{c.account === null ? '' : ` ${c.account}`} · {c.environment}{c.is_default ? ' (your order broker)' : ''}</option>)}
        </select>
        {r.real_money ? <em>REAL MONEY</em> : null}{r.broker_connected ? null : <em>BROKER {r.venue_state}</em>}
      </span>
      <span className={styles.dry} data-on={data.dry_run} title="Dry Run simulates automated entries only. A manual order is sent to the broker either way.">AUTO: Dry Run {data.dry_run ? 'ON' : 'OFF'} <i>(automated entries only)</i></span>
      <button type="button" className={styles.keys} onClick={onLegend} aria-label="Show keyboard shortcuts">⌨ Keys <kbd>?</kbd></button>
    </>
  )
}
