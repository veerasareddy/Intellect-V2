import styles from './ViewPills.module.css'
interface Pill<K extends string> { readonly key: K; readonly label: string; readonly count: number | null; readonly icon?: string; readonly muted?: boolean }
interface ViewPillsProps<K extends string> {
  readonly label: string
  readonly pills: readonly Pill<K>[]
  readonly current: K
  readonly onChange: (key: K) => void
}
/** Switches between groups of trades, each showing how many it holds. */
export function ViewPills<K extends string>({ label, pills, current, onChange }: ViewPillsProps<K>) {
  return (
    <div className={styles.row} role="tablist" aria-label={label}>
      {pills.map((pill) => (
        <button key={pill.key} type="button" role="tab" aria-selected={pill.key === current} data-muted={pill.muted === true}
          className={styles.pill} onClick={() => { onChange(pill.key) }}>
          {pill.icon ? <span aria-hidden="true">{pill.icon}</span> : null}
          {pill.label}
          <span className={styles.count}>{pill.count ?? '—'}</span>
        </button>
      ))}
    </div>
  )
}
