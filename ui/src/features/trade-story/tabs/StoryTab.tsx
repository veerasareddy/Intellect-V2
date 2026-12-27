import { useEffect, useRef, useState } from 'react'
import type { Statistics } from '@/contract/types'
import { percentWritten } from '@/shared/decimal'
import { NeedsApp } from '@/shared/NeedsApp'
import type { Asked } from '@/shared/useAsked'
import { EquityCurve } from '../parts/EquityCurve'
import { LeftOut } from '../parts/LeftOut'
import { SearchForm } from '../parts/SearchForm'
import { StatCard, type Tone } from '../parts/StatCard'
import { Summary } from '../parts/Summary'
import { Waiting } from '../parts/Waiting'
import { WinRing } from '../parts/WinRing'
import { findTrade } from '../logic/search'
import { oldAmong, unread } from '../logic/unread'
import { amountSign, amountText } from '../logic/tradeWords'
import { BOOK } from '../logic/words'
import { UNTIL_CHANGE } from '../news'
import { useBook, useFigures, useTradeEngines, type TradeEngines } from '../useTrades'
import styles from './StoryTab.module.css'

const WEEK_DAYS = 7
type Summed = Statistics['summary']

const toneOf = (sign: number | null): Tone => (sign === null || sign === 0 ? 'none' : sign > 0 ? 'good' : 'bad')

function record(asked: Asked<Statistics>): string {
  const s = asked.data?.summary ?? null
  if (s === null) return unread(asked) ?? 'No completed trades'
  const flat = s.flat ? [`${String(s.flat)} flat`] : []
  return [`${String(s.wins)}W`, `${String(s.losses)}L`, ...flat, `${String(s.trades)} ${s.trades === 1 ? 'trade' : 'trades'}`].join(' · ')
}

function Result({ label, icon, asked }: { readonly label: string; readonly icon: string; readonly asked: Asked<Statistics> }) {
  const net = asked.data?.summary?.net ?? null
  return <StatCard label={label} icon={icon} value={amountText(net)} sub={record(asked)} tone={toneOf(amountSign(net))} />
}

function Curve({ figures }: { readonly figures: Statistics }) {
  const { summary, curve } = figures
  const sign = amountSign(summary?.net ?? null)
  return (
    <section className={styles.curve}>
      <header className={styles.curveHead}>
        <h2 className={styles.curveTitle}>Equity curve{summary === null ? '' : ` (${String(summary.trades)} completed ${summary.trades === 1 ? 'trade' : 'trades'})`}</h2>
        {summary === null ? null : <span className={styles.curveEnd} data-tone={sign !== null && sign >= 0 ? 'good' : 'bad'}>{amountText(summary.net)}</span>}
      </header>
      <EquityCurve points={curve.map((p) => Number(p.total))} />
    </section>
  )
}

function Average({ summary }: { readonly summary: Summed }) {
  const value = summary?.expectancy ?? null
  const sub = summary === null ? 'No completed trades' : `Best ${amountText(summary.best)} · Worst ${amountText(summary.worst)}`
  return <StatCard label="Avg Trade" icon="⚡" value={amountText(value)} sub={sub} tone={toneOf(amountSign(value))} />
}

interface Spans { readonly today: Asked<Statistics>; readonly week: Asked<Statistics>; readonly all: Statistics }

function Sheet({ today, week, all }: Spans) {
  const { summary } = all
  return (
    <>
      <div className={styles.cards}>
        <Result label="Today P&L" icon="💰" asked={today} />
        <Result label="7-Day P&L" icon="📈" asked={week} />
        <WinRing share={summary?.win_pct ?? null} trades={summary?.trades ?? 0} />
        <Average summary={summary} />
      </div>
      <div className={styles.curveRow}><Curve figures={all} /></div>
      {summary === null ? null : <section className={styles.panel}><Summary summary={summary} winRate={percentWritten(summary.win_pct, 0)} /></section>}
      <LeftOut figures={all} />
    </>
  )
}

function Figures({ engines }: { readonly engines: TradeEngines }) {
  const { book, asked: mode } = useBook(engines.trades)
  const today = useFigures(engines.statistics, book, 1)
  const week = useFigures(engines.statistics, book, WEEK_DAYS)
  const all = useFigures(engines.statistics, book, null)
  if (book === null) return <Waiting asked={mode} everyMs={UNTIL_CHANGE} what="The book in force" />
  return (
    <>
      <p className={styles.hint}>Book: {BOOK[book]}</p>
      <Waiting asked={oldAmong(all, [mode, today, week])} everyMs={UNTIL_CHANGE} what="The figures" />
      {all.data === null ? null : <Sheet today={today} week={week} all={all.data} />}
    </>
  )
}

/** The landing tab: how the session is going, and the way to any trade. The list is in Trade List. */
export function StoryTab({ onOpen }: { readonly onOpen: (id: string) => void }) {
  const engines = useTradeEngines()
  const [error, setError] = useState<string | null>(null)
  const asking = useRef(0)
  useEffect(() => () => { asking.current += 1 }, [])
  if (engines === null) return <NeedsApp title="Story" />
  const search = (text: string): void => {
    const mine = ++asking.current
    void findTrade(engines.trades, text).then((found) => {
      // The owner has gone on, or has asked for another: a late answer moves nothing.
      if (mine !== asking.current) return
      if ('id' in found) { setError(null); onOpen(found.id) }
      else setError(found.error)
    })
  }
  return (
    <div>
      <SearchForm onSearch={search} error={error} />
      <Figures engines={engines} />
    </div>
  )
}
