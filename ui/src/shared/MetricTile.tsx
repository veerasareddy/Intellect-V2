import styles from './MetricTile.module.css'
type MetricTone = 'neutral' | 'gold' | 'good' | 'bad' | 'muted'
interface MetricTileProps { readonly value: string; readonly label: string; readonly tone?: MetricTone; readonly sub?: string | undefined }
/** One headline figure with its caption: the building block of a page's hero strip. */
export function MetricTile({ value, label, tone = 'neutral', sub }: MetricTileProps) {
  return (
    <div className={styles.tile} data-tone={tone}>
      <div className={styles.value} data-long={value.length > 13}>{value}</div>
      <div className={styles.label}>{label}</div>
      {sub ? <div className={styles.sub}>{sub}</div> : null}
    </div>
  )
}
