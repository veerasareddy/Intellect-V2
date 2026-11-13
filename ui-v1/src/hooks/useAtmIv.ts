/**
 * useAtmIv — canonical ATM implied volatility hook.
 *
 * Single source of truth for Δ50 call/put IV for any instrument.
 * Used by ManualOrdersPage (via live WS snapshot) and HealthPage (via
 * periodic REST poll). Both consumers share this one hook — no duplicate
 * IV derivation anywhere.
 *
 * Design:
 *   - When a live `snapshot` is supplied (ManualOrdersPage has one from WS),
 *     the hook reads `is_atm: true` rows directly — zero extra fetches.
 *   - When no snapshot is supplied (HealthPage), it polls the REST endpoint
 *     every `pollIntervalMs` (default 10s) — Health page just needs ambient
 *     context, not live ticks.
 *   - Returns { callIv, putIv, ageMs, stale } — ready to render.
 */

import { useState, useEffect, useRef } from 'react'
import type { DeltaLadderSnapshot } from '../types/manual-orders'
import { fetchDeltaLadder } from '../services/manualOrdersApi'

export interface AtmIvResult {
  callIv: number | null   // Δ50 call IV as a fraction (0.82 = 82%)
  putIv: number | null    // Δ50 put IV as a fraction (0.81 = 81%)
  ageMs: number | null    // max greeks_age_ms across the two ATM rows
  stale: boolean          // true when ageMs > 5000 or data is absent
  loading: boolean
}

function extractAtmIv(snapshot: DeltaLadderSnapshot): Omit<AtmIvResult, 'loading'> {
  const atmCall = snapshot.calls?.find(r => r.is_atm) ?? null
  const atmPut  = snapshot.puts?.find(r => r.is_atm) ?? null

  const callIv = atmCall?.iv ?? null
  const putIv  = atmPut?.iv ?? null

  const ages = [atmCall?.greeks_age_ms, atmPut?.greeks_age_ms].filter(
    (a): a is number => typeof a === 'number',
  )
  const ageMs = ages.length > 0 ? Math.max(...ages) : null
  const stale = !callIv && !putIv ? true : (ageMs != null ? ageMs > 5000 : false)

  return { callIv, putIv, ageMs, stale }
}

/**
 * useAtmIv
 *
 * @param symbol   Instrument symbol — e.g. "SPX", "ES"
 * @param snapshot Optional live snapshot from useDeltaLadderWS. When provided
 *                 the hook is pure-derived (no fetch, no interval).
 * @param pollIntervalMs How often to re-fetch when polling (no snapshot).
 *                       Default 10 000ms. Pass 0 to disable polling.
 */
export function useAtmIv(
  symbol: string,
  snapshot?: DeltaLadderSnapshot | null,
  pollIntervalMs = 10_000,
): AtmIvResult {
  const [result, setResult] = useState<AtmIvResult>({
    callIv: null, putIv: null, ageMs: null, stale: true, loading: true,
  })
  const mountedRef = useRef(true)

  // ── Path A: live snapshot supplied (ManualOrdersPage) ─────────────────
  useEffect(() => {
    if (!snapshot) return
    const derived = extractAtmIv(snapshot)
    setResult({ ...derived, loading: false })
  }, [snapshot])

  // ── Path B: no snapshot — poll REST (HealthPage) ──────────────────────
  useEffect(() => {
    if (snapshot !== undefined) return  // snapshot path owns it
    if (!symbol) return

    mountedRef.current = true

    const poll = async () => {
      try {
        const snap = await fetchDeltaLadder(symbol)
        if (!mountedRef.current) return
        const derived = extractAtmIv(snap)
        setResult({ ...derived, loading: false })
      } catch {
        if (!mountedRef.current) return
        setResult(prev => ({ ...prev, loading: false, stale: true }))
      }
    }

    void poll()  // immediate
    if (pollIntervalMs <= 0) return
    const id = setInterval(poll, pollIntervalMs)
    return () => {
      mountedRef.current = false
      clearInterval(id)
    }
  }, [symbol, snapshot, pollIntervalMs])

  return result
}
