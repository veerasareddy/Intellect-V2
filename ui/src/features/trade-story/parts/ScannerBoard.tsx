import type { ScannerRow } from '@/contract/types'
import { Chip } from '@/shared/Chip'
import { plainWord, written } from '@/shared/decimal'
import { etClock } from '@/shared/etTime'
import styles from './ScannerBoard.module.css'

const COLUMNS = ['Scanner', 'State', 'Instrument', 'Direction', 'Trigger', 'Timeframe', 'Band', 'Cooldown', 'Last signal', 'Today']
const band = (s: ScannerRow): string => (s.price_min === null && s.price_max === null ? '—' : `${written(s.price_min)}–${written(s.price_max)}`)

function Row({ scanner: s, onOpenConfig }: { readonly scanner: ScannerRow; readonly onOpenConfig: (id: string) => void }) {
  const on = s.state === 'ACTIVE'
  return (
    <tr data-enabled={on}>
      <td><button type="button" className={styles.link} onClick={() => { onOpenConfig(s.id) }}>{s.name}</button><span className={styles.kind}>{s.per_strike ? 'OSS' : 'UNDERLYING'}</span></td>
      <td><Chip tone={on ? 'live' : 'offline'}>{on ? 'ON' : plainWord(s.state).toUpperCase()}</Chip></td>
      <td className={styles.sym}>{s.instrument}</td>
      <td>{s.direction}</td>
      <td>{s.trigger === '' ? '—' : s.trigger}</td>
      <td>{s.time_frame}</td>
      <td>{band(s)}</td>
      <td>{s.cooling_until === null ? 'ready' : `until ${etClock(s.cooling_until)}`}</td>
      <td className={styles.last}>{s.last_signal === null ? 'none yet' : etClock(s.last_signal)}</td>
      <td className={styles.num}>{s.signals_today ?? '—'}</td>
    </tr>
  )
}

/** Each scanner with its state, last fire and cooldown. The name opens that scanner in Config. */
export function ScannerBoard({ scanners, onOpenConfig }: { readonly scanners: readonly ScannerRow[]; readonly onOpenConfig: (id: string) => void }) {
  if (scanners.length === 0) return <p className={styles.empty}>No scanner looks at this instrument. Scanners are made in the Studio, in Config.</p>
  return (
    <table className={styles.table}>
      <thead><tr>{COLUMNS.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
      <tbody>{scanners.map((s) => <Row key={s.id} scanner={s} onOpenConfig={onOpenConfig} />)}</tbody>
    </table>
  )
}
