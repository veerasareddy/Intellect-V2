import { useState } from 'react'
import type { Analytics, AnalyticsBook, AnalyticsRange } from '@/data/analytics'
import { Chip } from '@/shared/Chip'
import { etClock } from '@/shared/etTime'
import { PageHeader } from '@/shared/PageHeader'
import { Tabs } from '@/shared/Tabs'
import type { Feed } from '@/shared/useFeed'
import { ContextTab } from './parts/ContextTab'
import { Controls } from './parts/Controls'
import { ExecutionQuality } from './parts/ExecutionQuality'
import { KpiStrip } from './parts/KpiStrip'
import { PerformanceTab } from './parts/PerformanceTab'
import { useAnalytics } from './useAnalytics'
import styles from './AnalyticsPage.module.css'
type Section = 'performance' | 'context' | 'execution'
const envLabel = (environment: string): string => (environment.toLowerCase().startsWith('live') ? 'LIVE' : 'PAPER')
function Sections({ data }: { data: Analytics }) {
  const [section, setSection] = useState<Section>('performance')
  const tabs = [{ key: 'performance', label: 'Performance' }, { key: 'context', label: 'Timing and context' }, { key: 'execution', label: 'Execution' }] as const
  return (
    <>
      <Tabs label="Analytics sections" tabs={tabs} current={section} onChange={setSection} />
      {section === 'performance' ? <PerformanceTab data={data} /> : null}
      {section === 'context' ? <ContextTab data={data} /> : null}
      {section === 'execution' ? <div className={styles.stack}><ExecutionQuality data={data} /></div> : null}
    </>
  )
}
function Body({ feed, range, book, onRange, onBook }: { feed: Feed<Analytics>; range: AnalyticsRange; book: AnalyticsBook; onRange: (r: AnalyticsRange) => void; onBook: (b: AnalyticsBook) => void }) {
  const ready = feed.state === 'ready' ? feed : null
  return (
    <div className={styles.body}>
      <Controls range={range} book={book} data={ready?.value ?? null} onRange={onRange} onBook={onBook} />
      {feed.state === 'failed' ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The statistics could not be loaded. The page tries again every 5 seconds. Nothing on this page is current.</div> : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Loading the statistics…</p> : null}
      {ready ? (
        <>
          {ready.stale ? <p className={styles.stale} role="status">Showing the last figures received. The latest update failed, so they may be out of date.</p> : null}
          <KpiStrip data={ready.value} />
          <Sections data={ready.value} />
        </>
      ) : null}
    </div>
  )
}
/** What happened and what to change: closed single-leg trades of a range and a book, with the statistics that say what to tune. */
export function AnalyticsPage() {
  const [range, setRange] = useState<AnalyticsRange>('all')
  const [book, setBook] = useState<AnalyticsBook>('PAPER')
  const feed = useAnalytics(range, book)
  const ready = feed.state === 'ready' ? feed : null
  return (
    <div className={styles.page}>
      <PageHeader title="Analytics" environment={ready ? envLabel(ready.value.environment) : undefined} subtitle={ready ? `Updated ${etClock(ready.value.generated_at)}` : 'Connecting…'}>
        {ready ? <Chip tone={ready.stale ? 'warn' : 'live'}>{ready.stale ? 'Analytics feed STALE' : 'Analytics feed LIVE'}</Chip> : null}
      </PageHeader>
      <Body feed={feed} range={range} book={book} onRange={setRange} onBook={setBook} />
    </div>
  )
}
