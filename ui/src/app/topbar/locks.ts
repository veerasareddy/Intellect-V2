// What the engine's state forbids (16 §4, §7). There are two kinds of command, and this is the whole
// rule. One that reduces or reads (sell, cancel, flatten, the kill switch) has exactly one lock, the
// lost link. One that opens or raises also waits for a platform that says it may: not stopping, in
// a known environment and safety state, and held by nothing.
import type { SafetyBlock } from '@/contract/types'
import type { Hold, Locks } from '@/shared/locks'
import { haltText } from '@/shared/stopWords'
import type { EngineState } from './useEngineState'
import { scopeText } from './words'

const EVERY = 'every new entry'
export const STOPPING = 'Intellect is stopping.'
export const NO_ENVIRONMENT = 'Waiting for the engine to say which environment it is in.'

/** The one lock of a command that reduces or reads. */
export function reducingLock(hasEngine: boolean, state: EngineState): string | null {
  return hasEngine && state.lost !== null ? 'The engine link is lost.' : null
}

function heldUp(block: SafetyBlock): string {
  if (block.scope === 'PLATFORM') return EVERY
  if (block.scope === 'INSTRUMENT') return `entries on ${block.key}`
  return block.scope === 'PLAN' ? 'automated entries of that plan' : 'entries there'
}

const blockHold = (block: SafetyBlock): Hold => ({ label: scopeText(block), text: block.message, scope: heldUp(block) })

/** What the run and its mode hold up. */
function runHolds({ mode, stopping }: EngineState): Hold[] {
  const holds: Hold[] = []
  if (stopping !== null) holds.push({ label: 'Intellect', text: 'stopping', scope: EVERY })
  if (mode === null) holds.push({ label: 'Environment', text: 'not known yet', scope: EVERY })
  if (mode?.kill_switch) holds.push({ label: 'Kill switch', text: 'on: exits and cancels still work', scope: EVERY })
  return holds
}

/** What holds up new entries, for the Dashboard's verdict: never empty where the engine's bar shows a state. */
function holdsOf(hasEngine: boolean, state: EngineState): Hold[] {
  // The browser prototype has no engine to hold anything up; its verdict is the mock's own.
  if (!hasEngine) return []
  if (state.lost !== null) return [{ label: 'Engine link', text: 'lost', scope: EVERY }]
  const { safety } = state
  const holds = runHolds(state)
  if (safety === null) holds.push({ label: 'Safety state', text: 'not known yet', scope: EVERY })
  else if (safety.halt) holds.push({ label: 'HALTED', text: haltText(safety.halt), scope: EVERY })
  else if (safety.state !== 'NORMAL') holds.push(...safety.blocks.map(blockHold))
  if (safety !== null && safety.state !== 'NORMAL' && holds.length === 0) holds.push({ label: safety.state, text: 'no reason given', scope: EVERY })
  return holds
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
    holds: holdsOf(hasEngine, state),
  }
}
