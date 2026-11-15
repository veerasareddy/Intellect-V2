/**
 * The UI's trading instrument — one resolver for every page.
 *
 * The configured `trade_preference` (Manual page / Config → Options) is the
 * trading instrument. Pages read it from the backend, cache it in
 * localStorage for an instant first paint, and follow switches made anywhere.
 *
 * `active_instrument` (the engine's after-hours target) is NOT the trading
 * instrument for display; the Manual page shows it only as an override badge.
 */
import { fetchPreferredInstrument } from '../services/manualOrdersApi'

export const PREFERRED_INSTRUMENT_KEY = 'intellect_preferred_instrument'

/**
 * Read the backend's trading instrument; cache it and hand it to `apply`.
 * When the backend cannot answer, nothing is applied or cached — the page
 * keeps the instrument it already shows. Returns the full response (or null)
 * so a caller can also read `active_instrument`.
 */
export async function syncTradingInstrument(
  apply: (symbol: string) => void,
): Promise<{ instrument: string; active_instrument: string } | null> {
  let pref: { instrument: string; active_instrument: string } | null = null
  try {
    pref = await fetchPreferredInstrument()
  } catch { return null }
  if (!pref || !pref.instrument) return null
  const sym = pref.instrument.toUpperCase()
  try { localStorage.setItem(PREFERRED_INSTRUMENT_KEY, sym) } catch { /* ignore */ }
  apply(sym)
  return pref
}
