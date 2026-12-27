import { PageHeader } from '@/shared/PageHeader'
import { Chip } from '@/shared/Chip'
import { useShell } from '@/shared/shell'
import { Tabs } from '@/shared/Tabs'
import { DecisionsTab } from './tabs/DecisionsTab'
import { StoryTab } from './tabs/StoryTab'
import { StrikeChartTab } from './strike/StrikeChartTab'
import { TradeListTab } from './tabs/TradeListTab'
import { TradeDetail } from './parts/TradeDetail'
import { NewsContext, useFollowedNews } from './news'
import styles from './TradeStoryPage.module.css'

const TABS = [
  { key: 'story', label: 'Story' }, { key: 'trades', label: 'Trade List' }, { key: 'decisions', label: 'Decisions' }, { key: 'strike', label: 'Strike chart' },
] as const
type TabKey = (typeof TABS)[number]['key']
const isTab = (value: string | null): value is TabKey => TABS.some((t) => t.key === value)

function Body({ tab, tradeId }: { readonly tab: TabKey; readonly tradeId: string | null }) {
  const { go } = useShell()
  const open = (id: string): void => { go('trade-center', { tab: 'story', trade: id }) }
  if (tab === 'trades') return <TradeListTab onOpen={open} />
  if (tab === 'decisions') return <DecisionsTab onOpenTrade={open} />
  if (tab === 'strike') return <StrikeChartTab />
  if (tradeId !== null) return <TradeDetail tradeId={tradeId} onBack={() => { go('trade-center', { tab: 'story' }) }} />
  return <StoryTab onOpen={open} />
}

/** Why each trade happened and how it went: the session at a glance, every trade, why each signal did or did not trade, and the chart of any strike. What is working now is on Positions. */
export function TradeStoryPage() {
  const { params, go } = useShell()
  const tabParam = params.get('tab')
  const tab: TabKey = isTab(tabParam) ? tabParam : 'story'
  const news = useFollowedNews()
  return (
    <NewsContext.Provider value={news}>
      <div className={styles.page}>
        <PageHeader title="Trade Story"><Chip tone="live">Search &amp; Trace</Chip></PageHeader>
        <div className={styles.content}>
          <Tabs label="Trade Story" tabs={TABS} current={tab} onChange={(key) => { go('trade-center', { tab: key }) }} />
          {news.lost === null ? null : (
            <p className={styles.lost} role="status">
              Intellect is not telling this page of changes, so what is shown may be old. {news.lost} <button type="button" onClick={news.retry}>Try again</button>
            </p>
          )}
          <Body tab={tab} tradeId={params.get('trade')} />
        </div>
      </div>
    </NewsContext.Provider>
  )
}
