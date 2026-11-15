/**
 * Instrument Registry — TypeScript Types
 *
 * Mirrors the backend config_instruments table schema.
 * Used by useInstruments() hook and all instrument-dependent components.
 */

export interface InstrumentDef {
  symbol: string
  name: string
  type: 'futures' | 'index' | 'etf'
  exchange: string
  primary_exchange: string | null
  sec_type: 'FUT' | 'IND' | 'STK'
  multiplier: number
  tick_size: number
  strike_step: number
  trading_class: string | null
  market_hours: 'rth' | 'eth' | 'futures_24h'
  tradeable: boolean
  scannable: boolean
  enabled: boolean
  display_order: number
  color: string
  icon: string
  description: string | null
}

export interface InstrumentsResponse {
  status: string
  data: {
    instruments: InstrumentDef[]
  }
}

export interface InstrumentCreatePayload {
  symbol: string
  name: string
  type: 'futures' | 'index' | 'etf'
  exchange: string
  primary_exchange?: string | null
  currency?: string
  sec_type: 'FUT' | 'IND' | 'STK'
  multiplier?: number
  tick_size?: number
  strike_step?: number
  trading_class?: string | null
  market_hours?: 'rth' | 'eth' | 'futures_24h'
  tradeable?: boolean
  scannable?: boolean
  enabled?: boolean
  display_order?: number
  color?: string
  icon?: string
  description?: string | null
}

export interface InstrumentUpdatePayload {
  name?: string
  type?: 'futures' | 'index' | 'etf'
  exchange?: string
  primary_exchange?: string | null
  sec_type?: 'FUT' | 'IND' | 'STK'
  multiplier?: number
  tick_size?: number
  strike_step?: number
  trading_class?: string | null
  market_hours?: 'rth' | 'eth' | 'futures_24h'
  tradeable?: boolean
  scannable?: boolean
  enabled?: boolean
  display_order?: number
  color?: string
  icon?: string
  description?: string | null
}
