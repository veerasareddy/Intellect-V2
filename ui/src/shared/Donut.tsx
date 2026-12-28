import { percentWritten } from './decimal'
import styles from './Donut.module.css'
export type DonutTone = 'good' | 'bad' | 'gold' | 'cyan' | 'purple' | 'muted'
/** `share` is the engine's own share of one, written as sent; without it the ring's counts give it. */
interface Slice { readonly label: string; readonly count: number; readonly tone: DonutTone; readonly share?: string }
const RADIUS = 42
const CIRCUMFERENCE = 2 * Math.PI * RADIUS
/** Shares of a whole as a ring, with the total in the middle and every slice named with its count in the legend. */
export function Donut({ title, slices }: { title: string; slices: readonly Slice[] }) {
  const total = slices.reduce((s, x) => s + x.count, 0)
  let from = 0
  return (
    <figure className={styles.donut}>
      <figcaption className={styles.title}>{title}</figcaption>
      <div className={styles.ring}>
        <svg viewBox="0 0 100 100" role="img" aria-label={`${title}: ${slices.map((s) => `${String(s.count)} ${s.label}`).join(', ') || 'no trades'}`}>
          <circle className={styles.track} cx="50" cy="50" r={RADIUS} />
          {total === 0 ? null : slices.filter((s) => s.count > 0).map((s) => {
            const length = (s.count / total) * CIRCUMFERENCE
            const at = from
            from += length
            return <circle key={s.label} className={styles.slice} data-tone={s.tone} cx="50" cy="50" r={RADIUS} strokeDasharray={`${String(length)} ${String(CIRCUMFERENCE - length)}`} strokeDashoffset={-at} transform="rotate(-90 50 50)" />
          })}
        </svg>
        <div className={styles.centre}><strong>{total}</strong><span>{total === 1 ? 'trade' : 'trades'}</span></div>
      </div>
      <ul className={styles.legend}>
        {slices.map((s) => <li key={s.label}><i className={styles.dot} data-tone={s.tone} />{s.label}<span>{s.count}{s.share !== undefined ? ` (${percentWritten(s.share, 0)})` : total > 0 ? ` (${((s.count / total) * 100).toFixed(0)}%)` : ''}</span></li>)}
      </ul>
    </figure>
  )
}
