import { useCallback, useState } from 'react'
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
  /** The positions in particular are old, so the kill switch state cannot be trusted. */
  readonly positionsStale: boolean
  /** Read the positions again at once, after a command that changes them. */
  readonly refresh: () => void
}
const heard = <T>(feed: Feed<T>): T | null => (feed.state === 'ready' ? feed.value : null)
const old = <T>(feed: Feed<T>): boolean => feed.state === 'ready' && feed.stale
/** Positions, the portfolio (today's result, closed trades), the plan week and what is running, each polled every five seconds while the page is open. */
export function useCommand(): Command {
  const active = usePageActive()
  const [tick, setTick] = useState(0)
  const positions = useFeed(useCallback(async () => mapResult(await fetchPositions(), (p) => p), []), POLL_MS, active, tick)
  const portfolio = useFeed(useCallback(async () => mapResult(await fetchPortfolio(), (p) => p), []), POLL_MS, active)
  const wealth = useFeed(useCallback(async () => mapResult(await fetchWealth(null), (w) => w), []), POLL_MS, active)
  const definitions = useFeed(useCallback(async () => mapResult(await fetchDefinitions(), (d) => d), []), POLL_MS, active)
  return { positions: heard(positions), portfolio: heard(portfolio), wealth: heard(wealth), definitions: heard(definitions), stale: old(positions) || old(portfolio) || old(wealth) || old(definitions), positionsStale: old(positions), refresh: () => { setTick((t) => t + 1) } }
}
