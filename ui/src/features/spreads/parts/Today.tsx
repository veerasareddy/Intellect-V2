import type { Spreads } from '@/data/spreads'
import { pnlTone } from '@/shared/tone'
import { signed } from '../logic/format'
import { sessionLeft } from '../logic/session'
import { Streak } from './Streak'
import styles from './Today.module.css'
const toneOf = (n: number): 'good' | 'bad' | 'muted' => { const t = pnlTone(n); return t === 'good' ? 'good' : t === 'bad' ? 'bad' : 'muted' }
/** The day on one row: how long the session has left, what the book made today (open and closed added up), and the run of recent results. */
export function Today({ s }: { s: Spreads }) {
  const k = s.kpis
  const cur = k.currency
  const left = k.session_seconds_left
  return (
    <div className={styles.today} role="group" aria-label="Today">
      <div className={styles.item}>
        <span className={styles.label}>Session</span>
        <span className={styles.line}><strong className={styles.value} data-tone={left > 0 ? 'gold' : 'muted'}>{sessionLeft(left)}</strong><span className={styles.sub}>{left > 0 ? 'to the close' : 'market closed'}</span></span>
      </div>
      <div className={styles.item}>
        <span className={styles.label}>Total today</span>
        <span className={styles.line}>
          <strong className={styles.value} data-tone={cur === null ? 'muted' : toneOf(k.total_today)}>{cur === null ? '—' : signed(k.total_today, cur)}</strong>
          <span className={styles.sub}>{cur === null ? 'open + closed' : `open ${signed(k.unrealized, cur)} · closed ${signed(k.closed_today_pnl, cur)}`}</span>
        </span>
      </div>
      <Streak streak={s.streak} />
    </div>
  )
}
