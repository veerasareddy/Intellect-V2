import { useMemo, useState } from 'react'
import type { StatsRequest } from '@/contract/types'
import { portfolioEngine, type PortfolioEngine } from '@/data/portfolioEngine'
import { recordTopics } from '@/data/recordTopics'
import { statisticsEngine, type StatisticsEngine } from '@/data/statistics'
import { studiesEngine, type StudiesEngine } from '@/data/studies'
import { tradesEngine, type TradesEngine } from '@/data/trades'
import { useAsked } from '@/shared/useAsked'
import { useAskedOnChange } from '@/shared/useAskedOnChange'
import { useChanges } from '@/shared/useChanges'
import { usePageActive } from '@/shared/usePageActive'

/** Open profit and loss moves with prices and a broker can drop, which no topic of the page says, so the cards are asked again. */
export const CARDS_EVERY_MS = 5000

export interface Engines {
  readonly portfolio: PortfolioEngine
  readonly statistics: StatisticsEngine
  readonly trades: TradesEngine
  readonly studies: StudiesEngine
}

/** The engines behind the page, or null in a browser. */
export function useEngines(): Engines | null {
  const [engines] = useState(() => {
    const portfolio = portfolioEngine()
    const statistics = statisticsEngine()
    const trades = tradesEngine()
    const studies = studiesEngine()
    return portfolio === null || statistics === null || trades === null || studies === null ? null : { portfolio, statistics, trades, studies }
  })
  return engines
}

/** Everything the page shows, asked at the start and again when the engine says something changed. */
export function useFigures({ portfolio, statistics, trades }: Engines) {
  const [follow] = useState(() => recordTopics())
  const changes = useChanges(follow)
  const active = usePageActive()
  const summary = useAsked(portfolio.summary, CARDS_EVERY_MS, active)
  const venues = useAsked(portfolio.venues, CARDS_EVERY_MS, active)
  const growth = useAskedOnChange(portfolio.growth, changes.trades, active)
  const closed = useAskedOnChange(portfolio.closed, changes.trades, active)
  const mode = useAskedOnChange(trades.mode, changes.mode, active)
  const book: StatsRequest['book'] | null = mode.data?.automated_book ?? null
  const ask = useMemo(() => (book === null ? null : () => statistics.single({ book, days: null })), [statistics, book])
  const stats = useAskedOnChange(ask, changes.trades, active)
  return { changes, summary, venues, growth, closed, mode, book, stats }
}

export type Figures = ReturnType<typeof useFigures>
