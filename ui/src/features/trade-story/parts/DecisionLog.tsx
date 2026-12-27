import type { DecisionRow } from '@/contract/types'
import { etClock } from '@/shared/etTime'
import { DirectionChip } from '@/shared/DirectionChip'
import { TradeLink } from '@/shared/TradeLink'
import { contractWords, OUTCOME, readingWords, stoppedAt } from '../logic/words'
import styles from './DecisionLog.module.css'

const COLUMNS = ['Time', 'Scanner', 'Contract', 'Side', 'Outcome', 'Stopped at', 'Reason', 'Bars', 'EMA 8 / 21 / 50', 'Moxy', 'HA', 'Chart', 'Trade']

interface RowProps { readonly d: DecisionRow; readonly onOpen: (id: string) => void; readonly onChart: (d: DecisionRow) => void }

function Row({ d, onOpen, onChart }: RowProps) {
  const readings = readingWords(d.readings)
  return (
    <tr data-outcome={d.outcome}>
      <td className={styles.time}>{etClock(d.at)}</td>
      <td><button type="button" className={styles.open} onClick={() => { onOpen(d.decision_id) }}>{d.scanner?.name ?? 'Your order'}</button></td>
      <td className={styles.contract}>{contractWords(d.contract)}</td>
      <td><DirectionChip direction={d.side} words="option" /></td>
      <td className={styles.outcome}>{OUTCOME[d.outcome]}</td>
      <td>{stoppedAt(d.ended_by)}</td>
      <td className={styles.reason}>{d.ended_by?.message ?? '—'}</td>
      <td className={styles.num}>{d.bars ?? '—'}</td>
      <td className={styles.num}>{readings.ema}</td>
      <td className={styles.num}>{readings.moxy}</td>
      <td className={styles.num}>{readings.ha}</td>
      <td>{d.contract_id === null ? '—' : <button type="button" className={styles.open} aria-label={`Chart of the strike at ${etClock(d.at)}`} onClick={() => { onChart(d) }}>Chart</button>}</td>
      <td className={styles.trade}>{d.trade_id === null ? '—' : <TradeLink id={d.trade_id} />}</td>
    </tr>
  )
}

/** Every decision with its outcome. One without a trade names where it ended and the engine's reason in words, with the bars the strike had at the signal and a way to its chart. */
export function DecisionLog({ decisions, onOpen, onChart }: { readonly decisions: readonly DecisionRow[]; readonly onOpen: (id: string) => void; readonly onChart: (d: DecisionRow) => void }) {
  if (decisions.length === 0) return <p className={styles.empty}>No decisions match.</p>
  return (
    <table className={styles.table}>
      <thead><tr>{COLUMNS.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
      <tbody>{decisions.map((d) => <Row key={d.decision_id} d={d} onOpen={onOpen} onChart={onChart} />)}</tbody>
    </table>
  )
}
