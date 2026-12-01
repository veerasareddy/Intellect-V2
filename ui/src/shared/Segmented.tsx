import styles from './Segmented.module.css'
interface Option<K extends string> { readonly key: K; readonly label: string }
interface SegmentedProps<K extends string> {
  readonly label: string
  readonly options: readonly Option<K>[]
  readonly value: K
  readonly onChange: (key: K) => void
}
/** A small group of mutually exclusive choices, one always chosen: a range, a book. */
export function Segmented<K extends string>({ label, options, value, onChange }: SegmentedProps<K>) {
  return (
    <div className={styles.group} role="group" aria-label={label}>
      {options.map((o) => <button key={o.key} type="button" className={styles.option} aria-pressed={o.key === value} onClick={() => { onChange(o.key) }}>{o.label}</button>)}
    </div>
  )
}
