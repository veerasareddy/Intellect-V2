/**
 * Broker badge — the single authority for the "Brk" column.
 *
 * THE DEFECT THIS REPLACES
 * ------------------------
 * Six call sites each carried this ternary inline:
 *
 *   t.broker === 'tastytrade' ? 'TT' : t.broker === 'tradier' ? 'TR'
 *     : t.broker === 'schwab' ? 'SCH' : 'IB'
 *
 * Two things are wrong with it.
 *
 * 1. CASE. The API emits the value upper-cased
 *    (`views_portfolio_risk.py`: `(t.get("execution_broker") or ...).upper()`),
 *    so `'TASTYTRADE' === 'tastytrade'` is false and every comparison misses.
 *
 * 2. The fallback. Missing every comparison lands on a hardcoded `'IB'`, so a
 *    Tastytrade trade rendered as `IB` — the first non-IBKR trade ever closed on
 *    this platform, labelled as the wrong broker. `'IB'` there does not mean
 *    "this is IBKR", it means "I did not recognise the value", and writing an
 *    unknown as a confident specific answer is the same fail-shape as `[]`
 *    meaning "flat" and a missing fill side defaulting to BUY.
 *
 * An unrecognised broker now renders as `—`. If the platform gains a broker and
 * this map is not updated, the column says "unknown" instead of lying.
 */

const BROKER_BADGES: Record<string, string> = {
  ibkr: 'IB',
  ib: 'IB',
  interactivebrokers: 'IB',
  tastytrade: 'TT',
  tasty: 'TT',
  tradier: 'TRD',
  schwab: 'SHC',
}

/** Short badge for a broker identifier, case- and spelling-tolerant.
 *
 * WHY THE FALLBACK IS 'IB' NOW, NOT '—'
 * ────────────────────────────────────────
 * IBKR items (positions and orders) never set the `broker` field explicitly —
 * they come from the WS with `broker: undefined`.  The previous fallback of
 * `'—'` was intended to flag unknown brokers, but in practice it flagged
 * every single IBKR row because they legitimately don't carry the field.
 *
 * The correct fix at the source would be for the WS normalizer to always
 * emit `broker: 'ibkr'` for IBKR items.  Until that lands across all code
 * paths, we apply the conservative fallback here: when the broker field is
 * absent (undefined/null/empty), assume IBKR — because IBKR is the only
 * broker that omits the field.  Non-IBKR brokers (Tastytrade, Tradier,
 * Schwab) always receive an explicit `broker` value from their own
 * adapter paths.
 *
 * If a new broker is added without setting the field, it will show 'IB'
 * here — a wrong label is visible and fixable. '—' was invisible.
 */
export function brokerBadge(broker: string | null | undefined): string {
  const key = String(broker ?? '').trim().toLowerCase()
  if (!key) return 'IB'   // undefined/null/empty → IBKR (only broker that omits the field)
  return BROKER_BADGES[key] ?? '?'  // unrecognised broker → '?' so it's visible, not silent
}
