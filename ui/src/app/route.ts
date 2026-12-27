// Pure routing: hash string → page. No React, no window, so it is trivially testable.
export const PAGES = [
  { key: 'dashboard', label: 'Dashboard' },
  { key: 'options-intelligence', label: 'Options' },
  { key: 'trade-center', label: 'Trade Story' },
  { key: 'portfolio-risk', label: 'Portfolio' },
  { key: 'positions', label: 'Positions' },
  { key: 'wealth', label: 'Wealth' },
  { key: 'review', label: 'Analytics' },
  { key: 'manual-orders', label: 'Manual' },
  { key: 'spread-manager', label: 'Spreads' },
  { key: 'config', label: 'Config' },
] as const

/** `player` has no place in the sidebar: the banner and the Dashboard lead to it (28 §1b, A13). */
export type PageKey = (typeof PAGES)[number]['key'] | 'player'

export const DEFAULT_PAGE: PageKey = 'dashboard'

/** Old hashes (V1 names and pages deferred to V2.1, decision D-14; Options Intelligence came back in V2.0, D-36) and where they now go. */
const LEGACY: Readonly<Record<string, string>> = {
  health: 'dashboard',
  portfolio: 'portfolio-risk',
  analytics: 'review',
  watchdog: 'trade-center?tab=active',
  timeline: 'trade-center?tab=story',
  rejected: 'trade-center?tab=decisions',
  snipers: 'trade-center?tab=decisions',
  alerts: 'dashboard',
  'live-feed': 'dashboard',
  charts: 'dashboard',
  labs: 'dashboard',
  backtest: 'dashboard',
  'paper-sim': 'dashboard',
  'integration-tests': 'dashboard',
  'sniper-sim': 'dashboard',
  'rapid-sim': 'dashboard',
}

export interface Route {
  readonly page: PageKey
  readonly params: URLSearchParams
}

const isPageKey = (value: string): value is PageKey => value === 'player' || PAGES.some((p) => p.key === value)

/** `#trade-center?tab=story` → `{ page: 'trade-center', params: tab=story }`. Unknown hashes fall back to the dashboard. */
export function parseHash(hash: string): Route {
  const [rawKey = '', rawQuery = ''] = hash.replace(/^#/, '').split('?', 2)
  const redirected = LEGACY[rawKey]
  if (redirected !== undefined) return parseHash(redirected)
  return { page: isPageKey(rawKey) ? rawKey : DEFAULT_PAGE, params: new URLSearchParams(rawQuery) }
}

export const hashFor = (page: PageKey): string => `#${page}`
