import type { Wealth } from '@/data/wealth'
import { Panel } from '@/shared/Panel'
import { whole } from '../logic/format'
import styles from './PlanSummary.module.css'
function Cell({ value, label }: { value: string; label: string }) {
  return <div className={styles.cell}><strong>{value}</strong><span>{label}</span></div>
}
/** Plain sums of the plan's own rows. Nothing here predicts what will happen. */
export function PlanSummary({ w }: { w: Wealth }) {
  const s = w.summary
  const c = w.currency
  return (
    <Panel title="Plan summary">
      <div className={styles.grid}>
        <Cell value={`${String(s.stages_done)}/${String(s.stages)}`} label="Stages done" />
        <Cell value={s.growth_multiple === null ? '—' : `${s.growth_multiple.toFixed(1)}x`} label="Plan growth" />
        <Cell value={whole(s.total_profit, c)} label="Plan profit" />
        <Cell value={whole(s.total_withdrawn, c)} label="Plan withdrawals" />
        <Cell value={whole(w.seed, c)} label="Seed" />
        <Cell value={whole(s.final_total, c)} label="Plan final total" />
      </div>
    </Panel>
  )
}
