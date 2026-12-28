import type { StatsSummary } from '@/contract/types'
import { formatHold } from '@/shared/duration'
import { amountSign, amountText, fallText, profitText, winText } from '@/shared/figures'
import { MetricTile } from '@/shared/MetricTile'
import { isThin } from '../logic/format'
import styles from './KpiStrip.module.css'

type Tone = 'neutral' | 'gold' | 'good' | 'bad' | 'muted'
const toneOf = (sign: number | null): Tone => (sign === null ? 'muted' : sign > 0 ? 'good' : sign < 0 ? 'bad' : 'neutral')

function Drawdown({ summary }: { summary: StatsSummary }) {
  const fell = amountSign(summary.max_drawdown) !== 0
  const sub = amountSign(summary.from_peak) === 0 ? 'at its peak' : `${amountText(summary.from_peak, false)} below peak`
  return <MetricTile value={fallText(summary.max_drawdown)} label="Max drawdown" tone={fell ? 'bad' : 'muted'} sub={sub} />
}

const LABELS = ['Net P&L', 'Win rate', 'Profit factor', 'Expectancy', 'Average hold', 'Max drawdown'] as const

function Tiles({ summary: s }: { summary: StatsSummary }) {
  const thin = isThin(s.trades) ? ' · few trades' : ''
  return (
    <>
      <MetricTile value={amountText(s.net)} label="Net P&L" tone={toneOf(amountSign(s.net))} sub={`${String(s.trades)} ${s.trades === 1 ? 'trade' : 'trades'}`} />
      <MetricTile value={winText(s.win_pct)} label="Win rate" tone="neutral" sub={`${String(s.wins)} W · ${String(s.losses)} L · ${String(s.flat)} flat${thin}`} />
      <MetricTile value={profitText(s)} label="Profit factor" tone="gold" sub="wins ÷ losses" />
      <MetricTile value={amountText(s.expectancy)} label="Expectancy" tone={toneOf(amountSign(s.expectancy))} sub="average net per trade" />
      <MetricTile value={formatHold(s.avg_hold_s)} label="Average hold" tone="neutral" />
      <Drawdown summary={s} />
    </>
  )
}

/** Six numbers that answer "how is it going": net result, win rate, profit factor, expectancy, average hold and the deepest fall. */
export function KpiStrip({ summary }: { summary: StatsSummary | null }) {
  return (
    <section aria-label="Headline statistics" className={styles.strip}>
      {summary === null
        ? LABELS.map((label) => <MetricTile key={label} value="—" label={label} tone="muted" sub={label === 'Net P&L' ? '0 trades' : undefined} />)
        : <Tiles summary={summary} />}
    </section>
  )
}
