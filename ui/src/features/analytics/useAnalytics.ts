import { useMemo, useState } from 'react'
import type { StatsRequest } from '@/contract/types'
import { statisticsEngine, type StatisticsEngine } from '@/data/statistics'
import { storyTopics } from '@/data/storyTopics'
import { tradesEngine, type TradesEngine } from '@/data/trades'
import { etDate } from '@/shared/etTime'
import { useAskedOnChange } from '@/shared/useAskedOnChange'
import { useChanges } from '@/shared/useChanges'
import { useNow } from '@/shared/useNow'
import { usePageActive } from '@/shared/usePageActive'

export type Book = StatsRequest['book']
/** So many days up to today, or all of them for `null`. */
export type Range = StatsRequest['days']

interface Engines {
  readonly statistics: StatisticsEngine
  readonly trades: TradesEngine
}

/** The engines behind the page, or null in a browser. */
export function useEngines(): Engines | null {
  const [engines] = useState(() => {
    const statistics = statisticsEngine()
    const trades = tradesEngine()
    return statistics === null || trades === null ? null : { statistics, trades }
  })
  return engines
}

/** The statistics of one book and range. Until the owner picks a book it is the one automated entries are made in, as on Portfolio. */
export function useAnalytics({ statistics, trades }: Engines, days: Range, picked: Book | null) {
  // The topics of Trade Story: a blocked signal is a decision, which `trades` does not tell.
  const [follow] = useState(() => storyTopics()?.follow ?? null)
  const changes = useChanges(follow)
  // A range of days ends today: a new date in New York is a new question.
  const today = Number(etDate(useNow(30_000).getTime()).replaceAll('-', ''))
  const active = usePageActive()
  const mode = useAskedOnChange(trades.mode, changes.mode, active)
  const book: Book | null = picked ?? mode.data?.automated_book ?? null
  const ask = useMemo(() => (book === null ? null : () => statistics.single({ book, days })), [statistics, book, days])
  // All three only grow, so their sum changes when one of them does.
  const figures = useAskedOnChange(ask, changes.trades + changes.decisions + today, active)
  return { changes, mode, book, figures }
}
