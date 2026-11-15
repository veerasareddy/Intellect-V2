/**
 * Format contract display consistently across all UI pages.
 * 
 * Priority:
 *   1. Build from parts: symbol + right + strike → "ES P7400" (clean, human-readable)
 *   2. local_symbol (IBKR native format like "E4CJ6 C7145") — fallback
 *   3. contract_symbol (lifecycle DB format like "ES 260422 C7180") — fallback
 * 
 * Usage:
 *   import { formatContract } from '@/utils/formatContract'
 *   const display = formatContract({ symbol: 'ES', right: 'P', strike: 7400 })
 *   // → "ES P7400"
 */

function trimStrike(s: string): string {
  return s.replace(/000$/, '')
}

export function formatContract(row: {
  local_symbol?: string | null
  symbol?: string | null
  right?: string | null
  strike?: number | string | null
  contract_symbol?: string | null
}): string {
  // 1. PRIORITY: Clean human-readable format when we have all parts
  const sym = row.symbol || ''
  const right = row.right ? String(row.right).charAt(0).toUpperCase() : ''
  const strike = row.strike ? String(Math.round(Number(row.strike))) : ''
  if (sym && right && strike) {
    return `${sym} ${right}${strike}`
  }
  // 2. Fallback: local_symbol (IBKR native format)
  if (row.local_symbol && row.local_symbol !== row.symbol) {
    return trimStrike(row.local_symbol)
  }
  // 3. Fallback: contract_symbol if it has more info than just symbol
  if (row.contract_symbol && row.contract_symbol.length > (sym.length || 0) + 2) {
    return trimStrike(row.contract_symbol)
  }
  return trimStrike(sym || '?')
}
