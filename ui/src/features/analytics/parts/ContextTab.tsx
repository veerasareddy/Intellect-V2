import type { Statistics } from '@/contract/types'
import { BlockedSignals } from './BlockedSignals'
import { ExitMix } from './ExitMix'
import { TimeWindows } from './TimeWindows'
import { VixRegime } from './VixRegime'
import styles from './PerformanceTab.module.css'
/** When and under what conditions it works: entry hours, VIX level, the way trades close, and the signals that were refused. */
export function ContextTab({ data }: { data: Statistics }) {
  return (
    <div className={styles.grid}>
      <div className={styles.main}><TimeWindows data={data} /><BlockedSignals data={data} /></div>
      <div className={styles.side}><VixRegime data={data} /><ExitMix data={data} /></div>
    </div>
  )
}
