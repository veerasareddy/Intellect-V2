import type { HealthSnapshot } from '@/data/health'
import { Chip, type ChipTone } from '@/shared/Chip'
import { PageHeader } from '@/shared/PageHeader'
import type { FeedStatus } from '../logic/feedStatus'
import { environmentLabel, formatClock, formatDate } from '../logic/format'
import { BuildTag } from './BuildTag'
import { RuntimeBadge } from './RuntimeBadge'

const feedTone = (tone: FeedStatus['tone']): ChipTone => (tone === 'live' ? 'live' : tone === 'stale' ? 'warn' : 'offline')

function brokerChip(snapshot: HealthSnapshot): { tone: ChipTone; text: string } {
  const { system, prices } = snapshot.data
  if (system.broker_connected) return { tone: 'live', text: 'IBKR Connected' }
  if (prices.ES || prices.SPX) return { tone: 'live', text: 'DXFeed Live' }
  return { tone: 'offline', text: 'No Broker' }
}

export function DashboardHeader({ snapshot, feed, nowMs }: { snapshot: HealthSnapshot; feed: FeedStatus; nowMs: number }) {
  const { system } = snapshot.data
  const running = system.running && !system.shutdown
  const broker = brokerChip(snapshot)
  const heartbeat = `seq ${String(snapshot.seq)} · ${String(Math.round(feed.ageSec ?? 0))}s ago · local ${formatClock(new Date(nowMs).toISOString())}`
  return (
    <PageHeader title="Dashboard" environment={environmentLabel(system.environment)} subtitle={`Generated ${formatDate(snapshot.timestamp)} ${formatClock(snapshot.timestamp)} · ${heartbeat}`}>
      <Chip tone={running ? 'live' : 'offline'}>{running ? 'Runtime Running' : 'Runtime Stopped'}</Chip>
      <Chip tone={broker.tone}>{broker.text}</Chip>
      <Chip tone={feedTone(feed.tone)}>Feed {feed.tone === 'live' ? 'LIVE' : feed.tone.toUpperCase()}</Chip>
      <RuntimeBadge snapshot={snapshot} />
      <BuildTag />
    </PageHeader>
  )
}
