import type { Portfolio } from '@/data/portfolio'
import { GrowthChart } from '@/shared/GrowthChart'
import { formatMoney } from '@/shared/money'
import { pnlTone } from '@/shared/tone'
import { useCssVar } from '@/shared/useCssVar'
import { barShares, profitFactorText, winRateText } from '../logic/statsText'
import styles from './StatsPanel.module.css'
function Segment({ kind, share, text }: { kind: 'win' | 'flat' | 'loss'; share: number; text: string }) {
  const ref = useCssVar<HTMLDivElement>('--share', `${String(share)}%`)
  return <div ref={ref} className={styles.segment} data-kind={kind}>{share > 15 ? text : ''}</div>
}
/** The growth curve and the statistics, computed by the engine and only shown here. */
export function StatsPanel({ portfolio }: { portfolio: Portfolio }) {
  const { stats, growth } = portfolio
  const money = (n: number | null, sign = false): string => (n === null ? '—' : formatMoney(n, growth.currency, { sign }))
  const rows: readonly { label: string; value: string; tone: string }[] = [
    { label: 'Win Rate', value: winRateText(stats), tone: stats.win_rate === null ? 'none' : stats.win_rate >= 50 ? 'good' : 'bad' },
    { label: 'Profit Factor', value: profitFactorText(stats), tone: stats.profit_factor === null ? 'none' : stats.profit_factor >= 1 ? 'good' : 'bad' },
    { label: 'Wins / Losses', value: `${String(stats.wins)} / ${String(stats.losses)}${stats.flat ? ` (+${String(stats.flat)} flat)` : ''}`, tone: 'none' },
    { label: 'Avg Winner', value: money(stats.avg_win, true), tone: 'good' },
    { label: 'Avg Loser', value: money(stats.avg_loss, true), tone: 'bad' },
    { label: 'Total P/L', value: money(stats.total_pnl, true), tone: pnlTone(stats.total_pnl) },
  ]
  const share = barShares(stats)
  return (
    <aside className={styles.panel} aria-label="Account growth and trade statistics">
      <GrowthChart title="ACCOUNT GROWTH" seed={growth.seed} currency={growth.currency} balances={growth.points.map((p) => p.value)} />
      <section>
        <h3 className={styles.title}>TRADE STATS</h3>
        <dl className={styles.list}>
          {rows.map((r) => <div key={r.label} className={styles.row}><dt>{r.label}</dt><dd data-tone={r.tone}>{r.value}</dd></div>)}
        </dl>
      </section>
      <div className={styles.bar} role="img" aria-label={`${String(stats.wins)} wins, ${String(stats.flat)} flat, ${String(stats.losses)} losses`}>
        <Segment kind="win" share={share.win} text={`${String(stats.wins)}W`} />
        <Segment kind="flat" share={share.flat} text={`${String(stats.flat)} flat`} />
        <Segment kind="loss" share={share.loss} text={`${String(stats.losses)}L`} />
      </div>
    </aside>
  )
}
