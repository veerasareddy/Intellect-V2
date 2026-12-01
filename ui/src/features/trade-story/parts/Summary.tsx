import type { Stats } from '../logic/stats'
import type { MoneyFormat } from '../useMoney'
import styles from './Summary.module.css'
function Cell({ label, value, tone }: { label: string; value: string; tone?: 'good' | 'bad' | undefined }) {
  return <div className={styles.cell}><div className={styles.label}>{label}</div><div className={styles.value} data-tone={tone}>{value}</div></div>
}
/** Totals for the completed trades in view. */
export function Summary({ stats, money, symbols }: { stats: Stats; money: MoneyFormat; symbols: readonly string[] }) {
  const { all } = stats
  return (
    <div className={styles.strip}>
      <Cell label="Total" value={String(all.trades)} />
      <Cell label="Wins" value={String(all.wins)} tone="good" />
      {all.flat ? <Cell label="Flat" value={String(all.flat)} /> : null}
      <Cell label="Losses" value={String(all.losses)} tone={all.losses ? 'bad' : undefined} />
      <Cell label="Net P&L" value={money(all.pnl, symbols, { sign: true })} tone={all.pnl > 0 ? 'good' : all.pnl < 0 ? 'bad' : undefined} />
      <Cell label="Win rate" value={stats.winRate === null ? '—' : `${stats.winRate.toFixed(0)}%`} tone={stats.winRate !== null && stats.winRate >= 50 ? 'good' : undefined} />
    </div>
  )
}
