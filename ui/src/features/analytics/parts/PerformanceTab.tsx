import type { Analytics } from '@/data/analytics'
import { Breakdown } from './Breakdown'
import { EquityCurve } from './EquityCurve'
import { RiskStreaks } from './RiskStreaks'
import { StrategyTable } from './StrategyTable'
import { WealthJourney } from './WealthJourney'
import styles from './PerformanceTab.module.css'
/** The answer to "how is it going": per strategy, the curve, the split of results, the risk, and where the wealth plan stands. */
export function PerformanceTab({ data }: { data: Analytics }) {
  return (
    <div className={styles.grid}>
      <div className={styles.main}><StrategyTable data={data} /><EquityCurve data={data} /></div>
      <div className={styles.side}><Breakdown data={data} /><RiskStreaks data={data} /></div>
      <div className={styles.wide}><WealthJourney data={data} /></div>
    </div>
  )
}
