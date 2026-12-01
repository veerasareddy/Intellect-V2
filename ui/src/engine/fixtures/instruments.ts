// Instrument registry seed (11-market-data §1), SPX first. Values from V1
// backend/app/core/instrument_migration.py, reordered per the operator's test order.
import type { Instrument } from '../contract/instrument'
import { parsePx as p } from '../contract/money'

const ETF_GRID = [{ belowPx: null, tick: p('0.01') }]

type Base = Omit<Instrument, 'market' | 'identityPrefix' | 'currency' | 'optionClass' | 'underlying' | 'lotSize' | 'exerciseStyle' | 'exchangeTz' | 'calendar' | 'expiryCutoff'>

const BASE: Record<string, Base> = {
  SPX: {
    symbol: 'SPX', name: 'S&P 500 Index', type: 'index', exchange: 'CBOE', multiplier: 100,
    strikeStep: p('5'), tradingClass: 'SPXW', session: 'rth',
    tickGrid: [{ belowPx: p('3'), tick: p('0.05') }, { belowPx: null, tick: p('0.10') }],
    venueTickOverrides: {}, tradeable: true,
    displayOrder: 1, color: '#c9a84c', icon: '🏛️',
  },
  SPY: {
    symbol: 'SPY', name: 'SPDR S&P 500 ETF', type: 'etf', exchange: 'SMART', multiplier: 100,
    strikeStep: p('1'), tradingClass: null, session: 'eth',
    tickGrid: ETF_GRID, venueTickOverrides: {},
    tradeable: true, displayOrder: 2, color: '#8b5cf6', icon: '🕷️',
  },
  ES: {
    symbol: 'ES', name: 'E-mini S&P 500 Futures', type: 'future', exchange: 'CME', multiplier: 50,
    strikeStep: p('5'), tradingClass: 'ES', session: 'futures_24h',
    tickGrid: [
      { belowPx: p('5'), tick: p('0.05') }, { belowPx: p('20'), tick: p('0.10') },
      { belowPx: p('100'), tick: p('0.25') }, { belowPx: null, tick: p('0.50') },
    ],
    venueTickOverrides: { tastytrade: [{ belowPx: null, tick: p('0.25') }] },
    tradeable: true, displayOrder: 3,
    color: '#22c55e', icon: '📈',
  },
  NQ: {
    symbol: 'NQ', name: 'E-mini Nasdaq 100 Futures', type: 'future', exchange: 'CME', multiplier: 20,
    strikeStep: p('25'), tradingClass: 'NQ', session: 'futures_24h',
    tickGrid: [{ belowPx: p('100'), tick: p('0.05') }, { belowPx: null, tick: p('0.25') }],
    venueTickOverrides: { tastytrade: [{ belowPx: null, tick: p('0.25') }] },
    tradeable: true, displayOrder: 4,
    color: '#3b82f6', icon: '💻',
  },
  QQQ: {
    symbol: 'QQQ', name: 'Invesco QQQ Trust', type: 'etf', exchange: 'SMART', multiplier: 100,
    strikeStep: p('1'), tradingClass: null, session: 'eth',
    tickGrid: ETF_GRID, venueTickOverrides: {},
    tradeable: true, displayOrder: 5, color: '#ec4899', icon: '🔷',
  },
  IWM: {
    symbol: 'IWM', name: 'iShares Russell 2000 ETF', type: 'etf', exchange: 'SMART', multiplier: 100,
    strikeStep: p('1'), tradingClass: null, session: 'eth',
    tickGrid: ETF_GRID, venueTickOverrides: {},
    tradeable: true, displayOrder: 6, color: '#f97316', icon: '🦊',
  },
  VIX: {
    symbol: 'VIX', name: 'CBOE Volatility Index', type: 'index', exchange: 'CBOE', multiplier: 100,
    strikeStep: p('1'), tradingClass: null, session: 'rth',
    tickGrid: ETF_GRID, venueTickOverrides: {},
    tradeable: false, displayOrder: 99, color: '#d4a843', icon: '📊',
  },
}

/**
 * What the series registry says about each instrument's listing (11 §1). All V2.0 instruments are US
 * listings in USD, so `identityPrefix` is null: their ContractId text form is the unprefixed US
 * namespace, permanently (05 §1b). Adding a market is adding rows here, never changing code.
 */
interface Listing {
  market: string
  optionClass: string
  underlying: string
  exerciseStyle: 'european' | 'american'
  exchangeTz: string
  calendar: string
  cutoff: string
}

const FRONT_MONTH = '202612'

const LISTING: Record<string, Listing> = {
  SPX: { market: 'XCBO', optionClass: 'SPXW', underlying: 'SPX', exerciseStyle: 'european', exchangeTz: 'America/Chicago', calendar: 'CBOE_INDEX_OPTIONS', cutoff: '15:00' },
  SPY: { market: 'ARCX', optionClass: 'SPY', underlying: 'SPY', exerciseStyle: 'american', exchangeTz: 'America/New_York', calendar: 'US_EQUITY_OPTIONS', cutoff: '16:00' },
  ES: { market: 'XCME', optionClass: 'EW', underlying: `ES.${FRONT_MONTH}`, exerciseStyle: 'american', exchangeTz: 'America/Chicago', calendar: 'CME_EQUITY_FUTURES', cutoff: '15:00' },
  NQ: { market: 'XCME', optionClass: 'QN1', underlying: `NQ.${FRONT_MONTH}`, exerciseStyle: 'american', exchangeTz: 'America/Chicago', calendar: 'CME_EQUITY_FUTURES', cutoff: '15:00' },
  QQQ: { market: 'XNAS', optionClass: 'QQQ', underlying: 'QQQ', exerciseStyle: 'american', exchangeTz: 'America/New_York', calendar: 'US_EQUITY_OPTIONS', cutoff: '16:00' },
  IWM: { market: 'ARCX', optionClass: 'IWM', underlying: 'IWM', exerciseStyle: 'american', exchangeTz: 'America/New_York', calendar: 'US_EQUITY_OPTIONS', cutoff: '16:00' },
  VIX: { market: 'XCBO', optionClass: 'VIX', underlying: 'VIX', exerciseStyle: 'european', exchangeTz: 'America/Chicago', calendar: 'CBOE_INDEX_OPTIONS', cutoff: '15:00' },
}

function withListing(base: Base): Instrument {
  const l = LISTING[base.symbol]
  if (!l) throw new Error(`no listing record for ${base.symbol}`)
  return {
    ...base, market: l.market, identityPrefix: null, currency: 'USD', optionClass: l.optionClass, underlying: l.underlying,
    lotSize: 1, exerciseStyle: l.exerciseStyle, exchangeTz: l.exchangeTz, calendar: l.calendar,
    expiryCutoff: { clock: l.cutoff, timeZone: l.exchangeTz },
  }
}

export const INSTRUMENTS: Record<string, Instrument> = Object.fromEntries(Object.entries(BASE).map(([k, v]) => [k, withListing(v)]))

/** Tradeable instruments in display order: SPX, SPY, ES, NQ, QQQ, IWM (REQ-G-004). */
export const TRADEABLE = Object.values(INSTRUMENTS)
  .filter((i) => i.tradeable)
  .sort((a, b) => a.displayOrder - b.displayOrder)

export function instrument(symbol: string) {
  const i = INSTRUMENTS[symbol]
  if (!i) throw new Error(`unknown instrument ${symbol}`)
  return i
}
