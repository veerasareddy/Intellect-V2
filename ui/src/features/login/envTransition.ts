// The "switching environment" banner. When the broker restarts to move between Paper and Live, the
// TWS ports and the server go away and come back. This reducer turns those observations into
// the three-step banner: detecting TWS → connecting → ready. Pure, so it is easy to test.
import type { Environment } from '@/data/environment'
import type { TwsPorts } from '@/data/auth'

export type TransitionPhase = 'detecting' | 'connecting' | 'ready'

export interface EnvTransition {
  readonly active: boolean
  readonly from: Environment | null
  readonly to: Environment | null
  readonly phase: TransitionPhase
  /** The ports seen on the previous probe; the baseline for noticing a change. */
  readonly seen: { readonly paper: boolean | null; readonly live: boolean | null }
}

export const INITIAL_TRANSITION: EnvTransition = {
  active: false, from: null, to: null, phase: 'detecting', seen: { paper: null, live: null },
}

export type TransitionEvent =
  | { readonly type: 'ports'; readonly ports: TwsPorts }
  | { readonly type: 'server-lost' }
  | { readonly type: 'server-back' }
  | { readonly type: 'advance' }
  | { readonly type: 'finish' }

const other = (env: Environment): Environment => (env === 'paper' ? 'live' : 'paper')

const start = (state: EnvTransition, from: Environment, phase: TransitionPhase): EnvTransition =>
  ({ ...state, active: true, from, to: other(from), phase })

function onPorts(state: EnvTransition, ports: TwsPorts): EnvTransition {
  const { seen } = state
  const next = { ...state, seen: { paper: ports.paper, live: ports.live } }
  if (!state.active) {
    if (seen.paper === true && !ports.paper) return start(next, 'paper', ports.live ? 'connecting' : 'detecting')
    if (seen.live === true && !ports.live) return start(next, 'live', ports.paper ? 'connecting' : 'detecting')
    return next
  }
  const targetIsUp = state.to === 'live' ? ports.live : ports.paper
  return state.phase === 'detecting' && targetIsUp ? { ...next, phase: 'connecting' } : next
}

function onServerLost(state: EnvTransition): EnvTransition {
  const { paper, live } = state.seen
  if (state.active || (paper !== true && live !== true)) return state
  return start(state, live === true ? 'live' : 'paper', 'detecting')
}

export function transitionReducer(state: EnvTransition, event: TransitionEvent): EnvTransition {
  switch (event.type) {
    case 'ports': return onPorts(state, event.ports)
    case 'server-lost': return onServerLost(state)
    case 'server-back': return state.active && state.phase === 'detecting' ? { ...state, phase: 'connecting' } : state
    case 'advance': return state.phase === 'connecting' ? { ...state, phase: 'ready' } : state
    case 'finish': return state.phase === 'ready' ? { ...INITIAL_TRANSITION, seen: state.seen } : state
  }
}
