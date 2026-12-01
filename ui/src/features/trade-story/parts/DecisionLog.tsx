import type { Decision } from '@/data/decisions'
import { etClock } from '@/shared/etTime'
import { failingGate, gateLabel } from '../logic/gates'
import { readings } from '../logic/readings'
import { DirectionChip } from '@/shared/DirectionChip'
import { TradeLink } from '@/shared/TradeLink'
import styles from './DecisionLog.module.css'
/** Every decision with its outcome. A suppressed one names the gate that stopped it and the reason in words, with the readings the strike had at the signal (bars, EMA 8 / 21 / 50, Moxy, Heikin-Ashi) and a way to its chart. */
export function DecisionLog({ decisions, onOpen, onChart }: { decisions: readonly Decision[]; onOpen: (id: string) => void; onChart: (d: Decision) => void }) {
  if (decisions.length === 0) return <p className={styles.empty}>No decisions match.</p>
  return (
    <table className={styles.table}>
      <thead><tr>{['Time', 'Scanner', 'Contract', 'Side', 'Outcome', 'Stopped at', 'Reason', 'Bars', 'EMA 8 / 21 / 50', 'Moxy', 'HA', 'Chart', 'Trade'].map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
      <tbody>
        {decisions.map((d) => {
          const gate = failingGate(d)
          const r = readings(d)
          return (
            <tr key={d.decision_id} data-outcome={d.outcome}>
              <td className={styles.time}>{etClock(d.ts)}</td>
              <td><button type="button" className={styles.open} onClick={() => { onOpen(d.decision_id) }}>{d.source}</button></td>
              <td className={styles.contract}>{d.contract ?? '—'}</td>
              <td><DirectionChip direction={d.direction} words="option" /></td>
              <td className={styles.outcome}>{d.outcome === 'APPROVED' ? '✓ Approved' : '✕ Suppressed'}</td>
              <td>{gate ? gateLabel(gate.gate) : '—'}</td>
              <td className={styles.reason}>{d.reason_text ?? d.reason_code ?? '—'}</td>
              <td className={styles.num}>{r.bars ?? '—'}</td>
              <td className={styles.num}>{r.ema}</td>
              <td className={styles.num}>{r.moxy}</td>
              <td className={styles.num}>{r.ha}</td>
              <td>{d.contract_id === null ? '—' : <button type="button" className={styles.open} aria-label={`Chart of ${d.contract ?? 'the strike'}`} onClick={() => { onChart(d) }}>Chart</button>}</td>
              <td className={styles.trade}>{d.trade_id ? <TradeLink id={d.trade_id} /> : '—'}</td>
            </tr>
          )
        })}
      </tbody>
    </table>
  )
}
