import type { SpreadStats } from '@/data/spreads'
import { PnlPill } from '@/shared/PnlPill'
import { closeReason, percent, signed } from '../logic/format'
import styles from './Table.module.css'
import local from './StatsTables.module.css'
const note = (s: SpreadStats, currency: string | null): string => {
  const left = [s.dry_run_left_out > 0 ? `${String(s.dry_run_left_out)} dry-run ${s.dry_run_left_out === 1 ? 'spread' : 'spreads'}` : '', s.provisional_left_out > 0 ? `${String(s.provisional_left_out)} with a provisional receipt` : ''].filter((t) => t !== '')
  return `Counted: ${String(s.counted)} closed ${s.counted === 1 ? 'spread' : 'spreads'}${left.length > 0 ? `. Left out: ${left.join(' and ')}` : ''}. ${currency === null ? 'The spreads are in more than one currency, so no result is added up.' : 'Results are net of fees.'}`
}
/** Spread statistics (28 §5): per structure, and how spreads closed. Dry runs and provisional receipts are named and left out. */
export function StatsTables({ stats, currency }: { stats: SpreadStats; currency: string | null }) {
  if (stats.counted === 0) return <p className={styles.empty}><strong>No statistics yet</strong>{note(stats, currency)}</p>
  return (
    <div className={local.stack}>
      <div className={styles.wrap}>
        <table className={styles.table}>
          <thead><tr><th scope="col">Structure</th><th scope="col" data-num="true">Trades</th><th scope="col" data-num="true">Win rate</th><th scope="col" data-num="true">Avg credit kept</th><th scope="col" data-num="true">Breaches</th><th scope="col" data-num="true">Net result</th></tr></thead>
          <tbody>
            {stats.by_structure.map((r) => (
              <tr key={r.structure}>
                <td>{r.label}</td><td data-num="true">{r.trades}</td><td data-num="true">{percent(r.win_rate)}</td><td data-num="true">{percent(r.avg_credit_kept_pct)}</td><td data-num="true">{r.breaches}</td>
                <td data-num="true">{currency === null ? '—' : <PnlPill pnl={r.net} text={signed(r.net, currency)} />}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className={styles.wrap}>
        <table className={styles.table}>
          <thead><tr><th scope="col">How they closed</th><th scope="col" data-num="true">Spreads</th><th scope="col" data-num="true">Share</th><th scope="col" data-num="true">Average result</th></tr></thead>
          <tbody>
            {stats.exits.map((e) => (
              <tr key={e.reason}><td>{closeReason(e.reason)}</td><td data-num="true">{e.count}</td><td data-num="true">{percent(e.share)}</td><td data-num="true">{e.avg_net === null || currency === null ? '—' : <PnlPill pnl={e.avg_net} text={signed(e.avg_net, currency)} />}</td></tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className={local.note}>{note(stats, currency)}</p>
    </div>
  )
}
