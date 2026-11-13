import { createContext, useContext } from 'react'

export type PageKey =
  | 'trade-center'
  | 'portfolio-risk'
  | 'positions'
  | 'wealth'
  | 'review'
  | 'health'
  | 'charts'
  | 'options-intelligence'
  | 'config'
  | 'live-feed'
  | 'manual-orders'
  | 'spread-manager'
  | 'backtest'
  | 'integration-tests'
  | 'paper-sim'
  | 'labs'

/** Map legacy hashes to new destinations */
export const LEGACY_REDIRECTS: Record<string, string> = {
  'alerts': 'live-feed',
  'watchdog': 'trade-center?tab=active',
  'timeline': 'trade-center?tab=story',
  'portfolio': 'portfolio-risk',
  'analytics': 'review',
  'rejected': 'trade-center?tab=candidates',
  // Synthetic-only sims removed — redirect to the Real Live Sim page
  'sniper-sim': 'paper-sim',
  'rapid-sim':  'paper-sim',
  // Snipers condition dashboard removed — its info lives in scanner candidates
  'snipers':    'trade-center?tab=candidates',
  // Old direct links now live inside Labs
  'backtest':          'labs',
  'paper-sim':         'labs',
  'integration-tests': 'labs',
}

export const VALID_PAGE_KEYS = new Set<PageKey>([
  'trade-center',
  'portfolio-risk',
  'positions',
  'wealth',
  'review',
  'health',
  'charts',
  'options-intelligence',
  'config',
  'live-feed',
  'manual-orders',
  'spread-manager',
  'backtest',
  'integration-tests',
  'paper-sim',
  'labs',
])

type AppNavigationValue = {
  page: PageKey
  setPage: (page: PageKey) => void
}

export const AppNavigationContext = createContext<AppNavigationValue | null>(null)

export function useAppNavigation(): AppNavigationValue | null {
  return useContext(AppNavigationContext)
}
