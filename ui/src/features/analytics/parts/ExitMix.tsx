import type { Statistics } from '@/contract/types'
import { percentWritten } from '@/shared/decimal'
import { exitView } from '@/shared/exits'
import { amountSign, amountText, toneOfSign } from '@/shared/figures'
import { Panel } from '@/shared/Panel'
import styles from './Tables.module.css'

function Row({ e }: { e: Statistics['exits'][number] }) {
  const view = e.of === null ? { icon: '—', label: 'Closed outside Intellect' } : exitView(e.of)
  return (
    <tr>
      <th scope="row"><span aria-hidden="true">{view.icon}</span> {view.label}</th><td>{e.trades}</td><td>{percentWritten(e.share_pct, 0)}</td>
      <td data-tone={toneOfSign(amountSign(e.avg_net))}>{amountText(e.avg_net)}</td>
    </tr>
  )
}

/** How trades ended, and what each kind of ending was worth on average. */
export function ExitMix({ data }: { data: Statistics }) {
  return (
    <Panel title="How trades closed">
      <p className={styles.caption}>Informs: <strong>target percent and shield levels</strong>.</p>
      {data.exits.length === 0 ? <p className={styles.empty}>No counted trades yet.</p> : (
        <div className={styles.scroll} tabIndex={0} role="region" aria-label="How trades closed table">
          <table className={styles.table}>
            <thead><tr><th>Closed by</th><th>Trades</th><th>Share</th><th>Average net</th></tr></thead>
            <tbody>{data.exits.map((e) => <Row key={e.of ?? ''} e={e} />)}</tbody>
          </table>
        </div>
      )}
    </Panel>
  )
}
