import type { Wealth } from '@/data/wealth'
import { Panel } from '@/shared/Panel'
import { money } from '../logic/format'
import styles from './CapitalPanel.module.css'
function Line({ label, value, note, strong }: { label: string; value: string; note: string; strong?: boolean }) {
  return <div className={styles.line} data-strong={strong ?? false}><div><span className={styles.label}>{label}</span><span className={styles.note}>{note}</span></div><span className={styles.value}>{value}</span></div>
}
/** Four different numbers that are never mixed (REQ-WM-009): what the ledger holds, what the plan adds so sizing never falls below its seed, what orders are sized from, and what the broker would lend. */
export function CapitalPanel({ w }: { w: Wealth }) {
  const c = w.currency
  const bp = w.capital.broker_buying_power
  return (
    <Panel title="Capital: four separate numbers">
      <Line label="Book capital" note="Ledger money: the opening balance plus every posting. This is what you own in the plan." value={money(w.capital.book, c)} />
      <Line label="Sizing credit" note="Added by the plan so sizing never falls below the seed. It is not money." value={money(w.capital.sizing_credit, c)} />
      <Line label="Sizing capital" note="Book plus credit: the figure orders are sized from." value={money(w.capital.sizing_capital, c)} strong />
      <Line label={`Broker buying power (${bp.venue})`} note="What the broker would lend. It is not plan capital and is never used for sizing." value={money(bp.amount, c)} />
    </Panel>
  )
}
