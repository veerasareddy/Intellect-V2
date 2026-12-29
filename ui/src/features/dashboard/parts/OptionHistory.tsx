import type { HistoryReadiness, InstrumentReadiness } from '@/contract/types'
import { percentDown } from '@/shared/decimal'
import { etClock } from '@/shared/etTime'
import { useShell } from '@/shared/shell'
import { Stale } from '@/shared/Stale'
import type { Asked } from '@/shared/useAsked'
import { HISTORY_MS } from '../useDashboard'
import styles from './Board.module.css'
type Named = 'filling' | 'gapped' | 'listed_late' | 'vendor_unavailable'
const NAMED: readonly (readonly [Named, string])[] = [['filling', 'Filling'], ['gapped', 'Gapped'], ['listed_late', 'Listed late'], ['vendor_unavailable', 'Vendor unavailable']]
const SOURCES = { tastytrade: 'DXFeed, through tastytrade', ibkr: 'Interactive Brokers', synthetic: 'Invented sample data' } as const
const at = (time: string | null): string => (time === null ? '—' : etClock(time))
function Row({ r }: { readonly r: InstrumentReadiness }) {
  return (
    <tr>
      <th scope="row">{r.symbol}</th>
      <td>{r.ready_pct === null ? '—' : percentDown(r.ready_pct)} <small>{r.complete} of {r.fillable}</small></td>
      <td>{r.entries_open ? 'Open' : `Wait for ${percentDown(r.gate_pct)}`}</td>
      <td>{NAMED.map(([key, word]) => `${word} ${String(r[key].length)}`).join(' · ')}</td>
      <td>{r.source === null ? '—' : SOURCES[r.source]}</td>
      <td>{at(r.last_topup)} <small>next {at(r.next_topup)}</small></td>
      <td>{r.oldest_incomplete ?? '—'}</td>
    </tr>
  )
}
/** Each contract that is not complete, by name and what holds it. */
function Names({ instruments }: { readonly instruments: readonly InstrumentReadiness[] }) {
  const rows = instruments.flatMap((r) => NAMED.flatMap(([key, word]) => r[key].map((contract) => ({ contract, word }))))
  if (rows.length === 0) return null
  return (
    <details className={styles.names}>
      <summary>Not complete, by name ({rows.length})</summary>
      <ul>{rows.map((x) => <li key={`${x.contract} ${x.word}`}><b>{x.contract}</b> {x.word}</li>)}</ul>
    </details>
  )
}
function Table({ instruments }: { readonly instruments: readonly InstrumentReadiness[] }) {
  if (instruments.length === 0) return <p className={styles.quiet}>No instrument has option history to report.</p>
  return (
    <>
      <table>
        <thead><tr><th>Instrument</th><th>Complete</th><th>New entries</th><th>Not complete</th><th>History from</th><th>Last top-up (ET)</th><th>Oldest incomplete</th></tr></thead>
        <tbody>{instruments.map((r) => <Row key={r.symbol} r={r} />)}</tbody>
      </table>
      <Names instruments={instruments} />
    </>
  )
}
/** Option history of each instrument (REQ-UI-053, A17): the same figures as the Options page, and the one way there. */
export function OptionHistory({ history }: { readonly history: Asked<HistoryReadiness> }) {
  const { go } = useShell()
  return (
    <section className={styles.card} aria-label="Option history">
      <header><h2>Option history</h2><button type="button" onClick={() => { go('options-intelligence') }}>Open Options ›</button></header>
      <Stale asked={history} everyMs={HISTORY_MS} className={styles.warn} />
      {history.data === null
        ? <p className={styles.quiet} role="status">{history.problem === null ? 'Reading the option history…' : `The option history could not be read. ${history.problem}`}</p>
        : <Table instruments={history.data.instruments} />}
    </section>
  )
}
