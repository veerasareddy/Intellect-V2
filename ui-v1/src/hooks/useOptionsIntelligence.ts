/**
 * useOptionsIntelligence — wraps GET /api/options/intelligence/{symbol}
 *
 * Polls every 30 seconds. Returns IV regime data for the active instrument:
 *   atm_iv_call, atm_iv_put, atm_iv_avg — from option_selection_inspector
 *   hv_20d      — 20-day historical volatility from underlying daily bars
 *   iv_hv_ratio — atm_iv_avg / hv_20d
 *   iv_rank_pct — null in Phase 1 (no persisted IV time series yet)
 *   data_age_ms — freshness of the greeks data
 *   data_source — 'ibkr' | 'dxfeed' | 'unknown'
 *
 * Used by IvRegimeCard on the Options Intelligence page.
 *
 * @author  Veera Sareddy
 * @product Intellect FinLab
 */
import { useApi } from './useApi'

export interface OptionsIntelligenceData {
  status: 'ok' | 'warming'
  symbol: string
  atm_iv_call:  number | null
  atm_iv_put:   number | null
  atm_iv_avg:   number | null
  iv_rank_pct:  number | null   // null in Phase 1
  hv_20d:       number | null
  iv_hv_ratio:  number | null
  data_age_ms:  number | null
  data_source:  'ibkr' | 'dxfeed' | 'unknown'
}

export function useOptionsIntelligence(symbol: string | null) {
  return useApi<OptionsIntelligenceData>(
    ['options-intelligence', symbol ?? '__none__'],
    symbol ? `/api/options/intelligence/${encodeURIComponent(symbol)}` : '/api/options/intelligence/SPX',
    30_000,
  )
}
