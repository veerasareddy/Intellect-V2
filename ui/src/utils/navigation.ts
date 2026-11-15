/**
 * Navigation utilities for the consolidated 5-destination layout.
 *
 * Internal navigation uses hash path + hash params exclusively.
 * External-entry query params (?trade=, ?candidate=) are normalized
 * into canonical hash form on load.
 */

/**
 * Build a href that navigates to the Trade Center Story tab for a given trade.
 * Format: #trade-center?tab=story&trade={tradeId}
 */
export function buildTradePageHref(tradeId: string): string {
  return `#trade-center?tab=story&trade=${encodeURIComponent(tradeId)}`
}

/**
 * Build a href for a candidate story.
 * Format: #trade-center?tab=story&candidate={candidateRef}
 */
export function buildCandidatePageHref(candidateRef: string): string {
  return `#trade-center?tab=story&candidate=${encodeURIComponent(candidateRef)}`
}

/** Parse hash params from a hash string like "#trade-center?tab=story&trade=abc" */
export function parseHashParams(hash: string): URLSearchParams {
  const qIdx = hash.indexOf('?')
  if (qIdx === -1) return new URLSearchParams()
  return new URLSearchParams(hash.slice(qIdx + 1))
}

/** Extract the page key portion from a hash (before any ?) */
export function extractPageKey(hash: string): string {
  const clean = hash.replace(/^#/, '')
  const qIdx = clean.indexOf('?')
  return qIdx === -1 ? clean : clean.slice(0, qIdx)
}

// ── Legacy compatibility aliases ──
// PositionsPage still uses buildTradeAlertsHref. Keep until callers are updated.

/** @deprecated Use buildTradePageHref instead */
export function buildTradeAlertsHref(tradeId: string): string {
  return buildTradePageHref(tradeId)
}

/** @deprecated Use buildTradePageHref instead */
export function buildTradeWatchdogHref(tradeId: string): string {
  return buildTradePageHref(tradeId)
}
