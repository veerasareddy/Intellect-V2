import { createContext, useContext } from 'react'

export type PageKey =
  | 'trade-center'
  | 'portfolio-risk'
  | 'positions'
  | 'wealth'
  | 'review'
  | 'health'
  | 'config'
  | 'manual-orders'
  | 'spread-manager'
/** Map old hashes (including V1 pages deferred to V2.1, decision D-14) to current pages. */
export const LEGACY_REDIRECTS: Record<string, string> = {
  'watchdog': 'trade-center?tab=active',
  'timeline': 'trade-center?tab=story',
  'portfolio': 'portfolio-risk',
  'analytics': 'review',
  'rejected': 'trade-center?tab=candidates',
  'snipers': 'trade-center?tab=candidates',
  'alerts': 'health',
  'live-feed': 'health',
  'charts': 'health',
  'options-intelligence': 'health',
  'labs': 'health',
  'backtest': 'health',
  'paper-sim': 'health',
  'integration-tests': 'health',
  'sniper-sim': 'health',
  'rapid-sim': 'health',
}
export const VALID_PAGE_KEYS = new Set<PageKey>([
  'trade-center',
  'portfolio-risk',
  'positions',
  'wealth',
  'review',
  'health',
  'config',
  'manual-orders',
  'spread-manager',
])

type AppNavigationValue = {
  page: PageKey
  setPage: (page: PageKey) => void
}

export const AppNavigationContext = createContext<AppNavigationValue | null>(null)

export function useAppNavigation(): AppNavigationValue | null {
  return useContext(AppNavigationContext)
}
