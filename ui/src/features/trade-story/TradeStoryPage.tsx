import { PageHeader } from '@/shared/PageHeader'
import { Chip } from '@/shared/Chip'
import { useShell } from '@/shared/shell'
import { Tabs } from '@/shared/Tabs'
import type { TradeRow } from '@/data/trades'
import { findTrade } from './logic/findTrade'
import { DecisionsTab } from './tabs/DecisionsTab'
import { StoryTab } from './tabs/StoryTab'
import { StrikeChartTab } from './strike/StrikeChartTab'
import { TradeListTab } from './tabs/TradeListTab'
import { TradeDetail } from './parts/TradeDetail'
import type { Feed } from '@/shared/useFeed'
import { useTrades } from './useTrades'
import { useMoney } from './useMoney'
import { useSearch } from './useSearch'
import styles from './TradeStoryPage.module.css'
const TABS = [
  { key: 'story', label: 'Story' }, { key: 'trades', label: 'Trade List' }, { key: 'decisions', label: 'Decisions' }, { key: 'strike', label: 'Strike chart' },
] as const
type TabKey = (typeof TABS)[number]['key']
const isTab = (value: string | null): value is TabKey => TABS.some((t) => t.key === value)
function Notice({ children, tone }: { children: string; tone: 'bad' | 'warn' | 'muted' }) {
  return <p className={styles.notice} data-tone={tone} role={tone === 'muted' ? 'status' : 'alert'}>{children}</p>
}
function FeedNotices({ feed }: { feed: Feed<readonly TradeRow[]> }) {
  return (
    <>
      {feed.state === 'failed' ? <Notice tone="bad">Data unavailable. The trade list could not be loaded.</Notice> : null}
      {feed.state === 'ready' && feed.stale ? <Notice tone="warn">Showing the last trades received. The latest update failed.</Notice> : null}
      {feed.state === 'loading' ? <Notice tone="muted">Loading trades…</Notice> : null}
    </>
  )
}
interface BodyProps { readonly tab: TabKey; readonly tradeId: string | null; readonly trades: readonly TradeRow[] }
function Body({ tab, tradeId, trades }: BodyProps) {
  const { go } = useShell()
  const money = useMoney()
  const open = (id: string): void => { go('trade-center', { tab: 'story', trade: id }) }
  const search = useSearch(trades, open)
  if (tab === 'trades') return <TradeListTab trades={trades} money={money} onOpen={open} />
  if (tab === 'decisions') return <DecisionsTab onOpenTrade={open} />
  if (tab === 'strike') return <StrikeChartTab />
  if (tradeId) return <TradeDetail trade={findTrade(trades, tradeId)} tradeText={tradeId} onBack={() => { go('trade-center', { tab: 'story' }) }} />
  return <StoryTab trades={trades} money={money} onOpen={open} onSearch={search.run} searchError={search.error} />
}
/** Why each trade happened and how it went: the session at a glance, every trade, why each signal did or did not trade, and the chart of any strike. What is working now is on Positions. */
export function TradeStoryPage() {
  const { params, go } = useShell()
  const tabParam = params.get('tab')
  const feed = useTrades()
  const tab: TabKey = isTab(tabParam) ? tabParam : 'story'
  return (
    <div className={styles.page}>
      <PageHeader title="Trade Story"><Chip tone="live">Search &amp; Trace</Chip></PageHeader>
      <div className={styles.content}>
        <Tabs label="Trade Story" tabs={TABS} current={tab} onChange={(key) => { go('trade-center', { tab: key }) }} />
        <FeedNotices feed={feed} />
        {feed.state === 'ready' ? <Body tab={tab} tradeId={params.get('trade')} trades={feed.value} /> : null}
      </div>
    </div>
  )
}
