import { useState } from 'react'
import type { Wealth } from '@/data/wealth'
import { Chip } from '@/shared/Chip'
import { CommandBanner } from '@/shared/CommandBanner'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { etClock } from '@/shared/etTime'
import { PageHeader } from '@/shared/PageHeader'
import { Panel } from '@/shared/Panel'
import { Tabs } from '@/shared/Tabs'
import { CapitalPanel } from './parts/CapitalPanel'
import { Deviations } from './parts/Deviations'
import { GrowthPlanTable } from './parts/GrowthPlanTable'
import { Hero } from './parts/Hero'
import { JourneyPanel } from './parts/JourneyPanel'
import { Journal } from './parts/Journal'
import { OwnerDialog, isOwnerMode } from './parts/OwnerDialog'
import { Phases } from './parts/Phases'
import { PlanSummary } from './parts/PlanSummary'
import { StageBar } from './parts/StageBar'
import { Statements } from './parts/Statements'
import { StatsStrip } from './parts/StatsStrip'
import { Toolbar } from './parts/Toolbar'
import { VerifyDialog } from './parts/VerifyDialog'
import { WealthCurve } from './parts/WealthCurve'
import { WeekTracker } from './parts/WeekTracker'
import { useOwner } from './useOwner'
import { useWealth } from './useWealth'
import styles from './WealthPage.module.css'
const envLabel = (environment: string): string => (environment.toLowerCase().startsWith('live') ? 'LIVE' : 'PAPER')
type Section = 'statement' | 'deviations' | 'journal'
function Records({ w }: { w: Wealth }) {
  const [section, setSection] = useState<Section>('statement')
  const tabs = [{ key: 'statement', label: 'Plan Statement' }, { key: 'deviations', label: `Plan deviations (${String(w.deviations.length)})` }, { key: 'journal', label: `Journal (${String(w.journal.length)})` }] as const
  return (
    <Panel title="Records">
      <Tabs label="Wealth records" tabs={tabs} current={section} onChange={setSection} />
      <div className={styles.records}>
        {section === 'statement' ? <Statements rows={w.statements} currency={w.currency} /> : null}
        {section === 'deviations' ? <Deviations rows={w.deviations} /> : null}
        {section === 'journal' ? <Journal rows={w.journal} currency={w.currency} /> : null}
      </div>
    </Panel>
  )
}
function Body({ w, stale, view, reload }: { w: Wealth; stale: boolean; view: (plan: string) => void; reload: () => void }) {
  const owner = useOwner(w.plan, reload)
  return (
    <div className={styles.body}>
      <CommandBanner banner={owner.banner} onClose={owner.clearBanner} />
      <Toolbar w={w} busy={owner.busy} onView={view} onOpen={owner.open} />
      {stale ? <p className={styles.stale} role="status">Showing the last figures received. The latest update failed, so the plan may have moved.</p> : null}
      <Hero w={w} />
      <StageBar w={w} />
      <div className={styles.main}>
        <GrowthPlanTable ladder={w.ladder} currency={w.currency} />
        <div className={styles.side}><WeekTracker w={w} /><Phases w={w} /><PlanSummary w={w} /><WealthCurve w={w} /></div>
      </div>
      <div className={styles.pair}><CapitalPanel w={w} /><JourneyPanel w={w} /></div>
      <Records w={w} />
      <StatsStrip w={w} />
      <OwnerDialog mode={isOwnerMode(owner.dialog) ? owner.dialog : null} plan={w.plan} currency={w.currency} book={w.capital.book} busy={owner.busy} problem={owner.problem} preview={owner.preview} onSubmit={owner.submit} onCancel={owner.close} />
      <VerifyDialog open={owner.dialog === 'verify'} plan={w.plan} checks={owner.checks} problem={owner.problem} onClose={owner.close} />
      <ConfirmDialog open={owner.dialog === 'activate'} title={`Make ${w.plan} the active plan?`} message="New entries will be sized from this plan's capital. Trades already open keep the plan they were sized under." confirmLabel={owner.busy ? 'Sending…' : 'Make active'} onConfirm={owner.activate} onCancel={owner.close} />
    </div>
  )
}
function Header({ data, stale }: { data: Wealth | null; stale: boolean }) {
  return (
    <PageHeader title="Wealth Milestone Tracker" environment={data ? envLabel(data.environment) : undefined} subtitle={data ? `Updated ${etClock(data.generated_at)} · Model ${data.plan}` : 'Connecting…'}>
      {data ? <Chip tone={stale ? 'warn' : 'live'}>{stale ? 'Wealth feed STALE' : 'Wealth feed LIVE'}</Chip> : null}
    </PageHeader>
  )
}
/** The Wealth Milestone Tracker: the plan ladder against what actually happened, capital as separate numbers, and the owner's audited actions. */
export function WealthPage() {
  const { feed, view, reload } = useWealth()
  const ready = feed.state === 'ready' ? feed : null
  return (
    <div className={styles.page}>
      <Header data={ready?.value ?? null} stale={ready?.stale ?? false} />
      {feed.state === 'failed' ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The wealth plan could not be loaded. The page tries again every 3 seconds. Nothing on this page is current.</div> : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Loading the wealth plan…</p> : null}
      {ready ? <Body w={ready.value} stale={ready.stale} view={view} reload={reload} /> : null}
    </div>
  )
}
