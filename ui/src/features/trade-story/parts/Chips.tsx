import type { Chip } from '../story/view'
import styles from './Chips.module.css'
/** Labelled facts in a wrapping row. The tone colours the value; the words carry the meaning. */
export function Chips({ chips }: { readonly chips: readonly Chip[] }) {
  return (
    <dl className={styles.row}>
      {chips.map((c) => (
        <div key={c.label} className={styles.chip}>
          <dt className={styles.label}>{c.label}</dt>
          <dd className={styles.value} data-tone={c.tone}>{c.value}</dd>
        </div>
      ))}
    </dl>
  )
}
