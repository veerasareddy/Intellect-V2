import { useCallback, useMemo, useState } from 'react'
import type { Statistics, TradesRequest } from '@/contract/types'
import { statisticsEngine, type StatisticsEngine } from '@/data/statistics'
import { studioEngine } from '@/data/studioEngine'
import { tradesEngine, type TradesEngine } from '@/data/trades'
import type { Asked } from '@/shared/useAsked'
import { useAskedOnChange } from '@/shared/useAskedOnChange'
import { usePageActive } from '@/shared/usePageActive'
import { useNews } from './news'

/** The engines behind the Story tab and the Trade List; null in a browser. */
export function useTradeEngines() {
  const [engines] = useState(() => {
    const trades = tradesEngine()
    const statistics = statisticsEngine()
    const studio = studioEngine()
    return trades === null || statistics === null || studio === null ? null : { trades, statistics, studio }
  })
  return engines
}
export type TradeEngines = NonNullable<ReturnType<typeof useTradeEngines>>

type Book = TradesRequest['book'] & string

/** The book in which automated entries are made now, as the engine names it; a page's figures count this one and no other. */
export function useBook(trades: TradesEngine): { readonly book: Book | null; readonly asked: Asked<unknown> } {
  const asked = useAskedOnChange(trades.mode, useNews().trades, usePageActive())
  const book: Book | null = asked.data === null ? null : asked.data.automated_book
  return { book, asked }
}

/** The figures of one book: of so many days up to today, or of all of them for `null`. */
export function useFigures(statistics: StatisticsEngine, book: Book | null, days: number | null): Asked<Statistics> {
  const ask = useMemo(() => (book === null ? null : () => statistics.single({ book, days })), [statistics, book, days])
  return useAskedOnChange(ask, useNews().trades, usePageActive())
}

/** The day of the engine in New York; '' while it names none, which is every day. */
export function useEngineDay(trades: TradesEngine): { readonly day: string | null; readonly asked: Asked<unknown> } {
  const asked = useAskedOnChange(trades.status, useNews().trades, usePageActive())
  return { day: asked.data === null ? null : (asked.data.sessions?.now.slice(0, 10) ?? ''), asked }
}

export function useTradeList(trades: TradesEngine, request: TradesRequest | null) {
  const written = request === null ? null : JSON.stringify(request)
  const ask = useMemo(
    () => (written === null ? null : () => trades.list(JSON.parse(written) as TradesRequest)),
    [trades, written],
  )
  return useAskedOnChange(ask, useNews().trades, usePageActive())
}

/** The scanners and strategies a trade can be filtered by. */
export function useDefinitions({ studio }: TradeEngines) {
  const ask = useCallback(() => studio.list(), [studio])
  const asked = useAskedOnChange(ask, 0, usePageActive())
  const all = asked.data?.definitions ?? []
  return { strategies: all.filter((d) => d.kind === 'STRATEGY'), scanners: all.filter((d) => d.kind === 'SCANNER') }
}
