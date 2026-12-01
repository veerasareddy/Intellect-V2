import { useState } from 'react'
import type { TradeRow } from '@/data/trades'
import { etDate, etDateBefore } from '@/shared/etTime'
import { useNow } from '@/shared/useNow'
import { computeStats, type Tally } from '../logic/stats'
import { groupOf, type TradeGroup } from '../logic/stages'
import { EmptyState } from '../parts/EmptyState'
import { EquityCurve } from '../parts/EquityCurve'
import { SearchForm } from '../parts/SearchForm'
import { StatCard, type Tone } from '../parts/StatCard'
import { StoryRow } from '../parts/StoryRow'
import { StreakBadge } from '../parts/StreakBadge'
import { Summary } from '../parts/Summary'
import { ViewPills } from '../parts/ViewPills'
import { WinRing } from '../parts/WinRing'
import type { MoneyFormat } from '../useMoney'
import styles from './StoryTab.module.css'
const WEEK_DAYS = 6
type StoryView = 'completed' | 'active' | 'rejected' | 'all'
const EMPTY_TEXT: Readonly<Record<StoryView, string>> = {
  completed: 'Completed trades appear here as they close.',
  active: 'No trade is working right now.',
  rejected: 'No signal was rejected before a trade started.',
  all: 'Nothing has been recorded yet.',
}
const inGroup = (trade: TradeRow, view: StoryView): boolean => view === 'all' || groupOf(trade) === (view satisfies TradeGroup)
const pnlTone = (value: number, count: number): Tone => (count === 0 ? 'none' : value > 0 ? 'good' : value < 0 ? 'bad' : 'none')
function record(t: Tally): string {
  const parts = [`${String(t.wins)}W`, `${String(t.losses)}L`]
  if (t.flat) parts.push(`${String(t.flat)} flat`)
  parts.push(`${String(t.trades)} ${t.trades === 1 ? 'trade' : 'trades'}`)
  return parts.join(' · ')
}
interface StoryTabProps {
  readonly trades: readonly TradeRow[]
  readonly money: MoneyFormat
  readonly onOpen: (id: string) => void
  readonly onSearch: (text: string) => void
  readonly searchError: string | null
}
/** The landing tab: how the session is going, and every trade, ready to open. */
export function StoryTab({ trades, money, onOpen, onSearch, searchError }: StoryTabProps) {
  const [view, setView] = useState<StoryView>('completed')
  const nowMs = useNow(60_000).getTime()
  const stats = computeStats(trades, etDate(nowMs), etDateBefore(nowMs, WEEK_DAYS))
  const symbols = trades.map((t) => t.underlying_symbol)
  const count = (v: StoryView): number => trades.filter((t) => inGroup(t, v)).length
  const rows = trades.filter((t) => inGroup(t, view))
  const equityEnd = stats.equity[stats.equity.length - 1]
  const best = money(stats.best, symbols, { sign: true })
  const worst = money(stats.worst, symbols, { sign: true })
  return (
    <div>
      <SearchForm onSearch={onSearch} error={searchError} />
      <div className={styles.cards}>
        <StatCard label="Today P&L" icon="💰" value={money(stats.today.pnl, symbols, { sign: true })} sub={record(stats.today)} tone={pnlTone(stats.today.pnl, stats.today.trades)} />
        <StatCard label="7-Day P&L" icon="📈" value={money(stats.week.pnl, symbols, { sign: true })} sub={record(stats.week)} tone={pnlTone(stats.week.pnl, stats.week.trades)} />
        <WinRing rate={stats.winRate} trades={stats.all.trades} />
        <StatCard label="Avg Trade" icon="⚡" value={money(stats.avgPnl, symbols, { sign: true })} sub={stats.all.trades ? `Best ${best} · Worst ${worst}` : 'No completed trades'} tone={stats.avgPnl === null ? 'none' : pnlTone(stats.avgPnl, 1)} />
      </div>
      <div className={styles.curveRow}>
        <section className={styles.curve}>
          <header className={styles.curveHead}>
            <h2 className={styles.curveTitle}>Equity curve ({stats.all.trades} completed {stats.all.trades === 1 ? 'trade' : 'trades'})</h2>
            {equityEnd === undefined ? null : <span className={styles.curveEnd} data-tone={equityEnd >= 0 ? 'good' : 'bad'}>{money(equityEnd, symbols, { sign: true })}</span>}
          </header>
          <EquityCurve points={stats.equity} />
        </section>
        <StreakBadge streak={stats.streak} />
      </div>
      <section className={styles.panel}>
        <header className={styles.panelHead}>
          <ViewPills label="Trades" current={view} onChange={setView} pills={[
            { key: 'completed', label: 'Completed', count: count('completed') },
            { key: 'active', label: 'Active', count: count('active') },
            { key: 'rejected', label: 'Rejected', count: count('rejected'), muted: true },
            { key: 'all', label: 'All', count: count('all') },
          ]} />
          <span className={styles.hint}>Click any trade for full story →</span>
        </header>
        {view === 'completed' && stats.all.trades > 0 ? <Summary stats={stats} money={money} symbols={symbols} /> : null}
        {rows.length === 0 ? <EmptyState icon="📭" title="No trades here" text={EMPTY_TEXT[view]} /> : (
          <div className={styles.table}>
            <div className={styles.head} aria-hidden="true"><span>Trade</span><span>Entry</span><span>Exit</span><span>Return</span><span>{view === 'completed' ? 'P&L' : 'Result'}</span></div>
            {rows.map((trade) => <StoryRow key={trade.trade_id} trade={trade} money={money} onOpen={onOpen} />)}
          </div>
        )}
      </section>
    </div>
  )
}
