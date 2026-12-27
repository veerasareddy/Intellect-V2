import type { Statistics, Trade } from '@/contract/types'
import { percentWritten } from '@/shared/decimal'
import { NeedsApp } from '@/shared/NeedsApp'
import { EmptyState } from '../parts/EmptyState'
import { FilterBar } from '../parts/FilterBar'
import { LeftOut } from '../parts/LeftOut'
import { Newest } from '../parts/Newest'
import { oldAmong, unread } from '../logic/unread'
import type { Asked } from '@/shared/useAsked'
import { StatCard, type Tone } from '../parts/StatCard'
import { TradeTable } from '../parts/TradeTable'
import { ViewPills } from '../parts/ViewPills'
import { Waiting } from '../parts/Waiting'
import { asked, inView, type ViewMode } from '../logic/filters'
import { useListView, type ListView } from '../logic/listView'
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
  const sub = day === null ? none(figures) : `${String(day.wins)}W · ${String(day.losses)}L · ${String(day.trades)} ${day.trades === 1 ? 'trade' : 'trades'}`
  return <StatCard compact label="Today P&L" tone={toneOf(amountSign(net))} value={amountText(net)} sub={sub} />
}

/** Half of the trades or more won, or fewer. The share is the engine's; only its colour is chosen here. */
const winTone = (share: string | null): Tone => (share === null ? 'none' : Number(share) >= 0.5 ? 'good' : 'bad')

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
      <StatCard compact label="Win Rate" tone={winTone(summary.win_pct)} value={percentWritten(summary.win_pct, 0)} sub={`${String(summary.wins)} of ${String(summary.trades)} completed`} />
      <StatCard compact label="Avg Trade" tone={toneOf(amountSign(summary.expectancy))} value={amountText(summary.expectancy)} sub={`Best ${amountText(summary.best)} · Worst ${amountText(summary.worst)}`} />
    </>
  )
}

const inGroup = (rows: readonly Trade[], group: string): number => rows.filter((t) => stateOf(t).group === group && t.receipt?.status !== 'VOID').length

/** How many trades of the page the engine sent are in hand. */
function Loaded({ rows }: { readonly rows: readonly Trade[] | null }) {
  const sub = rows === null ? '' : `${String(inGroup(rows, 'completed'))} completed · ${String(inGroup(rows, 'active'))} active`
  return <StatCard compact label="Loaded" tone="info" value={rows === null ? '—' : String(rows.length)} sub={sub} />
}

function Views({ rows, mode, onChange }: { readonly rows: readonly Trade[] | null; readonly mode: ViewMode; readonly onChange: (next: ViewMode) => void }) {
  const count = (of: ViewMode): number | null => (rows === null ? null : inView(rows, of).length)
  return (
    <ViewPills label="View" current={mode} onChange={onChange} pills={[
      { key: 'all', label: 'All', icon: '📊', count: count('all') },
      { key: 'executed', label: 'Executed', icon: '📋', count: count('executed') },
      { key: 'active', label: 'Active', icon: '⚡', count: count('active') },
      { key: 'rejected', label: 'Rejected', icon: '🚫', count: count('rejected'), muted: true },
    ]} />
  )
}

function Listed({ shown, loaded, view, onOpen }: { readonly shown: readonly Trade[]; readonly loaded: number; readonly view: ListView; readonly onOpen: (id: string) => void }) {
  const open = (id: string): void => {
    view.opened.current = id
    onOpen(id)
  }
  return (
    <>
      <div className={styles.panel}>
        {shown.length === 0 ? <EmptyState icon="📊" title="No trades found" text={EMPTY[view.mode]} /> : <TradeTable trades={shown} onOpen={open} wanted={view.opened} />}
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
      {book === null ? <Waiting asked={mode} everyMs={UNTIL_CHANGE} what="The book in force" /> : <Waiting asked={oldAmong(all, [mode, today])} everyMs={UNTIL_CHANGE} what="The figures" />}
      <div className={styles.cards}>
        <Today figures={withBook(today, mode)} />
        <Lifetime figures={withBook(all, mode)} />
        <Loaded rows={rows} />
      </div>
      {all.data === null ? null : <LeftOut figures={all.data} />}
    </>
  )
}

function List({ engines, view, onOpen }: { readonly engines: TradeEngines; readonly view: ListView; readonly onOpen: (id: string) => void }) {
  const { filters, setFilters, mode, setMode } = view
  const { day, asked: status } = useEngineDay(engines.trades)
  const list = useTradeList(engines.trades, day === null ? null : asked(filters, day))
  const { strategies, scanners } = useDefinitions(engines)
  const rows = list.data?.trades ?? []
  const shown = inView(rows, mode)
  return (
    <div>
      <Heading engines={engines} rows={list.data === null ? null : rows} />
      <div className={styles.pills}>
        <Views rows={list.data === null ? null : rows} mode={mode} onChange={setMode} />
      </div>
      <FilterBar filters={filters} today={day ?? ''} strategies={strategies} scanners={scanners} onChange={setFilters} />
      <Waiting asked={day === null ? status : list} everyMs={UNTIL_CHANGE} what="The trade list" />
      {list.data === null ? null : <Listed shown={shown} loaded={rows.length} view={view} onOpen={onOpen} />}
      <Newest of={list.data} rows={(all) => all.trades} />
    </div>
  )
}

/** Every trade, filterable. Records are never deleted from here: trades are financial history. */
export function TradeListTab({ onOpen, view }: { readonly onOpen: (id: string) => void; readonly view?: ListView }) {
  const own = useListView()
  const engines = useTradeEngines()
  return engines === null ? <NeedsApp title="Trade List" /> : <List engines={engines} view={view ?? own} onOpen={onOpen} />
}
