// Instrument registry seed (11-market-data §1), SPX first. Values from V1
// backend/app/core/instrument_migration.py, reordered per the operator's test order.
import type { Instrument } from '../../contract/instrument'
import { parsePx as p } from '../../contract/money'

const ETF_GRID = [{ belowPx: null, tick: p('0.01') }]

export const INSTRUMENTS: Record<string, Instrument> = {
  SPX: {
    symbol: 'SPX', name: 'S&P 500 Index', type: 'index', exchange: 'CBOE', multiplier: 100,
    strikeStep: p('5'), tradingClass: 'SPXW', session: 'rth', expiryCutoffEt: '16:00',
    tickGrid: [{ belowPx: p('3'), tick: p('0.05') }, { belowPx: null, tick: p('0.10') }],
    venueTickOverrides: {}, dataVenue: 'tastytrade', executionVenue: 'ibkr', tradeable: true,
    displayOrder: 1, color: '#c9a84c', icon: '🏛️',
  },
  SPY: {
    symbol: 'SPY', name: 'SPDR S&P 500 ETF', type: 'etf', exchange: 'SMART', multiplier: 100,
    strikeStep: p('1'), tradingClass: null, session: 'eth', expiryCutoffEt: '16:00',
    tickGrid: ETF_GRID, venueTickOverrides: {}, dataVenue: 'tastytrade', executionVenue: 'ibkr',
    tradeable: true, displayOrder: 2, color: '#8b5cf6', icon: '🕷️',
  },
  ES: {
    symbol: 'ES', name: 'E-mini S&P 500 Futures', type: 'future', exchange: 'CME', multiplier: 50,
    strikeStep: p('5'), tradingClass: 'ES', session: 'futures_24h', expiryCutoffEt: '16:00',
    tickGrid: [
      { belowPx: p('5'), tick: p('0.05') }, { belowPx: p('20'), tick: p('0.10') },
      { belowPx: p('100'), tick: p('0.25') }, { belowPx: null, tick: p('0.50') },
    ],
    venueTickOverrides: { tastytrade: [{ belowPx: null, tick: p('0.25') }] },
    dataVenue: 'tastytrade', executionVenue: 'ibkr', tradeable: true, displayOrder: 3,
    color: '#22c55e', icon: '📈',
  },
  NQ: {
    symbol: 'NQ', name: 'E-mini Nasdaq 100 Futures', type: 'future', exchange: 'CME', multiplier: 20,
    strikeStep: p('25'), tradingClass: 'NQ', session: 'futures_24h', expiryCutoffEt: '16:00',
    tickGrid: [{ belowPx: p('100'), tick: p('0.05') }, { belowPx: null, tick: p('0.25') }],
    venueTickOverrides: { tastytrade: [{ belowPx: null, tick: p('0.25') }] },
    dataVenue: 'tastytrade', executionVenue: 'ibkr', tradeable: true, displayOrder: 4,
    color: '#3b82f6', icon: '💻',
  },
  QQQ: {
    symbol: 'QQQ', name: 'Invesco QQQ Trust', type: 'etf', exchange: 'SMART', multiplier: 100,
    strikeStep: p('1'), tradingClass: null, session: 'eth', expiryCutoffEt: '16:00',
    tickGrid: ETF_GRID, venueTickOverrides: {}, dataVenue: 'tastytrade', executionVenue: 'ibkr',
    tradeable: true, displayOrder: 5, color: '#ec4899', icon: '🔷',
  },
  IWM: {
    symbol: 'IWM', name: 'iShares Russell 2000 ETF', type: 'etf', exchange: 'SMART', multiplier: 100,
    strikeStep: p('1'), tradingClass: null, session: 'eth', expiryCutoffEt: '16:00',
    tickGrid: ETF_GRID, venueTickOverrides: {}, dataVenue: 'tastytrade', executionVenue: 'ibkr',
    tradeable: true, displayOrder: 6, color: '#f97316', icon: '🦊',
  },
  VIX: {
    symbol: 'VIX', name: 'CBOE Volatility Index', type: 'index', exchange: 'CBOE', multiplier: 100,
    strikeStep: p('1'), tradingClass: null, session: 'rth', expiryCutoffEt: '16:00',
    tickGrid: ETF_GRID, venueTickOverrides: {}, dataVenue: 'tastytrade', executionVenue: 'ibkr',
    tradeable: false, displayOrder: 99, color: '#d4a843', icon: '📊',
  },
}

/** Tradeable instruments in display order: SPX, SPY, ES, NQ, QQQ, IWM (REQ-G-004). */
export const TRADEABLE = Object.values(INSTRUMENTS)
  .filter((i) => i.tradeable)
  .sort((a, b) => a.displayOrder - b.displayOrder)

export function instrument(symbol: string) {
  const i = INSTRUMENTS[symbol]
  if (!i) throw new Error(`unknown instrument ${symbol}`)
  return i
}
