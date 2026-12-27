import { useCallback } from 'react'
import { fetchPortfolio, type Portfolio } from '@/data/portfolio'
import { fetchPositions, type Positions } from '@/data/positions'
import { fetchDefinitions, type DefinitionList } from '@/data/studio'
import { fetchWealth, type Wealth } from '@/data/wealth'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 5000
/** What the top of the Dashboard reads besides the health snapshot. A feed that has not been heard from is null: the screen then says "not known", never a default. */
export interface Command {
  readonly positions: Positions | null
  readonly portfolio: Portfolio | null
  readonly wealth: Wealth | null
  readonly definitions: DefinitionList | null
  /** The last figures are shown because the latest refresh failed: they may be old. */
  readonly stale: boolean
  /** The positions in particular are old, so what is unprotected is not known. */
  readonly positionsStale: boolean
}
const heard = <T>(feed: Feed<T>): T | null => (feed.state === 'ready' ? feed.value : null)
const old = <T>(feed: Feed<T>): boolean => feed.state === 'ready' && feed.stale
/** Positions, the portfolio (today's result, closed trades), the plan week and what is running, each polled every five seconds while the page is open. */
export function useCommand(): Command {
  const active = usePageActive()
  const positions = useFeed(useCallback(async () => mapResult(await fetchPositions(), (p) => p), []), POLL_MS, active)
  const portfolio = useFeed(useCallback(async () => mapResult(await fetchPortfolio(), (p) => p), []), POLL_MS, active)
  const wealth = useFeed(useCallback(async () => mapResult(await fetchWealth(null), (w) => w), []), POLL_MS, active)
  const definitions = useFeed(useCallback(async () => mapResult(await fetchDefinitions(), (d) => d), []), POLL_MS, active)
  return { positions: heard(positions), portfolio: heard(portfolio), wealth: heard(wealth), definitions: heard(definitions), stale: old(positions) || old(portfolio) || old(wealth) || old(definitions), positionsStale: old(positions) }
}
