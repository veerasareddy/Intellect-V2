import type { Analytics } from '@/data/analytics'
import { formatHold } from '@/shared/duration'
import { MetricTile } from '@/shared/MetricTile'
import { pnlTone } from '@/shared/tone'
import { isThin, money, percent, profitFactor } from '../logic/format'
import styles from './KpiStrip.module.css'
type Tone = 'neutral' | 'gold' | 'good' | 'bad' | 'muted'
const TONE = { good: 'good', bad: 'bad', flat: 'neutral', none: 'muted' } as const
const toneOf = (v: number | null): Tone => TONE[pnlTone(v)]
function Drawdown({ data }: { data: Analytics }) {
  const s = data.summary
  const none = s.trades === 0
  const sub = none ? undefined : s.from_peak === 0 ? 'at its peak' : `${money(s.from_peak, data.currency)} below peak`
  return <MetricTile value={none ? '—' : money(-s.max_drawdown, data.currency)} label="Max drawdown" tone={none || s.max_drawdown === 0 ? 'muted' : 'bad'} sub={sub} />
}
/** Six numbers that answer "how is it going": net result, win rate, profit factor, expectancy, average hold and the deepest fall. */
export function KpiStrip({ data }: { data: Analytics }) {
  const s = data.summary
  const c = data.currency
  const none = s.trades === 0
  const thin = isThin(s.trades) && !none ? ' · few trades' : ''
  return (
    <section aria-label="Headline statistics" className={styles.strip}>
      <MetricTile value={none ? '—' : money(s.net, c, { sign: true })} label="Net P&L" tone={none ? 'muted' : toneOf(s.net)} sub={`${String(s.trades)} ${s.trades === 1 ? 'trade' : 'trades'}`} />
      <MetricTile value={percent(s.win_rate)} label="Win rate" tone={none ? 'muted' : 'neutral'} sub={`${String(s.wins)} W · ${String(s.losses)} L · ${String(s.flat)} flat${thin}`} />
      <MetricTile value={profitFactor(s.profit_factor, s.trades)} label="Profit factor" tone={none ? 'muted' : 'gold'} sub="wins ÷ losses" />
      <MetricTile value={money(s.expectancy, c, { sign: true })} label="Expectancy" tone={toneOf(s.expectancy)} sub="average net per trade" />
      <MetricTile value={s.avg_hold_s === null ? '—' : formatHold(s.avg_hold_s)} label="Average hold" tone="neutral" />
      <Drawdown data={data} />
    </section>
  )
}
