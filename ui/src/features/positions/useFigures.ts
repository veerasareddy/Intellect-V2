// Everything the page reads: the two topics, the broker's connection, the engine's clock and the
// average hold of the day. Each is shown as the engine sent it; what is old says so.
import { useCallback, useMemo, useState } from 'react'
import { modeCopy } from '@/data/mode'
import type { PositionsEngine } from '@/data/positionsEngine'
import { statisticsEngine } from '@/data/statistics'
import { tradesEngine } from '@/data/trades'
import { useAsked } from '@/shared/useAsked'
import { useCopy } from '@/shared/useCopy'
import { usePageActive } from '@/shared/usePageActive'

export const EVERY_MS = 2000
const SLOW_MS = 10_000

export function useFigures(engine: PositionsEngine) {
  const active = usePageActive()
  const [mode] = useState(() => modeCopy())
  const [others] = useState(() => ({ trades: tradesEngine(), statistics: statisticsEngine() }))
  const positions = useCopy(engine.positions)
  const orders = useCopy(engine.orders)
  const modes = useCopy(mode)
  const venues = useAsked(engine.venues, EVERY_MS, active)
  const status = useAsked(others.trades?.status ?? null, EVERY_MS, active)
  const book = modes.data?.automated_book ?? null
  const ask = useMemo(() => {
    const { statistics } = others
    return book === null || statistics === null ? null : () => statistics.single({ book, days: 1 })
  }, [book, others])
  const stats = useAsked(ask, SLOW_MS, active)
  const retry = useCallback(() => { engine.positions.retry(); engine.orders.retry() }, [engine])
  return { positions, orders, mode: modes, venues, status, stats, book, retry }
}

export type Figures = ReturnType<typeof useFigures>