import type { Growth, Statistics, StatsRequest } from '@/contract/types'
import { GrowthChart } from '@/shared/GrowthChart'
import { amountSign, amountText, profitText, toneOfSign, winText } from '@/shared/figures'
import { useCssVar } from '@/shared/useCssVar'
import { BOOK } from '../logic/tradeWords'
import styles from './StatsPanel.module.css'

function Segment({ kind, share, text }: { kind: 'win' | 'flat' | 'loss'; share: number; text: string }) {
  const ref = useCssVar<HTMLDivElement>('--share', `${String(share)}%`)
  return <div ref={ref} className={styles.segment} data-kind={kind}>{share > 15 ? text : ''}</div>
}

/** The share of one result as the engine sent it, as a width in percent. */
const shareOf = (stats: Statistics, of: 'WIN' | 'LOSS' | 'FLAT'): number => Number(stats.results.find((r) => r.of === of)?.share_pct ?? 0) * 100

function rows(stats: Statistics): readonly { label: string; value: string; tone: string }[] {
  const s = stats.summary
  const none = { value: '—', tone: 'none' }
  if (s === null) return ['Win Rate', 'Profit Factor', 'Wins / Losses', 'Avg Winner', 'Avg Loser', 'Total P/L'].map((label) => ({ label, ...none }))
  return [
    { label: 'Win Rate', value: winText(s.win_pct), tone: Number(s.win_pct) >= 0.5 ? 'good' : 'bad' },
    { label: 'Profit Factor', value: profitText(s), tone: s.profit_factor === null ? 'none' : Number(s.profit_factor) >= 1 ? 'good' : 'bad' },
    { label: 'Wins / Losses', value: `${String(s.wins)} / ${String(s.losses)}${s.flat ? ` (+${String(s.flat)} flat)` : ''}`, tone: 'none' },
    { label: 'Avg Winner', value: amountText(s.avg_win), tone: toneOfSign(amountSign(s.avg_win)) },
    { label: 'Avg Loser', value: amountText(s.avg_loss), tone: toneOfSign(amountSign(s.avg_loss)) },
    { label: 'Total P/L', value: amountText(s.net), tone: toneOfSign(amountSign(s.net)) },
  ]
}

function Curves({ growth, problem, book }: { growth: Growth | null; problem: string | null; book: StatsRequest['book'] | null }) {
  const curves = growth?.curves ?? []
  return (
    <>
      {growth === null && problem !== null ? <p className={styles.note}>The curve could not be loaded. {problem}</p> : null}
      {growth === null || curves.length > 0 ? null : <p className={styles.note}>No trade has closed in a broker account yet, so there is no curve.</p>}
      {curves.map((c) => (
        <GrowthChart key={`${c.account}:${c.currency}`} title={`TRADE RESULTS · ${c.account}`} seed={0} currency={c.currency} balances={c.points.map((p) => Number(p.total))} />
      ))}
      <p className={styles.note}>The running result of the closed trades of each account. It is not what the account is worth.{book === 'DRY' ? ' Dry-run trades are simulated and are not in it.' : ''}</p>
    </>
  )
}

function Figures({ stats }: { stats: Statistics }) {
  const { summary } = stats
  return (
    <>
      <dl className={styles.list}>
        {rows(stats).map((r) => <div key={r.label} className={styles.row}><dt>{r.label}</dt><dd data-tone={r.tone}>{r.value}</dd></div>)}
      </dl>
      <p className={styles.note}>{summary === null ? 'No counted trades yet.' : `${String(summary.trades)} counted ${summary.trades === 1 ? 'trade' : 'trades'}.`}
        {stats.provisional > 0 ? ` ${String(stats.provisional)} with a provisional receipt: not in these figures.` : ''}
        {stats.other_currency > 0 ? ` ${String(stats.other_currency)} in another currency: not in these figures.` : ''}</p>
    </>
  )
}

interface PanelProps {
  readonly stats: Statistics | null
  readonly statsProblem: string | null
  readonly growth: Growth | null
  readonly growthProblem: string | null
  readonly book: StatsRequest['book'] | null
}

/** The curve of results and the statistics of the book in force, worked out by the engine and only shown here. */
export function StatsPanel({ stats, statsProblem, growth, growthProblem, book }: PanelProps) {
  const summary = stats?.summary ?? null
  return (
    <aside className={styles.panel} aria-label="Trade results and statistics">
      <Curves growth={growth} problem={growthProblem} book={book} />
      <section>
        <h3 className={styles.title}>TRADE STATS · {book === null ? '—' : BOOK[book]} book</h3>
        {stats !== null ? <Figures stats={stats} /> : <p className={styles.note}>{statsProblem === null ? 'Loading the statistics…' : `The statistics could not be loaded. ${statsProblem}`}</p>}
      </section>
      {stats === null || summary === null ? null : (
        <div className={styles.bar} role="img" aria-label={`${String(summary.wins)} wins, ${String(summary.flat)} flat, ${String(summary.losses)} losses`}>
          <Segment kind="win" share={shareOf(stats, 'WIN')} text={`${String(summary.wins)}W`} />
          <Segment kind="flat" share={shareOf(stats, 'FLAT')} text={`${String(summary.flat)} flat`} />
          <Segment kind="loss" share={shareOf(stats, 'LOSS')} text={`${String(summary.losses)}L`} />
        </div>
      )}
    </aside>
  )
}
