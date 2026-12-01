import type { ReadyItem } from '../logic/readiness'
import styles from './ReadinessStrip.module.css'

export function ReadinessStrip({ items }: { items: readonly ReadyItem[] }) {
  return (
    <div className={styles.strip} aria-label="Feed readiness">
      <span className={styles.label}>FEEDS:</span>
      {items.map((item) => (
        <span key={item.label} className={styles.item} title={item.title}>
          {item.label}: <b className={styles.value} data-tone={item.tone}>{item.text}</b>
        </span>
      ))}
    </div>
  )
}
