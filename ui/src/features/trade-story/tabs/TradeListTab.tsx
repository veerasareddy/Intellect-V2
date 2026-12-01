import { useState } from 'react'
import type { TradeRow } from '@/data/trades'
import { etDate, etDateBefore } from '@/shared/etTime'
import { useNow } from '@/shared/useNow'
import { applyFilters, emptyFilters, inView, type ViewMode } from '../logic/filters'
import { groupOf } from '../logic/stages'
import { computeStats } from '../logic/stats'
import { EmptyState } from '../parts/EmptyState'
import { FilterBar } from '../parts/FilterBar'
import { StatCard } from '../parts/StatCard'
import { TradeTable } from '../parts/TradeTable'
import { ViewPills } from '../parts/ViewPills'
import type { MoneyFormat } from '../useMoney'
import styles from './TradeListTab.module.css'
const WEEK_DAYS = 6
const EMPTY: Readonly<Record<ViewMode, string>> = {
  all: 'No trades match. Check the date filter or try a different day.',
  executed: 'No trade has started trading for these filters.',
  active: 'No trade is working for these filters.',
  rejected: 'No signal was rejected for these filters.',
}
interface TradeListTabProps { readonly trades: readonly TradeRow[]; readonly money: MoneyFormat; readonly onOpen: (id: string) => void }
/** Every trade, filterable. Records are never deleted from here: trades are financial history. */
export function TradeListTab({ trades, money, onOpen }: TradeListTabProps) {
  const nowMs = useNow(60_000).getTime()
  const today = etDate(nowMs)
  const [filters, setFilters] = useState(() => emptyFilters(today))
  const [mode, setMode] = useState<ViewMode>('all')
  const stats = computeStats(trades, today, etDateBefore(nowMs, WEEK_DAYS))
  const symbols = trades.map((t) => t.underlying_symbol)
  const filtered = applyFilters(trades, filters)
  const shown = inView(filtered, mode)
  const active = trades.filter((t) => groupOf(t) === 'active').length
  return (
    <div>
      <div className={styles.cards}>
        <StatCard compact label="Today P&L" tone={stats.today.trades === 0 ? 'none' : stats.today.pnl >= 0 ? 'good' : 'bad'} value={money(stats.today.pnl, symbols, { sign: true })} sub={`${String(stats.today.wins)}W · ${String(stats.today.losses)}L · ${String(stats.today.trades)} trades`} />
        <StatCard compact label="Win Rate" tone={stats.winRate === null ? 'none' : stats.winRate >= 50 ? 'good' : 'bad'} value={stats.winRate === null ? '—' : `${stats.winRate.toFixed(0)}%`} sub={`${String(stats.all.wins)} of ${String(stats.all.trades)} completed`} />
        <StatCard compact label="Avg Trade" tone={stats.avgPnl === null ? 'none' : stats.avgPnl >= 0 ? 'good' : 'bad'} value={money(stats.avgPnl, symbols, { sign: true })} sub={stats.all.trades ? `Best ${money(stats.best, symbols, { sign: true })} · Worst ${money(stats.worst, symbols, { sign: true })}` : 'No completed trades'} />
        <StatCard compact label="Loaded" tone="info" value={String(trades.length)} sub={`${String(stats.all.trades)} completed · ${String(active)} active`} />
      </div>
      <div className={styles.pills}>
        <ViewPills label="View" current={mode} onChange={setMode} pills={[
          { key: 'all', label: 'All', icon: '📊', count: filtered.length },
          { key: 'executed', label: 'Executed', icon: '📋', count: inView(filtered, 'executed').length },
          { key: 'active', label: 'Active', icon: '⚡', count: inView(filtered, 'active').length },
          { key: 'rejected', label: 'Rejected', icon: '🚫', count: inView(filtered, 'rejected').length, muted: true },
        ]} />
      </div>
      <FilterBar filters={filters} today={today} onChange={setFilters} onClear={() => { setFilters(emptyFilters(today)) }} />
      <div className={styles.panel}>
        {shown.length === 0 ? <EmptyState icon="📊" title="No trades found" text={EMPTY[mode]} /> : <TradeTable trades={shown} money={money} onOpen={onOpen} />}
      </div>
      <p className={styles.footer}>{shown.length} shown · {trades.length} loaded{filters.date ? ` for ${filters.date}` : ''}</p>
    </div>
  )
}
