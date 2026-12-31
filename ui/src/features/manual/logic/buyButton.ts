// What the BUY button says and whether it can be pressed (REQ-UI-018): its label names what is in the way.
import type { CheckState } from '../usePreflight'
import { firstFailed } from './checks'
import type { Built } from './request'

export interface BuyState { readonly label: string; readonly enabled: boolean; readonly tone: 'ready' | 'wait' | 'blocked' }

interface BuyInput {
  readonly built: Built
  readonly state: CheckState
  /** The last check is older than a check counts for. */
  readonly old: boolean
  readonly contract: string | null
  readonly busy: boolean
}

const off = (label: string, tone: BuyState['tone']): BuyState => ({ label, enabled: false, tone })

export function buyState({ built, state, old, contract, busy }: BuyInput): BuyState {
  if (busy) return off('Sending…', 'wait')
  if (!built.ok) return off(contract === null ? 'Choose a contract' : 'Complete the ticket', 'blocked')
  if (state.status === 'idle' || state.status === 'checking') return off('Checking…', 'wait')
  if (state.status === 'failed') return off('Could not check the order', 'blocked')
  if (old) return off('The check is old', 'wait')
  if (!state.result.can_submit) return off(`Blocked: ${firstFailed(state.result.checks)}`, 'blocked')
  return { label: `BUY ${built.ticket.qty} ${contract ?? ''} @ ${built.ticket.limit_px ?? '—'}`, enabled: true, tone: 'ready' }
}
