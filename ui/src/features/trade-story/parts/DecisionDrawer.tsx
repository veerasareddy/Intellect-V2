import type { Decision } from '@/data/decisions'
import { etClock } from '@/shared/etTime'
import { Drawer } from '@/shared/Drawer'
import { useDecisionDetail } from '../useDecisions'
import { DirectionChip } from '@/shared/DirectionChip'
import { GateList } from './GateList'
import { valueText } from '../logic/gates'
import styles from './DecisionDrawer.module.css'
interface DecisionDrawerProps { readonly id: string | null; readonly onClose: () => void; readonly onOpenTrade: (tradeId: string) => void }
function Body({ d, onOpenTrade }: { d: Decision; onOpenTrade: (tradeId: string) => void }) {
  const tradeId = d.trade_id
  return (
    <div>
      <div className={styles.summary} data-outcome={d.outcome}>
        <div className={styles.outcome}>{d.outcome === 'APPROVED' ? '✓ Approved' : '✕ Suppressed'}</div>
        <div className={styles.reason}>{d.reason_text ?? d.reason_code ?? 'All gates passed.'}</div>
        {d.reason_code ? <code className={styles.code}>{d.reason_code}</code> : null}
      </div>
      <dl className={styles.meta}>
        <div><dt>Time</dt><dd>{etClock(d.ts)}</dd></div>
        <div><dt>Scanner</dt><dd>{d.source}</dd></div>
        <div><dt>Lane</dt><dd>{d.lane}</dd></div>
        <div><dt>Contract</dt><dd>{d.contract ?? '—'}</dd></div>
        <div><dt>Side</dt><dd><DirectionChip direction={d.direction} words="option" /></dd></div>
        <div><dt>Book</dt><dd>{d.book}</dd></div>
      </dl>
      {tradeId ? <button type="button" className={styles.trade} onClick={() => { onOpenTrade(tradeId) }}>Open trade #{tradeId} →</button> : null}
      <h3 className={styles.h}>Gates, in the order they were checked</h3>
      <GateList decision={d} />
      {d.vog_reasons.length ? <><h3 className={styles.h}>VOG {d.vog ?? ''}</h3><ul className={styles.list}>{d.vog_reasons.map((r) => <li key={r}>{r}</li>)}</ul></> : null}
      <Facts title="Indicators at the signal" entries={Object.entries(d.indicators).map(([k, v]) => [k, valueText(v)] as const)} />
      <Facts title="Time spent per gate" entries={Object.entries(d.trace_us).map(([k, v]) => [k, `${String(v)} µs`] as const)} />
    </div>
  )
}
function Facts({ title, entries }: { title: string; entries: readonly (readonly [string, string])[] }) {
  if (entries.length === 0) return null
  return <><h3 className={styles.h}>{title}</h3><dl className={styles.meta}>{entries.map(([k, v]) => <div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}</dl></>
}
/** One decision in full: the outcome, every gate with the values it compared, the indicators and the timings. */
export function DecisionDrawer({ id, onClose, onOpenTrade }: DecisionDrawerProps) {
  const detail = useDecisionDetail(id)
  return (
    <Drawer open={id !== null} title="Decision" onClose={onClose}>
      {detail.state === 'loading' ? <p className={styles.note}>Loading the decision…</p> : null}
      {detail.state === 'failed' ? <p className={styles.bad} role="alert">This decision could not be loaded.</p> : null}
      {detail.state === 'ready' ? <Body d={detail.decision} onOpenTrade={onOpenTrade} /> : null}
    </Drawer>
  )
}
