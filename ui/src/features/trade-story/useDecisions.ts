import { useCallback, useEffect, useState } from 'react'
import { fetchDecision, fetchDecisions, fetchScanners, fetchTape, type Decision, type Scanner, type TapeRow } from '@/data/decisions'
import { usePageActive } from '@/shared/usePageActive'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
const POLL_MS = 3000
export function useScanners(active: boolean): Feed<readonly Scanner[]> {
  const load = useCallback(async () => mapResult(await fetchScanners(), (d) => d.scanners), [])
  return useFeed(load, POLL_MS, usePageActive() && active)
}
export function useTape(active: boolean): Feed<readonly TapeRow[]> {
  const load = useCallback(async () => mapResult(await fetchTape(), (d) => d.tape), [])
  return useFeed(load, POLL_MS, usePageActive() && active)
}
export function useDecisionLog(active: boolean): Feed<readonly Decision[]> {
  const load = useCallback(async () => mapResult(await fetchDecisions(), (d) => d.decisions), [])
  return useFeed(load, POLL_MS, usePageActive() && active)
}
type Detail = { readonly state: 'loading' } | { readonly state: 'failed' } | { readonly state: 'ready'; readonly decision: Decision }
/** One decision, fetched when an id is chosen. A decision never changes once recorded, so it is read once. */
export function useDecisionDetail(id: string | null): Detail {
  const [detail, setDetail] = useState<{ id: string; value: Detail } | null>(null)
  useEffect(() => {
    if (id === null) return
    let alive = true
    void fetchDecision(id).then((r) => { if (alive) setDetail({ id, value: r.ok ? { state: 'ready', decision: r.data.decision } : { state: 'failed' } }) })
    return () => { alive = false }
  }, [id])
  return detail !== null && detail.id === id ? detail.value : { state: 'loading' }
}
