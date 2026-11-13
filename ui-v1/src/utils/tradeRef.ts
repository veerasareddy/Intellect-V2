/**
 * Unified trade reference formatter.
 *
 * Use this everywhere to display the visible Trade# badge.
 * Never use row index, legacy trade_num, or page-local numbering.
 *
 * Display: #session_trade_num (e.g. #33)
 * Navigate: by trade_id (canonical internal key)
 */

export interface TradeRefSource {
  session_trade_num?: number | null
  trade_id?: string | null
  environment?: string | null
}

/**
 * Format the visible trade reference label.
 * Returns "#33" from session_trade_num, or short trade_id as fallback.
 */
export function formatTradeRef(t: TradeRefSource): string {
  if (t.session_trade_num != null && t.session_trade_num !== 0) {
    return `#${t.session_trade_num}`
  }
  // Fallback: short suffix of trade_id
  const tid = t.trade_id || ''
  if (tid) {
    const parts = tid.split('-')
    const suffix = parts[parts.length - 1]
    return suffix?.length >= 6 ? `#${suffix.slice(0, 8)}` : `#${tid.slice(-8)}`
  }
  return '—'
}

/**
 * Format the environment badge text.
 */
export function formatTradeEnv(t: TradeRefSource): string {
  return (t.environment || 'paper').toUpperCase()
}
