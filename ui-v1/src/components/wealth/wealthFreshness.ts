/**
 * Wealth snapshot freshness — the page applies the backend's ONE rule.
 *
 * The backend (modules/wealth_model/wealth_refresher.py) owns the thresholds,
 * derived from the publish interval, and sends them as stale_after_sec /
 * offline_after_sec. This helper only applies them on the page's own clock so
 * a stall shows up between polls. It keeps no thresholds of its own: a page-
 * private 5/30/120 s rule showed "🔴 STALE" for half of every minute on a
 * healthy system (2026-10-27).
 */

export type WealthFreshnessState = 'live' | 'stale' | 'offline'

export interface WealthFreshnessRule {
  status?: string | null
  stale_after_sec?: number | null
  offline_after_sec?: number | null
}

export interface WealthFreshness {
  state: WealthFreshnessState
  label: string
  color: string
}

const LOOK: Record<WealthFreshnessState, { label: string; color: string }> = {
  live: { label: '🟢 LIVE', color: '#4ade80' },
  stale: { label: '🔴 STALE', color: '#f87171' },
  offline: { label: '⚫ OFFLINE', color: '#64748b' },
}

const make = (state: WealthFreshnessState): WealthFreshness => ({ state, ...LOOK[state] })

export function wealthFreshness(
  generatedAt: string | null | undefined,
  nowMs: number,
  rule: WealthFreshnessRule | null | undefined,
): WealthFreshness {
  const status = rule?.status ?? null
  // The backend knows things the clock cannot (runtime down, degraded source).
  if (status && status !== 'live' && status !== 'stale') return make('offline')
  if (!generatedAt) return make('offline')
  const genMs = new Date(generatedAt).getTime()
  if (!Number.isFinite(genMs)) return make('offline')

  const staleAfter = rule?.stale_after_sec
  const offlineAfter = rule?.offline_after_sec
  if (typeof staleAfter !== 'number' || typeof offlineAfter !== 'number') {
    // No thresholds: show the backend's own verdict, never invent one.
    return make(status === 'stale' ? 'stale' : status === 'live' ? 'live' : 'offline')
  }
  const ageSec = Math.max(0, (nowMs - genMs) / 1000)
  if (ageSec > offlineAfter) return make('offline')
  if (ageSec > staleAfter) return make('stale')
  return make('live')
}
