import type { SpreadStreak } from '@/data/spreads'
import styles from './Today.module.css'
const runText = (s: SpreadStreak): string => (s.current === null ? 'no closed spreads yet' : `${String(s.current.length)} ${s.current.kind === 'WIN' ? 'win' : 'loss'}${s.current.length === 1 ? '' : s.current.kind === 'WIN' ? 's' : 'es'} in a row`)
/** The last twenty results as small marks, oldest to newest, with the win rate over them and the run now. Dry runs and provisional receipts are not in it. */
export function Streak({ streak }: { streak: SpreadStreak }) {
  return (
    <div className={styles.item} aria-label="Recent results">
      <span className={styles.label}>Streak · last 20</span>
      <span className={styles.line}>
        <strong className={styles.value} data-tone={streak.win_rate === null ? 'muted' : streak.win_rate >= 50 ? 'good' : 'bad'}>{streak.win_rate === null ? '—' : `${String(Math.round(streak.win_rate))}%`}</strong>
        <span className={styles.sub}>{runText(streak)}</span>
      </span>
      <span className={styles.marks} role="img" aria-label={`Last ${String(streak.recent.length)} results`}>{streak.recent.map((r, i) => <i key={`${String(i)}${r}`} data-result={r} />)}</span>
    </div>
  )
}
