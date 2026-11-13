/**
 * Hook to subscribe to /ws/trade-center and manage Trade Center live state.
 *
 * Handles: candidate_update, active_update, price_tick, lifecycle_transition.
 * Candidate dedup key: candidate_ref + environment (e.g., "C-12058:paper").
 * On reconnect: fetches full state via GET /api/views/trade-center, replaces local state.
 *
 * Validates: Requirements 2.2, 2.7, 2.8, 3.3, 3.7, 15.1, 15.5
 */

import { useEffect, useCallback, useRef } from 'react'
import { wsManager } from './wsManager'
import { useLiveStore } from '../store/liveStore'
import type {
  TradeCenterBatchMessage,
  TradeCenterEvent,
  TradeCenterCandidateData,
  TradeCenterActiveData,
  TradeCenterPriceTickData,
} from '../types/ws'

// ── Candidate deduplication ──

export type CandidateMap = Map<string, TradeCenterCandidateData>
export type ActiveTradeMap = Map<string, TradeCenterActiveData & { current_price?: number | null; unrealized_pnl?: number | null }>

/** Build composite dedup key for candidates: candidate_ref + environment */
export function candidateDedupKey(candidateRef: string | null, environment: string | null): string {
  return `${candidateRef || 'unknown'}:${(environment || 'paper').toLowerCase()}`
}

/** Apply a batch of events to candidate and active maps (pure function for testability) */
export function applyEvents(
  candidates: CandidateMap,
  active: ActiveTradeMap,
  events: TradeCenterEvent[],
): { candidates: CandidateMap; active: ActiveTradeMap } {
  const nextCandidates = new Map(candidates)
  const nextActive = new Map(active)

  for (const evt of events) {
    switch (evt.type) {
      case 'candidate_update':
        if (evt.action === 'upsert') {
          nextCandidates.set(evt.key, evt.data)
        } else if (evt.action === 'remove') {
          nextCandidates.delete(evt.key)
        }
        break

      case 'active_update':
        if (evt.action === 'upsert') {
          const existing = nextActive.get(evt.trade_id)
          nextActive.set(evt.trade_id, { ...existing, ...evt.data })
        }
        break

      case 'lifecycle_transition':
        if (evt.action === 'entered_active' && 'data' in evt) {
          nextActive.set(evt.trade_id, evt.data)
        } else if (evt.action === 'exited_active') {
          nextActive.delete(evt.trade_id)
        }
        break

      case 'price_tick': {
        const trade = nextActive.get(evt.trade_id)
        if (trade) {
          nextActive.set(evt.trade_id, {
            ...trade,
            current_price: evt.data.current_price,
            unrealized_pnl: evt.data.unrealized_pnl,
          })
        }
        break
      }
    }
  }

  return { candidates: nextCandidates, active: nextActive }
}

const CHANNEL_NAME = 'trade-center'

export function useTradeCenterChannel() {
  const setConnection = useLiveStore((s) => s.setConnection)
  const setTradeCenterData = useLiveStore((s) => s.setTradeCenterData)
  const candidatesRef = useRef<CandidateMap>(new Map())
  const activeRef = useRef<ActiveTradeMap>(new Map())

  const fetchFullState = useCallback(async () => {
    try {
      const res = await fetch('/api/views/trade-center', { cache: 'no-store' })
      if (!res.ok) return
      const json = await res.json()
      const newCandidates: CandidateMap = new Map()
      const newActive: ActiveTradeMap = new Map()

      for (const c of json.data?.candidates || []) {
        const key = candidateDedupKey(c.candidate_ref, c.environment)
        newCandidates.set(key, c)
      }
      for (const t of json.data?.active_trades || []) {
        if (t.trade_id) newActive.set(t.trade_id, t)
      }

      candidatesRef.current = newCandidates
      activeRef.current = newActive
      setTradeCenterData(newCandidates, newActive)
    } catch {
      // Silently fail — will retry on next reconnect
    }
  }, [setTradeCenterData])

  useEffect(() => {
    // Initial full fetch
    fetchFullState()

    const dispose = wsManager.open(CHANNEL_NAME, {
      path: '/ws/trade-center',
      onMessage: (data) => {
        const msg = data as TradeCenterBatchMessage
        if (msg.type !== 'trade_center_batch' || !msg.events) return

        const { candidates, active } = applyEvents(
          candidatesRef.current,
          activeRef.current,
          msg.events,
        )
        candidatesRef.current = candidates
        activeRef.current = active
        setTradeCenterData(candidates, active)
      },
      onStateChange: (state) => {
        setConnection(CHANNEL_NAME, state)
        // On reconnect, fetch full state to avoid stale data
        if (state === 'connected') {
          fetchFullState()
        }
      },
    })

    return dispose
  }, [setConnection, setTradeCenterData, fetchFullState])
}
