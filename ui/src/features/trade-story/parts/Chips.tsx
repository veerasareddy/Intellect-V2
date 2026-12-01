import type { StoryChip } from '@/data/decisions'
import { formatValue } from '../logic/value'
import styles from './Chips.module.css'
/** Labelled facts in a wrapping row. The tone colours the value; the words carry the meaning. */
export function Chips({ chips }: { chips: readonly StoryChip[] }) {
  return (
    <dl className={styles.row}>
      {chips.map((c) => (
        <div key={c.label} className={styles.chip}>
          <dt className={styles.label}>{c.label}</dt>
          <dd className={styles.value} data-tone={c.tone}>{formatValue(c.value)}</dd>
        </div>
      ))}
    </dl>
  )
}
