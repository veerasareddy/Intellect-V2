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
  /** Listing market (ISO 10383 MIC). A market is not a venue and not a broker (REQ-GLB-001). */
  market: string
  /** Prefix of the ContractId text form: null for the V2.0 US namespace, the MIC for any other market. */
  identityPrefix: string | null
  currency: string // ISO 4217
  optionClass: string // listed product code, the first part of the ContractId
  underlying: string // InstrumentId, or ROOT.YYYYMM for a future
  lotSize: number
  exerciseStyle: 'european' | 'american'
  exchangeTz: string // IANA zone of the market's own calendar (market zone, 05 §3a)
  calendar: string // exchange calendar id
  multiplier: number
  strikeStep: Px
  tradingClass: string | null
  session: 'rth' | 'eth' | 'futures_24h'
  /** Last-trade time with its zone named; never a bare clock time (05 §3a). */
  expiryCutoff: { clock: string; timeZone: string }
  tickGrid: TickTier[]
  venueTickOverrides: Partial<Record<VenueId, TickTier[]>>
  tradeable: boolean
  displayOrder: number
  color: string
  icon: string
}
