import { useState, type ReactNode } from 'react'
import type { ControlEngine } from '@/data/controls'
import { Drawer } from '@/shared/Drawer'
import { NeedsApp } from '@/shared/NeedsApp'
import { PageHeader } from '@/shared/PageHeader'
import { bookOf } from './logic/words'
import { Diagnostics } from './parts/Diagnostics'
import { OptionHistory } from './parts/OptionHistory'
import { ReadinessStrip } from './parts/ReadinessStrip'
import { RecentTrades } from './parts/RecentTrades'
import { RunningNow } from './parts/RunningNow'
import { SafetyCard } from './parts/SafetyCard'
import { TodayStrip } from './parts/TodayStrip'
import { useEngines, useFigures, type Engines } from './useDashboard'
import styles from './DashboardPage.module.css'
interface BoardProps { readonly engines: Engines; readonly control: ControlEngine; readonly offer: ReactNode }
function Board({ engines, control, offer }: BoardProps) {
  const f = useFigures(engines, control)
  const [diagnostics, setDiagnostics] = useState(false)
  const book = f.mode === null ? null : bookOf(f.mode)
  const today = book === null ? null : (f.summary.data?.today[book] ?? null)
  return (
    <div className={styles.body}>
      {offer}
      <SafetyCard safety={f.safety} today={today} />
      {f.lost === null ? null : <p className={styles.stale} role="status">{f.lost} The loss counted today, the trades and what is running may be old.</p>}
      <ReadinessStrip summary={f.summary} mode={f.mode} />
      <TodayStrip today={today} loss={book === null || f.risk === null ? null : f.risk[book]} book={book} />
      <OptionHistory history={f.history} />
      <div className={styles.pair}>
        <RunningNow running={f.running} />
        <RecentTrades closed={f.closed} />
      </div>
      <button type="button" className={styles.diagnostics} onClick={() => { setDiagnostics(true) }}>Diagnostics ›</button>
      <Drawer open={diagnostics} title="Diagnostics" onClose={() => { setDiagnostics(false) }}>
        <Diagnostics engine={engines.dashboard} />
      </Drawer>
    </div>
  )
}
/** The landing page: is it safe to trade, and if not, why not, in the engine's own words; then the day at a glance, the option history, what runs and the last trades. */
export function DashboardPage({ control, offer }: { readonly control: ControlEngine | null; readonly offer?: ReactNode }) {
  const engines = useEngines()
  return (
    <div className={styles.page}>
      <PageHeader title="Dashboard" subtitle="Is it safe to trade, and if not, why not" />
      {engines === null || control === null ? <NeedsApp title="Safety and readiness" /> : <Board engines={engines} control={control} offer={offer} />}
    </div>
  )
}
