import type { Analytics } from '@/data/analytics'
import { Donut } from '@/shared/Donut'
import { Panel } from '@/shared/Panel'
import { directionTone, exitTone, resultTone } from '../logic/format'
import { exitView } from '@/shared/exits'
import styles from './Breakdown.module.css'
/** How the trades split: by result, by the way they closed, and by direction. */
export function Breakdown({ data }: { data: Analytics }) {
  return (
    <Panel title="Breakdown">
      <div className={styles.row}>
        <Donut title="Result" slices={data.results.map((m) => ({ label: m.name, count: m.count, tone: resultTone(m.name) }))} />
        <Donut title="Closed by" slices={data.exits.map((m) => ({ label: exitView(m.name).label, count: m.count, tone: exitTone(m.name) }))} />
        <Donut title="Direction" slices={data.directions.map((m) => ({ label: m.name, count: m.count, tone: directionTone(m.name) }))} />
      </div>
    </Panel>
  )
}
