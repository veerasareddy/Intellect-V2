import { useCallback, useEffect, useReducer, useRef, useState } from 'react'
import { probeServer, type TwsPorts } from '@/data/auth'
import type { Environment } from '@/data/environment'
import { INITIAL_TRANSITION, transitionReducer, type EnvTransition } from './envTransition'

const RETRY_MS = 3000
const TRANSITION_POLL_MS = 2500
const IDLE_POLL_MS = 5000
const CONNECTING_MS = 2000
const READY_HOLD_MS = 1500

interface ServerReading {
  readonly status: 'probing' | 'online' | 'offline'
  /** How many probes in a row found the server unreachable. */
  readonly attempt: number
  /** Null until the first successful TWS probe. */
  readonly tws: { readonly paper: boolean; readonly live: boolean } | null
  readonly activeEnvironment: Environment | null
}

const INITIAL_READING: ServerReading = { status: 'probing', attempt: 0, tws: null, activeEnvironment: null }

interface ServerState extends ServerReading {
  readonly transition: EnvTransition
}

/**
 * Watches the server and the broker ports. It probes on mount, retries every 3 s while the server is
 * unreachable, polls every 2.5 s during an environment switch, and every 5 s otherwise so a TWS port
 * or server restart is noticed while someone sits on this page.
 */
export function useServerProbe(): ServerState {
  const [reading, setReading] = useState<ServerReading>(INITIAL_READING)
  const [transition, dispatch] = useReducer(transitionReducer, INITIAL_TRANSITION)
  const alive = useRef(false)

  const probe = useCallback(async () => {
    const found = await probeServer()
    if (!alive.current) return
    if (!found.reachable) {
      dispatch({ type: 'server-lost' })
      setReading((r) => ({ ...r, status: 'offline', attempt: r.attempt + 1 }))
      return
    }
    dispatch({ type: 'server-back' })
    if (found.tws) dispatch({ type: 'ports', ports: found.tws satisfies TwsPorts })
    setReading((r) => ({ status: 'online', attempt: 0, tws: found.tws ?? r.tws, activeEnvironment: found.activeEnvironment }))
  }, [])

  useEffect(() => {
    alive.current = true
    void probe()
    return () => { alive.current = false }
  }, [probe])

  const switching = transition.active && transition.phase !== 'ready'
  const pollMs = reading.status === 'offline' ? RETRY_MS : switching ? TRANSITION_POLL_MS : IDLE_POLL_MS
  useEffect(() => {
    const id = setTimeout(() => { void probe() }, pollMs)
    return () => { clearTimeout(id) }
  }, [pollMs, reading, probe])

  useEffect(() => {
    const wait = transition.phase === 'connecting' ? CONNECTING_MS : transition.phase === 'ready' ? READY_HOLD_MS : null
    if (!transition.active || wait === null) return
    const id = setTimeout(() => { dispatch({ type: transition.phase === 'connecting' ? 'advance' : 'finish' }) }, wait)
    return () => { clearTimeout(id) }
  }, [transition.active, transition.phase])

  return { ...reading, transition }
}

/** Which environment to preselect: the only open TWS port wins, else what the server has active. */
export function suggestedEnvironment(state: Pick<ServerReading, 'tws' | 'activeEnvironment'>): Environment | null {
  const { tws, activeEnvironment } = state
  if (tws?.paper && !tws.live) return 'paper'
  if (tws?.live && !tws.paper) return 'live'
  return activeEnvironment
}

/** The TWS connection label above the Paper / Live cards. */
export function twsHeading(state: ServerState): 'SWITCHING…' | 'DETECTING...' | 'CONNECTED' | 'OPTIONAL' {
  if (state.transition.active) return 'SWITCHING…'
  if (state.tws === null) return 'DETECTING...'
  return state.tws.paper || state.tws.live ? 'CONNECTED' : 'OPTIONAL'
}

/** Both broker ports are closed, and that is not just a switch in progress. */
export function twsIsOffline(state: ServerState): boolean {
  return state.status === 'online' && state.tws !== null && !state.tws.paper && !state.tws.live && !state.transition.active
}
