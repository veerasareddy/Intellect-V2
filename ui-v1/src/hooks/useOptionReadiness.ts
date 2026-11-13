/**
 * useOptionReadiness — wraps GET /api/health/option-readiness
 *
 * Polls every 30 seconds (same cadence as Moxy aggregate — no extra load).
 * Returns the extended OptionReadinessResponse including the 5 VOG/Moxy
 * transparency fields added in Task 0.
 *
 * Used exclusively by the Options Intelligence page:
 *   - OptionDataQualityPanel (circle gauge, strike breakdown, VOG status)
 *   - MasterSignalStrip (data-quality inline bar + warning when <50%)
 *
 * The page uses this hook only — it does NOT call getOptionReadiness() directly.
 *
 * @author  Veera Sareddy
 * @product Intellect FinLab
 */
import type { OptionReadinessResponse } from '../services/api'
import { useApi } from './useApi'

export function useOptionReadiness(symbol: string | null) {
  return useApi<OptionReadinessResponse>(
    ['option-readiness', symbol ?? '__none__'],
    symbol ? `/api/health/option-readiness?symbol=${encodeURIComponent(symbol)}` : '/api/health/option-readiness',
    30_000,
  )
}
