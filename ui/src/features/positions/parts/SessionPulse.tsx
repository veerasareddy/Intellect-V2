import { formatHold } from '@/shared/duration'
import { Panel } from '@/shared/Panel'
import { books } from '@/shared/positions/books'
import styles from './SessionPulse.module.css'

function Tile({ label, value }: { label: string; value: string }) {
  return <div className={styles.tile}><div className={styles.cap}>{label}</div><div className={styles.val}>{value}</div></div>
}

interface PulseProps {
  readonly totals: Parameters<typeof books>[0]
  /** Of the trades that closed today in the book of automated entries; null while unknown. */
  readonly averageHoldS: number | null
}

/** The session in numbers. What the engine does not send yet says so, and is never counted here. */
export function SessionPulse({ totals, averageHoldS }: PulseProps) {
  const shown = books(totals)
  return (
    <Panel title="Session pulse">
      <div className={styles.grid}>
        {shown.map((b) => <Tile key={b.label ?? 'only'} label={b.label === null ? 'Contracts' : `Contracts, ${b.label.toLowerCase()}`} value={`×${String(b.totals.contracts)}`} />)}
        <Tile label="Average hold today" value={formatHold(averageHoldS)} />
        <Tile label="Fills" value="—" />
        <Tile label="Events" value="—" />
      </div>
      <h3 className={styles.h}>Recent fills</h3>
      <p className={styles.none}>Intellect does not send this page today’s fills yet; see them in Trade Story.</p>
    </Panel>
  )
}
