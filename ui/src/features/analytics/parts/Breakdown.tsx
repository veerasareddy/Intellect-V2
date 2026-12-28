import type { Statistics } from '@/contract/types'
import { Donut } from '@/shared/Donut'
import { exitView } from '@/shared/exits'
import { Panel } from '@/shared/Panel'
import { exitTone, RESULTS, SIDES } from '../logic/format'
import styles from './Breakdown.module.css'

/** Closed outside Intellect has no reason of an order. */
const exitLabel = (reason: Statistics['exits'][number]['of']): string => (reason === null ? 'Closed outside Intellect' : exitView(reason).label)

/** How the trades split: by result, by the way they closed, and by direction. */
export function Breakdown({ data }: { data: Statistics }) {
  return (
    <Panel title="Breakdown">
      <div className={styles.row}>
        <Donut title="Result" slices={data.results.map((m) => ({ label: RESULTS[m.of].label, count: m.trades, share: m.share_pct, tone: RESULTS[m.of].tone }))} />
        <Donut title="Closed by" slices={data.exits.map((m) => ({ label: exitLabel(m.of), count: m.trades, share: m.share_pct, tone: exitTone(m.of) }))} />
        <Donut title="Direction" slices={data.sides.map((m) => ({ label: SIDES[m.of].label, count: m.trades, share: m.share_pct, tone: SIDES[m.of].tone }))} />
      </div>
    </Panel>
  )
}
