import { dotTone, type Dot, type PipelineView } from '../logic/pipelineView'
import styles from './PipelineStrip.module.css'

function DotItem({ dot, safe }: { dot: Dot; safe: boolean }) {
  return (
    <span className={styles.dotItem} title={`${dot.label}: ${dot.tip}`}>
      <span className={styles.dot} data-tone={dotTone(dot.state, safe)} />
      <span className={styles.text} data-tone={dotTone(dot.state, safe)}>{dot.label}</span>
    </span>
  )
}

/** One line of health: trading safe or blocked, then a dot per check, grouped by venue. */
export function PipelineStrip({ view }: { view: PipelineView }) {
  return (
    <div className={styles.strip}>
      <span className={styles.verdict} data-safe={view.safe}>{view.safe ? 'TRADING SAFE' : 'TRADING BLOCKED'}</span>
      {view.sections.map((section) => (
        <span key={section.tag} className={styles.section}>
          <span className={styles.rule} />
          <span className={styles.tag}>{section.tag}</span>
          {section.dots ? section.dots.map((d) => <DotItem key={d.label} dot={d} safe={view.safe} />) : <span className={styles.offline}>offline</span>}
        </span>
      ))}
    </div>
  )
}
