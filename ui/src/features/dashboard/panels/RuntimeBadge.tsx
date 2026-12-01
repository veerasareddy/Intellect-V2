import type { HealthSnapshot } from '@/data/health'
import { Chip } from '@/shared/Chip'
import { runtimeBadge, syncText } from '../logic/runtimeBadge'
import styles from './RuntimeBadge.module.css'

export function RuntimeBadge({ snapshot }: { snapshot: HealthSnapshot }) {
  const badge = runtimeBadge(snapshot)
  return (
    <span className={styles.wrap}>
      <Chip tone={badge.tone}>Source: {badge.label}</Chip>
      {badge.degradedReason ? <span className={styles.reason}>{badge.degradedReason}</span> : null}
      {badge.sync ? (
        <span className={styles.sync}>
          <span>sync: P {badge.sync.prices}</span><span>O {badge.sync.options}</span>
          <b data-tone={badge.sync.tone}>{syncText(badge.sync.mode, badge.sync.tone)}</b>
        </span>
      ) : null}
    </span>
  )
}
