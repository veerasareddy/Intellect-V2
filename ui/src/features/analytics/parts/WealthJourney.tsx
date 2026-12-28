import { Panel } from '@/shared/Panel'
import { useShell } from '@/shared/shell'
import styles from './WealthJourney.module.css'

const FIGURES = ['Book capital', 'Return on seed', 'This stage', 'Next target'] as const

/** Where the wealth plan stands. The engine keeps no plan yet, so the panel has no figure. */
export function WealthJourney() {
  const { go } = useShell()
  return (
    <Panel title="Wealth journey" headerRight={<button type="button" className={styles.link} onClick={() => { go('wealth') }}>Open Wealth →</button>}>
      <p className={styles.plan}>Intellect keeps no wealth plan yet, so there is nothing to show here.</p>
      <div className={styles.figures}>
        {FIGURES.map((label) => <div key={label} className={styles.figure}><span className={styles.label}>{label}</span><strong>—</strong></div>)}
      </div>
    </Panel>
  )
}
