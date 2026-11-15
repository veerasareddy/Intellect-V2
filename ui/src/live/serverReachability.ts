/**
 * Can this page reach the Intellect server at all? — the ONE answer.
 *
 * WHY (2026-10-26): when the dev frontend server died, every request and
 * WebSocket from the open pages failed. The Manual page then reported
 * "Broker DISCONNECTED · NOT READY · TRADING DISABLED · Waiting for greeks"
 * and the Positions page "Socket Reconnecting · Orders STALE 389s", while the
 * engine and IBKR were connected the whole time. The page could not tell "I
 * lost the server" from "the broker is down", so it showed broker states it
 * could not know.
 *
 * Fed by the app-version probe (useVersionWatch, every 5 s). Unreachable after
 * FAIL_THRESHOLD consecutive failures (one failed poll is a blip); reachable
 * again on the first success. Components read it with useServerReachable().
 */
import { useSyncExternalStore } from 'react'

export const FAIL_THRESHOLD = 2

interface State {
  reachable: boolean
  consecutiveFailures: number
  /** epoch ms of the last successful answer, or null if never */
  lastOkAt: number | null
}

let state: State = { reachable: true, consecutiveFailures: 0, lastOkAt: null }
const listeners = new Set<() => void>()

function emit(next: State) {
  if (next.reachable === state.reachable && next.lastOkAt === state.lastOkAt &&
      next.consecutiveFailures === state.consecutiveFailures) return
  state = next
  for (const l of listeners) l()
}

export function reportServerOk(now: number = Date.now()): void {
  emit({ reachable: true, consecutiveFailures: 0, lastOkAt: now })
}

export function reportServerFail(): void {
  const failures = state.consecutiveFailures + 1
  emit({ ...state, consecutiveFailures: failures, reachable: failures < FAIL_THRESHOLD })
}

export function getServerReachability(): State {
  return state
}

export function subscribeServerReachability(cb: () => void): () => void {
  listeners.add(cb)
  return () => { listeners.delete(cb) }
}

/** Test-only: reset to the initial state. */
export function _resetServerReachability(): void {
  state = { reachable: true, consecutiveFailures: 0, lastOkAt: null }
}

export function useServerReachable(): State {
  return useSyncExternalStore(subscribeServerReachability, getServerReachability, getServerReachability)
}
