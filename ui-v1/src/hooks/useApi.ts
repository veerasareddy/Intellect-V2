import { useQuery } from '@tanstack/react-query'
import { usePageActive } from './usePageActive'
import { useLiveStore } from '../store/liveStore'

const FETCH_TIMEOUT_MS = 5_000

/**
 * Returns true when the /ws/live rail is connected.
 * Used to suppress REST polling on pages that receive data via WS (REQ-L3).
 */
export function useWsLive(): boolean {
  return useLiveStore((s) => s.connections['live-rail'] === 'connected')
}

async function fetchJson<T>(path: string): Promise<T> {
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), FETCH_TIMEOUT_MS)
  try {
    const res = await fetch(path, {
      cache: 'no-store',
      headers: { 'Content-Type': 'application/json' },
      signal: controller.signal,
    })
    if (!res.ok) throw new Error(`HTTP ${res.status}`)
    return res.json()
  } finally {
    clearTimeout(timer)
  }
}

export function useFastQuery<T>(key: unknown[], fn: () => Promise<T>, ms: number, opts?: { wsLive?: boolean }) {
  const isPageActive = usePageActive()
  // REQ-L3: Disable REST polls when WebSocket is confirmed live.
  // Polling only activates when page is visible AND WS is not live (fallback mode).
  const polling = opts?.wsLive ? false : (isPageActive ? ms : false)
  return useQuery({
    queryKey: key,
    queryFn: fn,
    // Pause polling when page is hidden (keep-alive pattern).
    // Returns false to disable, or ms to enable.
    refetchInterval: polling,
    // Keep data fresh for the full poll interval so page re-mounts show
    // cached data instantly (no loading flash on page switch)
    staleTime: ms,
    // Keep cached data available for 60s after becoming inactive so returning
    // to a page renders previously-fetched data immediately
    gcTime: 60_000,
  })
}

export function useApi<T>(key: unknown[], path: string, ms = 5000) {
  return useFastQuery<T>(key, () => fetchJson<T>(path), ms)
}
