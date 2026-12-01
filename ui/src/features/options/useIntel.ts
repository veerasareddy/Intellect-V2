import { useCallback } from 'react'
import { fetchIntel, type Intel } from '@/data/intel'
import { fetchOptionReadiness, type OptionReadiness } from '@/data/system'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 5000
const READINESS_MS = 10_000
/** The intelligence of one instrument (the focus when none is named), refreshed every five seconds. Naming another instrument fetches at once. */
export function useIntel(symbol: string | null): Feed<Intel> {
  const load = useCallback(async () => mapResult(await fetchIntel(symbol), (i) => i), [symbol])
  return useFeed(load, POLL_MS, usePageActive())
}
/** How many strikes of the instrument have the history the gates need, refreshed every ten seconds. */
export function useQuality(symbol: string | null): Feed<OptionReadiness> {
  const load = useCallback(async () => mapResult(await fetchOptionReadiness(symbol ?? undefined), (r) => r), [symbol])
  return useFeed(load, READINESS_MS, usePageActive())
}
