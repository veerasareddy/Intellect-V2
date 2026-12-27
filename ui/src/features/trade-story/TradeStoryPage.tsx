import { PageHeader } from '@/shared/PageHeader'
import { Chip } from '@/shared/Chip'
import { useShell } from '@/shared/shell'
import { Tabs } from '@/shared/Tabs'
import { DecisionsTab } from './tabs/DecisionsTab'
import { StoryTab } from './tabs/StoryTab'
import { StrikeChartTab } from './strike/StrikeChartTab'
import { TradeListTab } from './tabs/TradeListTab'
import { TradeDetail } from './parts/TradeDetail'
import { useListView, type ListView } from './logic/listView'
import { NewsContext, useFollowedNews } from './news'
import styles from './TradeStoryPage.module.css'

const TABS = [
  { key: 'story', label: 'Story' }, { key: 'trades', label: 'Trade List' }, { key: 'decisions', label: 'Decisions' }, { key: 'strike', label: 'Strike chart' },
] as const
type TabKey = (typeof TABS)[number]['key']
const isTab = (value: string | null): value is TabKey => TABS.some((t) => t.key === value)

/** The tab a trade was opened from: its Back leads there. */
const FROM = { trades: 'Trade List', decisions: 'Decisions' } as const
const isFrom = (value: string | null): value is keyof typeof FROM => value === 'trades' || value === 'decisions'

interface BodyProps { readonly tab: TabKey; readonly tradeId: string | null; readonly from: string | null; readonly list: ListView }

function Body({ tab, tradeId, from, list }: BodyProps) {
  const { go } = useShell()
  const open = (id: string): void => { go('trade-center', tab === 'story' ? { tab, trade: id } : { tab: 'story', trade: id, from: tab }) }
  if (tab === 'trades') return <TradeListTab onOpen={open} view={list} />
  if (tab === 'decisions') return <DecisionsTab onOpenTrade={open} />
  if (tab === 'strike') return <StrikeChartTab />
  if (tradeId !== null) {
    const back = isFrom(from) ? from : 'story'
    return <TradeDetail tradeId={tradeId} to={back === 'story' ? 'Story' : FROM[back]} onBack={() => { go('trade-center', { tab: back }) }} />
  }
  return <StoryTab onOpen={open} />
}

/** Why each trade happened and how it went: the session at a glance, every trade, why each signal did or did not trade, and the chart of any strike. What is working now is on Positions. */
export function TradeStoryPage() {
  const { params, go } = useShell()
  const tabParam = params.get('tab')
  const tab: TabKey = isTab(tabParam) ? tabParam : 'story'
  const news = useFollowedNews()
  const list = useListView()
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
          <Body tab={tab} tradeId={params.get('trade')} from={params.get('from')} list={list} />
        </div>
      </div>
    </NewsContext.Provider>
  )
}
