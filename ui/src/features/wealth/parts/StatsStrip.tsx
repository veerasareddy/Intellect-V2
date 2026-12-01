import type { Wealth } from '@/data/wealth'
import { money } from '../logic/format'
import styles from './StatsStrip.module.css'
/** Six standing figures along the foot of the page. */
export function StatsStrip({ w }: { w: Wealth }) {
  const row = w.ladder.find((r) => r.state === 'current')
  const c = w.currency
  const cells: readonly (readonly [string, string])[] = [
    [`S${String(w.stage)}`, 'Stage'], [w.progress.ladder, 'Ladder'], [`${String(w.summary.stages_done)}/${String(w.summary.stages)}`, 'Done'],
    [money(row?.withdraw ?? null, c, { whole: true }), 'Planned withdrawal'], [money(row?.cum_withdraw ?? null, c, { whole: true }), 'Planned cum W/D'], [money(w.capital.book, c), 'Book capital'],
  ]
  return (
    <section className={styles.strip} aria-label="Standing figures">
      {cells.map(([value, label]) => <div key={label} className={styles.cell}><strong>{value}</strong><span>{label}</span></div>)}
    </section>
  )
}
