import { useState } from 'react'
import type { Statistics, Trade } from '@/contract/types'
import { percentWritten } from '@/shared/decimal'
import { NeedsApp } from '@/shared/NeedsApp'
import { EmptyState } from '../parts/EmptyState'
import { FilterBar } from '../parts/FilterBar'
import { LeftOut } from '../parts/LeftOut'
import { Newest } from '../parts/Newest'
import { unread } from '../logic/unread'
import type { Asked } from '@/shared/useAsked'
import { StatCard, type Tone } from '../parts/StatCard'
import { TradeTable } from '../parts/TradeTable'
import { ViewPills } from '../parts/ViewPills'
import { Waiting } from '../parts/Waiting'
import { asked, inView, NO_FILTERS, type ViewMode } from '../logic/filters'
import { amountSign, amountText, stateOf } from '../logic/tradeWords'
import { BOOK } from '../logic/words'
import { UNTIL_CHANGE } from '../news'
import { useBook, useDefinitions, useEngineDay, useFigures, useTradeEngines, useTradeList, type TradeEngines } from '../useTrades'
import styles from './TradeListTab.module.css'

const EMPTY: Readonly<Record<ViewMode, string>> = {
  all: 'No trades match. Check the date filter or try a different day.',
  executed: 'No trade has started trading for these filters.',
  active: 'No trade is working for these filters.',
  rejected: 'No trade was given up for these filters.',
}
const toneOf = (sign: number | null): Tone => (sign === null || sign === 0 ? 'none' : sign > 0 ? 'good' : 'bad')

/** What stands under a figure without a value: none to count, or not read. */
const none = (figures: Asked<Statistics>): string => unread(figures) ?? 'No completed trades'

function Today({ figures }: { readonly figures: Asked<Statistics> }) {
  const day = figures.data?.summary ?? null
  const net = day?.net ?? null
  const sub = day === null ? none(figures) : `${String(day.wins)}W · ${String(day.losses)}L · ${String(day.trades)} trades`
  return <StatCard compact label="Today P&L" tone={toneOf(amountSign(net))} value={amountText(net)} sub={sub} />
}

function Lifetime({ figures }: { readonly figures: Asked<Statistics> }) {
  const summary = figures.data?.summary ?? null
  if (summary === null) {
    return (
      <>
        <StatCard compact label="Win Rate" tone="info" value="—" sub={none(figures)} />
        <StatCard compact label="Avg Trade" tone="none" value="—" sub={none(figures)} />
      </>
    )
  }
  return (
    <>
      <StatCard compact label="Win Rate" tone="info" value={percentWritten(summary.win_pct, 0)} sub={`${String(summary.wins)} of ${String(summary.trades)} completed`} />
      <StatCard compact label="Avg Trade" tone={toneOf(amountSign(summary.expectancy))} value={amountText(summary.expectancy)} sub={`Best ${amountText(summary.best)} · Worst ${amountText(summary.worst)}`} />
    </>
  )
}

const inGroup = (rows: readonly Trade[], group: string): number => rows.filter((t) => stateOf(t).group === group).length

/** How many trades of the page the engine sent are in hand. */
function Loaded({ rows }: { readonly rows: readonly Trade[] | null }) {
  const sub = rows === null ? '' : `${String(inGroup(rows, 'completed'))} completed · ${String(inGroup(rows, 'active'))} active`
  return <StatCard compact label="Loaded" tone="info" value={rows === null ? '—' : String(rows.length)} sub={sub} />
}

function Views({ rows, mode, onChange }: { readonly rows: readonly Trade[]; readonly mode: ViewMode; readonly onChange: (next: ViewMode) => void }) {
  return (
    <ViewPills label="View" current={mode} onChange={onChange} pills={[
      { key: 'all', label: 'All', icon: '📊', count: rows.length },
      { key: 'executed', label: 'Executed', icon: '📋', count: inView(rows, 'executed').length },
      { key: 'active', label: 'Active', icon: '⚡', count: inView(rows, 'active').length },
      { key: 'rejected', label: 'Rejected', icon: '🚫', count: inView(rows, 'rejected').length, muted: true },
    ]} />
  )
}

function Listed({ shown, loaded, empty, onOpen }: { readonly shown: readonly Trade[]; readonly loaded: number; readonly empty: string; readonly onOpen: (id: string) => void }) {
  return (
    <>
      <div className={styles.panel}>
        {shown.length === 0 ? <EmptyState icon="📊" title="No trades found" text={empty} /> : <TradeTable trades={shown} onOpen={onOpen} />}
      </div>
      <p className={styles.footer}>{shown.length} shown · {loaded} loaded</p>
    </>
  )
}

const named = (book: keyof typeof BOOK | null): string => (book === null ? '—' : BOOK[book])

/** Figures are never asked for without a book: where the book cannot be read, they cannot either. */
const withBook = (figures: Asked<Statistics>, mode: Asked<unknown>): Asked<Statistics> =>
  (figures.data === null && figures.problem === null ? { ...figures, problem: mode.problem } : figures)

/** The figures of the book in force, and what stands in the way of them. */
function Heading({ engines, rows }: { readonly engines: TradeEngines; readonly rows: readonly Trade[] | null }) {
  const { book, asked: mode } = useBook(engines.trades)
  const today = useFigures(engines.statistics, book, 1)
  const all = useFigures(engines.statistics, book, null)
  return (
    <>
      <p className={styles.footer}>Figures of the book: {named(book)}</p>
      {book === null ? <Waiting asked={mode} everyMs={UNTIL_CHANGE} what="The book in force" /> : <Waiting asked={all} everyMs={UNTIL_CHANGE} what="The figures" />}
      <div className={styles.cards}>
        <Today figures={withBook(today, mode)} />
        <Lifetime figures={withBook(all, mode)} />
        <Loaded rows={rows} />
      </div>
      {all.data === null ? null : <LeftOut figures={all.data} />}
    </>
  )
}

function List({ engines, onOpen }: { readonly engines: TradeEngines; readonly onOpen: (id: string) => void }) {
  const [filters, setFilters] = useState(NO_FILTERS)
  const [mode, setMode] = useState<ViewMode>('all')
  const { day, asked: status } = useEngineDay(engines.trades)
  const list = useTradeList(engines.trades, day === null ? null : asked(filters, day))
  const { strategies, scanners } = useDefinitions(engines)
  const rows = list.data?.trades ?? []
  const shown = inView(rows, mode)
  return (
    <div>
      <Heading engines={engines} rows={list.data === null ? null : rows} />
      <div className={styles.pills}>
        <Views rows={rows} mode={mode} onChange={setMode} />
      </div>
      <FilterBar filters={filters} today={day ?? ''} strategies={strategies} scanners={scanners} onChange={setFilters} />
      <Waiting asked={day === null ? status : list} everyMs={UNTIL_CHANGE} what="The trade list" />
      {list.data === null ? null : <Listed shown={shown} loaded={rows.length} empty={EMPTY[mode]} onOpen={onOpen} />}
      <Newest of={list.data} rows={(all) => all.trades} />
    </div>
  )
}

/** Every trade, filterable. Records are never deleted from here: trades are financial history. */
export function TradeListTab({ onOpen }: { readonly onOpen: (id: string) => void }) {
  const engines = useTradeEngines()
  return engines === null ? <NeedsApp title="Trade List" /> : <List engines={engines} onOpen={onOpen} />
}
