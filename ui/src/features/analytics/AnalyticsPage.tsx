import { useState } from 'react'
import type { Statistics } from '@/contract/types'
import { Chip } from '@/shared/Chip'
import { etClock } from '@/shared/etTime'
import { NeedsApp } from '@/shared/NeedsApp'
import { PageHeader } from '@/shared/PageHeader'
import { Tabs } from '@/shared/Tabs'
import { ContextTab } from './parts/ContextTab'
import { Controls } from './parts/Controls'
import { ExecutionQuality } from './parts/ExecutionQuality'
import { KpiStrip } from './parts/KpiStrip'
import { PerformanceTab } from './parts/PerformanceTab'
import { useAnalytics, useEngines, type Book, type Range } from './useAnalytics'
import styles from './AnalyticsPage.module.css'

type Section = 'performance' | 'context' | 'execution'

function Sections({ data }: { data: Statistics }) {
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

function Loaded({ engines }: { engines: NonNullable<ReturnType<typeof useEngines>> }) {
  const [days, setDays] = useState<Range>(null)
  const [picked, setBook] = useState<Book | null>(null)
  const { changes, mode, book, figures } = useAnalytics(engines, days, picked)
  const data = figures.data
  const problem = figures.problem ?? mode.problem ?? changes.lost
  const stale = data !== null && problem !== null
  return (
    <div className={styles.page}>
      <PageHeader title="Analytics" subtitle={data === null ? 'Connecting…' : `Updated ${etClock(new Date(figures.at).toISOString())}`}>
        {data === null ? null : <Chip tone={stale ? 'warn' : 'live'}>{stale ? 'Analytics feed STALE' : 'Analytics feed LIVE'}</Chip>}
      </PageHeader>
      <div className={styles.body}>
        <Controls days={days} book={book} data={data} onDays={setDays} onBook={setBook} />
        {data !== null ? null : problem === null
          ? <p className={styles.loading} role="status">Loading the statistics…</p>
          : <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The statistics could not be loaded. {problem}</div>}
        {data === null ? null : (
          <>
            {stale ? <p className={styles.stale} role="status">Showing the last figures received. {problem} They may be out of date.</p> : null}
            <KpiStrip summary={data.summary} />
            <Sections data={data} />
          </>
        )}
      </div>
    </div>
  )
}

/** What happened and what to change: closed single-leg trades of a range and a book, with the statistics that say what to tune. */
export function AnalyticsPage() {
  const engines = useEngines()
  if (engines === null) return <div className={styles.page}><PageHeader title="Analytics" subtitle="Needs the Intellect app" /><div className={styles.body}><NeedsApp title="Analytics" /></div></div>
  return <Loaded engines={engines} />
}
