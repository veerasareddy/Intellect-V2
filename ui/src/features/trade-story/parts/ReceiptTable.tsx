import type { ConfigReceipt, DecisionDetail, Trade } from '@/contract/types'
import { etClockMs } from '@/shared/etTime'
import { priceText } from '../logic/values'
import { observedRows, settingName, settingRows, settingText } from '../story/config'
import type { Step } from '../story/view'
import { Chips } from './Chips'
import styles from './ReceiptTable.module.css'

function Table({ label, head, rows }: { readonly label: string; readonly head: readonly string[]; readonly rows: readonly (readonly string[])[] }) {
  return (
    <table className={styles.table} aria-label={label}>
      <thead><tr>{head.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
      <tbody>
        {rows.map((cells, at) => <tr key={`${String(at)} ${cells[0] ?? ''}`}>{cells.map((c, i) => (i === 0 ? <th key={head[i]} scope="row">{c}</th> : <td key={head[i]}>{c}</td>))}</tr>)}
      </tbody>
    </table>
  )
}

function Configured({ receipt, currency }: { readonly receipt: ConfigReceipt; readonly currency: string | null }) {
  const changed = receipt.adjustments.map((a) => [settingName(a.field), settingText(a.field, a.configured, currency), settingText(a.field, a.applied, currency), a.reason.message])
  return (
    <>
      <p className={styles.version}>Configuration version <strong>v{receipt.config_version}</strong></p>
      <Table label="Configured" head={['Setting', 'Configured']} rows={settingRows(receipt.resolved, currency)} />
      <h4 className={styles.sub}>Changed by the engine</h4>
      {changed.length === 0 ? <p className={styles.none}>Nothing. The configured values were used.</p> : <Table label="Changed by the engine" head={['Setting', 'Configured', 'Applied', 'Why']} rows={changed} />}
      {receipt.waiting.length === 0 ? null : <p className={styles.none}>Waiting to take effect: {receipt.waiting.map(settingName).join(', ')}</p>}
    </>
  )
}

function Changes({ changes }: { readonly changes: readonly Step[] }) {
  if (changes.length === 0) return <p className={styles.none}>No order was changed after the entry.</p>
  return (
    <ul className={styles.changes} aria-label="Changes after entry">
      {changes.map((c) => <li key={c.n}><span>{etClockMs(c.ts)}</span> {c.title}: {c.facts.map((f) => `${f.label} ${f.value}`).join(' · ')}</li>)}
    </ul>
  )
}

interface Props {
  readonly receipt: ConfigReceipt | null
  readonly trade: Trade
  readonly decision: DecisionDetail | null
  readonly changes: readonly Step[]
  readonly currency: string | null
}

/** What the configuration said, what the trade did, and what the engine observed at each gate. */
export function ReceiptTable({ receipt, trade, decision, changes, currency }: Props) {
  return (
    <div>
      {receipt === null ? <p className={styles.none}>No configuration receipt: this trade was not decided by the engine.</p> : <Configured receipt={receipt} currency={currency} />}
      <h4 className={styles.sub}>Executed</h4>
      <Chips chips={[{ label: 'Quantity', value: trade.qty }, { label: 'Entry price', value: priceText(trade.entry_px, currency) }, { label: 'Exit price', value: priceText(trade.exit_px, currency) }]} />
      <h4 className={styles.sub}>Changes after entry</h4>
      <Changes changes={changes} />
      {decision === null ? null : (
        <>
          <h4 className={styles.sub}>Observed at the gates</h4>
          <Table label="Observed at the gates" head={['Gate', 'Result', 'Observed']} rows={observedRows(decision, currency).map((r) => [r.gate, r.result, r.seen])} />
        </>
      )}
    </div>
  )
}
