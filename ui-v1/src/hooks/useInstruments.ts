/**
 * useInstruments — Shared hook for instrument registry data.
 *
 * Fetches the instrument list from the backend API and provides
 * filtered selectors for common use cases. Uses TanStack Query with
 * a 60-second stale time so all components share a single cache entry.
 *
 * Auto-invalidates when backend emits "instruments_changed" via WebSocket.
 *
 * Usage:
 *   const { data, isLoading } = useInstruments()
 *   const tradeable = data?.tradeable ?? []
 *   const scannable = data?.scannable ?? []
 */

import { useEffect } from 'react'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { apiUrl } from '../config'
import { useLiveStore } from '../store/liveStore'
import type { InstrumentDef, InstrumentsResponse, InstrumentCreatePayload, InstrumentUpdatePayload } from '../types/instruments'

// ── Fetch ────────────────────────────────────────────────────────────────────

async function fetchInstruments(includeDisabled = false): Promise<InstrumentDef[]> {
  const params = includeDisabled ? '?include_disabled=true' : ''
  const res = await fetch(apiUrl(`/api/config/instruments${params}`), {
    cache: 'no-store',
    headers: { 'Content-Type': 'application/json' },
  })
  if (!res.ok) throw new Error(`Failed to fetch instruments: HTTP ${res.status}`)
  const json: InstrumentsResponse = await res.json()
  return json.data.instruments
}

// ── Query Hook ───────────────────────────────────────────────────────────────

export interface UseInstrumentsResult {
  /** All enabled instruments sorted by display_order */
  instruments: InstrumentDef[]
  /** Instruments that can be set as trade_preference (tradeable=true) */
  tradeable: InstrumentDef[]
  /** Instruments included in scanner/bar_cache universe (scannable=true) */
  scannable: InstrumentDef[]
  /** All enabled instruments */
  allEnabled: InstrumentDef[]
  /** Loading state */
  isLoading: boolean
  /** Error if fetch failed */
  error: Error | null
  /** Refetch instruments */
  refetch: () => void
}

export function useInstruments(): UseInstrumentsResult {
  const qc = useQueryClient()
  const systemEvents = useLiveStore((s) => s.systemEvents)

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['instruments'],
    queryFn: () => fetchInstruments(),
    staleTime: 60_000,
    refetchOnWindowFocus: false,
  })

  // Auto-invalidate when backend emits "instruments_changed" via WebSocket
  useEffect(() => {
    const lastEvent = systemEvents[systemEvents.length - 1]
    if (lastEvent?.type === 'instruments_changed') {
      qc.invalidateQueries({ queryKey: ['instruments'] })
      qc.invalidateQueries({ queryKey: ['instruments-admin'] })
    }
  }, [systemEvents, qc])

  const instruments = data ?? []

  return {
    instruments,
    tradeable: instruments.filter(i => i.tradeable),
    scannable: instruments.filter(i => i.scannable),
    allEnabled: instruments.filter(i => i.enabled),
    isLoading,
    error: error as Error | null,
    refetch,
  }
}

/**
 * useInstrumentsAdmin — Includes disabled instruments (for CRUD UI).
 */
export function useInstrumentsAdmin() {
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['instruments-admin'],
    queryFn: () => fetchInstruments(true),
    staleTime: 30_000,
  })

  return {
    instruments: data ?? [],
    isLoading,
    error: error as Error | null,
    refetch,
  }
}

// ── Mutation Hooks ───────────────────────────────────────────────────────────

export function useCreateInstrument() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: async (payload: InstrumentCreatePayload) => {
      const res = await fetch(apiUrl('/api/config/instruments'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      })
      if (!res.ok) {
        const err = await res.json().catch(() => ({}))
        throw new Error(err.detail || `HTTP ${res.status}`)
      }
      return res.json()
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['instruments'] })
      qc.invalidateQueries({ queryKey: ['instruments-admin'] })
    },
  })
}

export function useUpdateInstrument() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: async ({ symbol, payload }: { symbol: string; payload: InstrumentUpdatePayload }) => {
      const res = await fetch(apiUrl(`/api/config/instruments/${symbol}`), {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      })
      if (!res.ok) {
        const err = await res.json().catch(() => ({}))
        throw new Error(err.detail || `HTTP ${res.status}`)
      }
      return res.json()
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['instruments'] })
      qc.invalidateQueries({ queryKey: ['instruments-admin'] })
    },
  })
}

export function useToggleInstrument() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: async ({ symbol, enabled }: { symbol: string; enabled: boolean }) => {
      const res = await fetch(apiUrl(`/api/config/instruments/${symbol}/toggle`), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled }),
      })
      if (!res.ok) {
        const err = await res.json().catch(() => ({}))
        throw new Error(err.detail || `HTTP ${res.status}`)
      }
      return res.json()
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['instruments'] })
      qc.invalidateQueries({ queryKey: ['instruments-admin'] })
    },
  })
}

export function useDeleteInstrument() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: async (symbol: string) => {
      const res = await fetch(apiUrl(`/api/config/instruments/${symbol}`), {
        method: 'DELETE',
        headers: { 'Content-Type': 'application/json' },
      })
      if (!res.ok) {
        const err = await res.json().catch(() => ({}))
        throw new Error(err.detail || `HTTP ${res.status}`)
      }
      return res.json()
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['instruments'] })
      qc.invalidateQueries({ queryKey: ['instruments-admin'] })
    },
  })
}

export function useReorderInstruments() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: async (order: string[]) => {
      const res = await fetch(apiUrl('/api/config/instruments/reorder'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ order }),
      })
      if (!res.ok) {
        const err = await res.json().catch(() => ({}))
        throw new Error(err.detail || `HTTP ${res.status}`)
      }
      return res.json()
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['instruments'] })
      qc.invalidateQueries({ queryKey: ['instruments-admin'] })
    },
  })
}
