import { useEffect, useState, useSyncExternalStore } from 'react'
import type { BookLoss, PerBook } from '@/contract/types'
import type { ControlEngine } from '@/data/controls'
import { dashboardEngine, type DashboardEngine } from '@/data/dashboard'
import { marketEngine, type MarketEngine } from '@/data/market'
import { portfolioEngine, type PortfolioEngine } from '@/data/portfolioEngine'
import { studioEngine, type StudioEngine } from '@/data/studioEngine'
import type { TopicCopy } from '@/data/topics'
import { useAsked } from '@/shared/useAsked'
import { useAskedOnChange } from '@/shared/useAskedOnChange'
import { useNow } from '@/shared/useNow'
import { usePageActive } from '@/shared/usePageActive'
/** Today's figures move with prices, which no topic of the page says, so they are asked again. */
export const SUMMARY_MS = 5000
/** As often as the Options page asks it, so that both show the same figures. */
export const HISTORY_MS = 10_000
export interface Engines {
  readonly dashboard: DashboardEngine
  readonly market: MarketEngine
  readonly portfolio: PortfolioEngine
  readonly studio: StudioEngine
}
/** The engines behind the page, or null in a browser. */
export function useEngines(): Engines | null {
  const [engines] = useState(() => {
    const dashboard = dashboardEngine()
    const market = marketEngine()
    const portfolio = portfolioEngine()
    const studio = studioEngine()
    return dashboard === null || market === null || portfolio === null || studio === null ? null : { dashboard, market, portfolio, studio }
  })
  return engines
}
/** What the top bar's copy of a topic holds, or null while it is not current or the engine is silent. */
function useCurrent<T>(copy: TopicCopy<T>, silent: boolean): T | null {
  const held = useSyncExternalStore(copy.subscribe, copy.get)
  return held.current && !silent ? held.data : null
}
interface Followed {
  readonly risk: PerBook<BookLoss> | null
  /** How often each topic has spoken since the page was opened. */
  readonly trades: number
  readonly studio: number
  /** Why what is shown may be old; null while the topics are in step. */
  readonly lost: string | null
}
const START: Followed = { risk: null, trades: 0, studio: 0, lost: null }
/** Follows the page's topics for as long as it is shown. */
function useFollowed(engine: DashboardEngine, active: boolean): Followed {
  const [followed, setFollowed] = useState<Followed>(START)
  useEffect(() => {
    if (!active) return
    let stop: (() => unknown) | null = null
    // After the turn: a page that is mounted and left at once subscribes to nothing.
    const start = setTimeout(() => {
      stop = engine.follow({
        risk: (risk) => { setFollowed((f) => ({ ...f, risk })) },
        changed: (topic) => { setFollowed((f) => ({ ...f, [topic]: f[topic] + 1 })) },
        lost: (lost) => { setFollowed((f) => ({ ...f, lost })) },
      })
    })
    return () => {
      clearTimeout(start)
      stop?.()
    }
  }, [engine, active])
  return followed
}
/** Everything the page shows: the engine's state from the top bar's copies, the rest asked or followed here. */
export function useFigures({ dashboard, market, portfolio, studio }: Engines, control: ControlEngine) {
  const active = usePageActive()
  const followed = useFollowed(dashboard, active)
  // Looked at each second, as the top bar does: an engine that has gone silent says nothing current.
  useNow()
  const silent = control.linkStale()
  return {
    safety: useCurrent(control.safety, silent),
    mode: useCurrent(control.mode, silent),
    summary: useAsked(dashboard.summary, SUMMARY_MS, active),
    history: useAsked(market.readiness, HISTORY_MS, active),
    closed: useAskedOnChange(portfolio.closed, followed.trades, active),
    running: useAskedOnChange(studio.list, followed.studio, active),
    risk: followed.risk,
    lost: followed.lost,
  }
}
