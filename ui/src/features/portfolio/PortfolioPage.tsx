import { useState } from 'react'
import type { Portfolio } from '@/data/portfolio'
import { Chip } from '@/shared/Chip'
import { downloadText } from '@/shared/download'
import { etClock, etDate } from '@/shared/etTime'
import { PageHeader } from '@/shared/PageHeader'
import { clampPage, pageCount, pageOf } from '@/shared/paginate'
import { tradesCsv } from './logic/tradeCsv'
import { BrokerCard } from './parts/BrokerCard'
import { Pager } from '@/shared/Pager'
import { SpreadsLine } from './parts/SpreadsLine'
import { StatsPanel } from './parts/StatsPanel'
import { TradeLog } from './parts/TradeLog'
import { usePortfolio } from './usePortfolio'
import styles from './PortfolioPage.module.css'
const PAGE_SIZE = 20
function Chips({ system, stale }: { system: Portfolio['system']; stale: boolean }) {
  return (
    <>
      <Chip tone={system.running ? 'live' : 'offline'}>{system.running ? 'Runtime Running' : 'Runtime Stopped'}</Chip>
      <Chip tone={system.broker_connected ? 'live' : 'offline'}>{system.broker_connected ? 'Broker Connected' : 'Broker Offline'}</Chip>
      <Chip tone="live">Source: RUNTIME</Chip>
      <Chip tone={stale ? 'warn' : 'live'}>{stale ? 'Feed STALE' : 'Feed LIVE'}</Chip>
      {system.dry_run ? <Chip tone="warn">DRY RUN</Chip> : null}
    </>
  )
}
const envLabel = (environment: string): string => (environment.toUpperCase().startsWith('LIVE') ? 'LIVE' : 'PAPER')
function Header({ portfolio, stale }: { portfolio: Portfolio | null; stale: boolean }) {
  return (
    <PageHeader title="Portfolio & Risk" environment={portfolio ? envLabel(portfolio.system.environment) : undefined} subtitle={portfolio ? `Updated ${etClock(portfolio.generated_at)}` : 'Connecting…'}>
      {portfolio ? <Chips system={portfolio.system} stale={stale} /> : null}
    </PageHeader>
  )
}
function Log({ portfolio }: { portfolio: Portfolio }) {
  const [page, setPage] = useState(0)
  const { trades } = portfolio
  const at = clampPage(page, trades.length, PAGE_SIZE)
  const exportCsv = (): void => { downloadText(`portfolio_${etDate(Date.now())}.csv`, tradesCsv(trades)) }
  if (trades.length === 0) {
    return <section className={styles.panel}><p className={styles.empty}><strong>No closed trades yet</strong>Trades appear here once a position is closed and its receipt is final.</p></section>
  }
  return (
    <section className={styles.panel}>
      <div className={styles.split}>
        <div className={styles.log}>
          <header className={styles.logHead}>
            <h2 className={styles.logTitle}>TRADE LOG ({trades.length})</h2>
            <Pager label="Trade log pages" page={at} pages={pageCount(trades.length, PAGE_SIZE)} onChange={setPage} />
          </header>
          <TradeLog trades={pageOf(trades, at, PAGE_SIZE)} />
        </div>
        <StatsPanel portfolio={portfolio} />
      </div>
      <button type="button" className={styles.export} onClick={exportCsv}>Export CSV</button>
    </section>
  )
}
/** Where the money is: every broker account, the closed trades and how the account has grown. */
export function PortfolioPage() {
  const feed = usePortfolio()
  const portfolio = feed.state === 'ready' ? feed.value : null
  return (
    <div className={styles.page}>
      <Header portfolio={portfolio} stale={feed.state === 'ready' && feed.stale} />
      {feed.state === 'failed' ? (
        <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The portfolio could not be loaded. The page tries again every 2 seconds.</div>
      ) : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Loading the portfolio…</p> : null}
      {portfolio ? (
        <div className={styles.body}>
          <div className={styles.brokers}>{portfolio.accounts.map((a) => <BrokerCard key={a.venue} account={a} />)}</div>
          <SpreadsLine spreads={portfolio.spreads} currency={portfolio.growth.currency} />
          <Log portfolio={portfolio} />
        </div>
      ) : null}
    </div>
  )
}
