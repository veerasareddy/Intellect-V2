import type { Analytics } from '@/data/analytics'
import { exitView } from '@/shared/exits'
import { Panel } from '@/shared/Panel'
import { money, percent } from '../logic/format'
import styles from './Tables.module.css'
/** How trades ended, and what each kind of ending was worth on average. */
export function ExitMix({ data }: { data: Analytics }) {
  return (
    <Panel title="How trades closed">
      <p className={styles.caption}>Informs: <strong>target percent and shield levels</strong>.</p>
      {data.exits.length === 0 ? <p className={styles.empty}>No counted trades yet.</p> : (
        <div className={styles.scroll}>
          <table className={styles.table}>
            <thead><tr><th>Closed by</th><th>Trades</th><th>Share</th><th>Average net</th></tr></thead>
            <tbody>{data.exits.map((e) => <tr key={e.name}><th scope="row"><span aria-hidden="true">{exitView(e.name).icon}</span> {exitView(e.name).label}</th><td>{e.count}</td><td>{percent(e.share, 0)}</td><td data-tone={e.avg_net === null || e.avg_net === 0 ? 'muted' : e.avg_net > 0 ? 'good' : 'bad'}>{money(e.avg_net, data.currency, { sign: true })}</td></tr>)}</tbody>
          </table>
        </div>
      )}
    </Panel>
  )
}
