// What the engine's state forbids (16 §4, §7). There are two kinds of command, and this is the whole
// rule. One that reduces or reads (sell, cancel, flatten, the kill switch) has exactly one lock, the
// lost link. One that opens or raises also waits for a platform that says it may: not stopping, in
// a known environment and safety state, and held by nothing.
import type { Locks } from '@/shared/locks'
import type { EngineState } from './useEngineState'

export const STOPPING = 'Intellect is stopping.'
export const NO_ENVIRONMENT = 'Waiting for the engine to say which environment it is in.'

/** The one lock of a command that reduces or reads. */
export function reducingLock(hasEngine: boolean, state: EngineState): string | null {
  return hasEngine && state.lost !== null ? 'The engine link is lost.' : null
}

/** A manual entry is refused by a block of the platform or of its instrument, the kill switch and HALTED. */
function entryHold(state: EngineState, symbol: string): string | null {
  const { mode, safety } = state
  if (state.stopping !== null) return STOPPING
  if (mode === null) return NO_ENVIRONMENT
  if (mode.kill_switch) return 'The kill switch is engaged: no new entries.'
  if (safety === null) return 'The safety state is not known.'
  if (safety.state === 'HALTED') return 'Trading is halted: no new entries.'
  const block = safety.blocks.find((one) => one.scope === 'PLATFORM' || (one.scope === 'INSTRUMENT' && one.key === symbol))
  return block ? `${block.message} (${block.reason_code})` : null
}

export function locksOf(hasEngine: boolean, state: EngineState): Locks {
  const reducing = reducingLock(hasEngine, state)
  return {
    reducing,
    opening: (symbol) => (hasEngine ? (reducing ?? entryHold(state, symbol)) : null),
  }
}
