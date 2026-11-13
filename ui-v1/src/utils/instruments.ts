/**
 * Instrument-level constants and helpers.
 *
 * Single source of truth for per-instrument multipliers and any other
 * contract-level metadata used across the UI.
 *
 * Usage:
 *   import { getMultiplier, CONTRACT_MULTIPLIERS } from '@/utils/instruments'
 *   const mult = getMultiplier('ES')   // 50
 *   const mult = getMultiplier('SPX')  // 100
 */

/** Contract multipliers ($ per point per contract) */
export const CONTRACT_MULTIPLIERS: Record<string, number> = {
  ES:  50,   // E-mini S&P 500 futures options
  MES: 5,    // Micro E-mini S&P 500
  NQ:  20,   // E-mini Nasdaq-100 futures options
  MNQ: 2,    // Micro E-mini Nasdaq-100
  SPX: 100,  // S&P 500 index options (cash-settled)
  SPY: 100,  // SPDR S&P 500 ETF options
  QQQ: 100,  // Invesco QQQ ETF options
  IWM: 100,  // iShares Russell 2000 ETF options
  TQQQ: 100, // ProShares UltraPro QQQ ETF options
  GLD: 100,  // SPDR Gold Shares ETF options
  VIX: 100,  // CBOE Volatility Index options
}

/**
 * Margin multipliers for position sizing on futures options.
 * Brokers (especially Tastytrade) require buying power well above just the
 * option premium for futures options. This factor is applied when calculating
 * max contracts so the system doesn't over-size and get margin-rejected.
 *
 * Factor meaning: effective cost per contract = price × CONTRACT_MULTIPLIER × MARGIN_FACTOR
 * e.g. ES: $2.00 × 50 × 2 = $200 effective cost → fits 6 contracts in $1200
 */
export const MARGIN_SIZING_FACTOR: Record<string, number> = {
  ES:  2,    // Tastytrade requires ~2x premium as buying power for ES options
  MES: 2,    // Micro E-mini — same margin treatment
  NQ:  2,    // E-mini Nasdaq-100 futures options
  MNQ: 2,    // Micro E-mini Nasdaq-100
}

/** Return the margin sizing factor for a symbol (1 = no extra margin needed) */
export function getMarginFactor(symbol: string): number {
  return MARGIN_SIZING_FACTOR[symbol.toUpperCase()] ?? 1
}

/**
 * Return the contract multiplier for a given instrument symbol.
 * Falls back to 100 (standard equity/index option) for unknown symbols.
 */
export function getMultiplier(symbol: string): number {
  return CONTRACT_MULTIPLIERS[symbol.toUpperCase()] ?? 100
}

/**
 * Calculate the notional cost of a position.
 *   cost = quantity × price × multiplier
 */
export function calcCost(quantity: number, price: number, symbol: string): number {
  return quantity * price * getMultiplier(symbol)
}

/**
 * Calculate the maximum number of contracts that fit within a capital limit.
 *   qty = floor(capital / (price × multiplier × marginFactor))
 * The margin factor accounts for brokers (e.g. Tastytrade) requiring more
 * buying power than just the option premium for futures options.
 * For IBKR and all other brokers, no extra margin is applied (factor = 1).
 * Always returns at least 1.
 */
export function calcMaxContracts(capital: number, price: number, symbol: string, broker?: string): number {
  // Tastytrade requires ~2x premium as buying power for ES/NQ futures options.
  // IBKR and all other brokers: no extra margin factor (standard option premium).
  const isTastytrade = broker?.toLowerCase() === 'tastytrade' || broker?.toLowerCase() === 'tasty'
  const marginFactor = isTastytrade ? (MARGIN_SIZING_FACTOR[symbol.toUpperCase()] ?? 1) : 1
  const cost = price * getMultiplier(symbol) * marginFactor
  if (cost <= 0) return 1
  return Math.max(1, Math.floor(capital / cost))
}
