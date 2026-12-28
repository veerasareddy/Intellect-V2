import type { Statistics } from '@/contract/types'
import { Breakdown } from './Breakdown'
import { EquityCurve } from './EquityCurve'
import { RiskStreaks } from './RiskStreaks'
import { StrategyTable } from './StrategyTable'
import { WealthJourney } from './WealthJourney'
import styles from './PerformanceTab.module.css'

/** The answer to "how is it going": per strategy and scanner, the curve, the split of results, the risk, and where the wealth plan stands. */
export function PerformanceTab({ data }: { data: Statistics }) {
  return (
    <div className={styles.grid}>
      <div className={styles.main}>
        <StrategyTable title="Strategy performance" column="Strategy" caption="keep, tune or disable a strategy" rows={data.strategies} />
        <StrategyTable title="Scanner performance" column="Scanner" caption="keep, tune or disable a scanner" rows={data.scanners} />
        <EquityCurve curve={data.curve} currency={data.summary?.net.currency ?? null} />
      </div>
      <div className={styles.side}><Breakdown data={data} /><RiskStreaks summary={data.summary} /></div>
      <div className={styles.wide}><WealthJourney /></div>
    </div>
  )
}
