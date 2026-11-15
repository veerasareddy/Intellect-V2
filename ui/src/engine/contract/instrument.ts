import type { Px } from './money'

export type VenueId = 'ibkr' | 'tastytrade' | 'schwab' | 'tradier' | 'sim'
export const VENUES: VenueId[] = ['ibkr', 'tastytrade', 'schwab', 'tradier']
export const VENUE_LABEL: Record<VenueId, string> = {
  ibkr: 'IBKR', tastytrade: 'Tastytrade', schwab: 'Schwab', tradier: 'Tradier', sim: 'SimBroker',
}

/** One tier of a tick grid: applies to prices strictly below `belowPx` (null = no upper bound). */
export interface TickTier { belowPx: Px | null; tick: Px }

/** Instrument registry entry (11-market-data §1). Data, not code. */
export interface Instrument {
  symbol: string
  name: string
  type: 'future' | 'index' | 'etf'
  exchange: string
  multiplier: number
  strikeStep: Px
  tradingClass: string | null
  session: 'rth' | 'eth' | 'futures_24h'
  expiryCutoffEt: string
  tickGrid: TickTier[]
  venueTickOverrides: Partial<Record<VenueId, TickTier[]>>
  dataVenue: VenueId
  executionVenue: VenueId
  tradeable: boolean
  displayOrder: number
  color: string
  icon: string
}
