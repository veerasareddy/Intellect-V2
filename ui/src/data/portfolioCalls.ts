// The operations of 19 §4 that only the Portfolio page asks, as the bridge carries them.
import type { Growth, NoFields, Portfolio, Venues } from '@/contract/types'

export const PORTFOLIO_CALLS = {
  'portfolio.summary': 'portfolio_summary',
  'portfolio.growth': 'portfolio_growth',
  'venues.list': 'venues_list',
} as const

export interface PortfolioQueries {
  'portfolio.summary': { request: NoFields; answer: Portfolio }
  'portfolio.growth': { request: NoFields; answer: Growth }
  'venues.list': { request: NoFields; answer: Venues }
}
