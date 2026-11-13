/**
 * Manual-page position freshness — pure helpers (unit-tested).
 *
 * WHY (operator report, 2026-10-26, SPX 7715C M4BC7AA1C)
 * The positions strip kept showing prices that had stopped updating:
 *   1. When /ws/orders reported no IBKR positions (broker offline / feed gap),
 *      the 2 s "connectivity blip" retention re-armed on every empty frame,
 *      so the last rows and their frozen bids stayed on screen indefinitely.
 *   2. Nothing on the row said how old the price was. The server now sends
 *      quote_age_sec / quote_stale (app.core.quote_freshness); the row shows it.
 */

/** How long IBKR rows survive an unconfirmed empty frame (a connectivity blip). */
export const POSITION_RETENTION_MS = 2000

export interface Retention<T> {
  rows: T[]
  since: number
}

/**
 * An empty IBKR frame arrived without a confirmed fill/close.
 * Keep the previous rows for at most POSITION_RETENTION_MS from the FIRST
 * empty frame of the episode, then accept the empty state.
 *
 * Returns the rows to show (`null` = show the incoming empty set) and the
 * retention state to store.
 */
export function resolveEmptyIbkrFrame<T>(
  prev: T[],
  retention: Retention<T> | null,
  now: number,
  windowMs: number = POSITION_RETENTION_MS,
): { show: T[] | null; retention: Retention<T> | null } {
  if (!retention) {
    return { show: prev, retention: { rows: prev, since: now } }
  }
  if (now - retention.since < windowMs) {
    return { show: retention.rows, retention }
  }
  return { show: null, retention: null }
}

interface QuoteFields {
  quote_age_sec?: number | null
  quote_stale?: boolean | null
}

/** "" when fresh or unknown; otherwise a short age label, e.g. "STALE 2m". */
export function staleQuoteLabel(p: QuoteFields): string {
  if (p.quote_stale !== true) return ''
  const age = p.quote_age_sec
  if (age == null || !Number.isFinite(age)) return 'STALE'
  if (age < 60) return `STALE ${Math.round(age)}s`
  if (age < 3600) return `STALE ${Math.floor(age / 60)}m`
  return `STALE ${Math.floor(age / 3600)}h`
}

interface RowFields extends QuoteFields {
  con_id?: unknown
  bid?: number | null
  ask?: number | null
  current_price?: number | null
  quantity?: number | null
  unrealized_pnl_dollars?: number | null
  uncovered_qty?: number | null
}

/** True when a position row must re-render (anti-flicker comparison). */
export function positionRowChanged(n: RowFields, p: RowFields): boolean {
  return (
    n.con_id !== p.con_id || n.bid !== p.bid || n.ask !== p.ask ||
    n.current_price !== p.current_price || n.quantity !== p.quantity ||
    n.unrealized_pnl_dollars !== p.unrealized_pnl_dollars ||
    (n.uncovered_qty ?? 0) !== (p.uncovered_qty ?? 0) ||
    // A price going stale (or recovering) must repaint even if it did not move.
    (n.quote_stale ?? null) !== (p.quote_stale ?? null) ||
    staleQuoteLabel(n) !== staleQuoteLabel(p)
  )
}
