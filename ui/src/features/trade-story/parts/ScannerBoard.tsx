import type { Scanner } from '@/data/decisions'
import { Chip } from '@/shared/Chip'
import { formatElapsed } from '../logic/time'
import styles from './ScannerBoard.module.css'
/** Each scanner with its state, last fire and cooldown. The name opens that scanner in Config. */
export function ScannerBoard({ scanners, onOpenConfig }: { scanners: readonly Scanner[]; onOpenConfig: (id: string) => void }) {
  return (
    <table className={styles.table}>
      <thead><tr>{['Scanner', 'State', 'Instrument', 'Direction', 'Trigger', 'Timeframe', 'Band', 'Cooldown', 'Last signal', 'Today'].map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
      <tbody>
        {scanners.map((s) => (
          <tr key={s.id} data-enabled={s.enabled}>
            <td><button type="button" className={styles.link} onClick={() => { onOpenConfig(s.id) }}>{s.id}</button><span className={styles.kind}>{s.kind}</span></td>
            <td><Chip tone={s.enabled ? 'live' : 'offline'}>{s.enabled ? 'ON' : 'OFF'}</Chip></td>
            <td className={styles.sym}>{s.instrument}</td>
            <td>{s.direction}</td>
            <td>{s.trigger}</td>
            <td>{s.timeframe}</td>
            <td>{s.band}</td>
            <td>{s.cooldown_remaining_s > 0 ? formatElapsed(s.cooldown_remaining_s) : 'ready'}</td>
            <td className={styles.last}>{s.last_signal ?? 'none yet'}</td>
            <td className={styles.num}>{s.signals_today}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
