import { useState } from 'react'
import type { Trade } from '@/contract/types'
import { Chip } from '@/shared/Chip'
import { downloadText } from '@/shared/download'
import { etClock, etDate } from '@/shared/etTime'
import { NeedsApp } from '@/shared/NeedsApp'
import { PageHeader } from '@/shared/PageHeader'
import { Pager } from '@/shared/Pager'
import { clampPage, pageCount, pageOf } from '@/shared/paginate'
import { isOld, type Asked } from '@/shared/useAsked'
import { useNow } from '@/shared/useNow'
import { connection } from './logic/brokerState'
import { tradesCsv } from './logic/tradeCsv'
import { BrokerCard } from './parts/BrokerCard'
import { SpreadsLine } from './parts/SpreadsLine'
import { StatsPanel } from './parts/StatsPanel'
import { TradeLog } from './parts/TradeLog'
import { CARDS_EVERY_MS, useEngines, useFigures, type Engines, type Figures } from './usePortfolio'
import styles from './PortfolioPage.module.css'

const PAGE_SIZE = 20

/** Why something shown may be old, said once; null while everything is in step. */
function oldness(f: Figures, now: number): string | null {
  if (f.changes.lost !== null) return f.changes.lost
  const late = [f.summary, f.venues].find((a) => isOld(a, CARDS_EVERY_MS, now))
  if (late !== undefined) return late.problem ?? 'Intellect has not answered for a while.'
  // A first question that failed counts too: it is not one that is still on its way.
  const asked: readonly Asked<unknown>[] = [f.summary, f.venues, f.growth, f.closed, f.mode, f.stats]
  return asked.find((a) => a.problem !== null)?.problem ?? null
}

function Chips({ figures, old }: { figures: Figures; old: boolean }) {
  const venues = figures.venues.data?.venues ?? null
  const mode = figures.mode.data
  return (
    <>
      {venues === null ? null : <Chip tone={connection(venues) === 'connected' ? 'live' : 'offline'}>{connection(venues) === 'connected' ? 'Broker Connected' : 'Broker Offline'}</Chip>}
      <Chip tone={old ? 'warn' : 'live'}>{old ? 'Feed STALE' : 'Feed LIVE'}</Chip>
      {mode?.dry_run[mode.environment] === true ? <Chip tone="warn">DRY RUN</Chip> : null}
    </>
  )
}

function Log({ figures, engines, trades }: { figures: Figures; engines: Engines; trades: readonly Trade[] }) {
  const [page, setPage] = useState(0)
  const at = clampPage(page, trades.length, PAGE_SIZE)
  const exportCsv = (): void => { downloadText(`portfolio_${etDate(Date.now())}.csv`, tradesCsv(trades)) }
  return (
    <section className={styles.panel}>
      <div className={styles.split}>
        <div className={styles.log}>
          {trades.length === 0 ? <p className={styles.empty}><strong>No closed trades yet</strong>Trades appear here once a position is closed.</p> : (
            <>
              <header className={styles.logHead}>
                <h2 className={styles.logTitle}>TRADE LOG ({trades.length})</h2>
                <Pager label="Trade log pages" page={at} pages={pageCount(trades.length, PAGE_SIZE)} onChange={setPage} />
              </header>
              <TradeLog trades={pageOf(trades, at, PAGE_SIZE)} studies={engines.studies} changes={figures.changes.trades} />
            </>
          )}
        </div>
        <StatsPanel stats={figures.stats.data} statsProblem={figures.stats.problem ?? figures.mode.problem} growth={figures.growth.data} growthProblem={figures.growth.problem} book={figures.book} />
      </div>
      {trades.length === 0 ? null : <button type="button" className={styles.export} onClick={exportCsv}>Export CSV</button>}
    </section>
  )
}

function Cards({ figures }: { figures: Figures }) {
  const cards = figures.summary.data?.cards ?? []
  return (
    <div className={styles.brokers}>
      {cards.map((c) => (
        <BrokerCard key={`${c.venue}:${c.account?.account ?? ''}`} venue={c.venue} account={c.account}
          state={figures.venues.data?.venues.find((v) => v.id === c.venue)?.state ?? null} environment={figures.mode.data?.environment ?? null} />
      ))}
    </div>
  )
}

function Problem({ what, asked }: { what: string; asked: Asked<unknown> }) {
  if (asked.data !== null) return null
  if (asked.problem === null) return <p className={styles.loading} role="status">Loading {what}…</p>
  return <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>{what} could not be loaded. {asked.problem}</div>
}

function Loaded({ engines }: { engines: Engines }) {
  const figures = useFigures(engines)
  const old = oldness(figures, useNow().getTime())
  const { summary, closed } = figures
  return (
    <div className={styles.page}>
      <PageHeader title="Portfolio & Risk" subtitle={summary.data === null ? 'Connecting…' : `Updated ${etClock(new Date(summary.at).toISOString())}`}>
        {summary.data === null ? null : <Chips figures={figures} old={old !== null} />}
      </PageHeader>
      <div className={styles.body}>
        {old === null ? null : <p className={styles.stale} role="status">{old} What is shown may be out of date.</p>}
        <Problem what="The accounts" asked={summary} />
        <Cards figures={figures} />
        {summary.data === null ? null : <SpreadsLine />}
        <Problem what="The trade log" asked={closed} />
        {closed.data === null ? null : <Log figures={figures} engines={engines} trades={closed.data} />}
      </div>
    </div>
  )
}

/** Where the money is: every broker account, the closed trades and how they have come out. */
export function PortfolioPage() {
  const engines = useEngines()
  if (engines === null) return <div className={styles.page}><PageHeader title="Portfolio & Risk" subtitle="Needs the Intellect app" /><div className={styles.body}><NeedsApp title="Portfolio" /></div></div>
  return <Loaded engines={engines} />
}
