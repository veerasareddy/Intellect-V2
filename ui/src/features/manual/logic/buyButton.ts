// What the BUY button says and whether it can be pressed (REQ-UI-018). It is enabled only when every check passes; otherwise
// its label names the first check that fails, so the owner never has to guess why it is grey.
import type { Preflight } from '@/data/manual'
import type { Built } from './request'
import type { PreflightState } from '../usePreflight'
export interface BuyState { readonly label: string; readonly enabled: boolean; readonly tone: 'ready' | 'wait' | 'blocked' }
interface BuyInput { readonly built: Built; readonly state: PreflightState; readonly contract: string | null; readonly busy: boolean; readonly bid: number | null }
const entryText = (r: Preflight['resolved'], market: boolean): string => (market ? 'at market' : `@ ${r.price}`)
export function buyState({ built, state, contract, busy, bid }: BuyInput): BuyState {
  if (busy) return { label: 'Sending…', enabled: false, tone: 'wait' }
  if (!built.ok) return { label: contract === null ? 'Choose a contract' : 'Complete the ticket', enabled: false, tone: 'blocked' }
  if (state.status === 'idle' || state.status === 'checking') return { label: 'Checking…', enabled: false, tone: 'wait' }
  if (state.status === 'failed') return { label: 'Could not check the order', enabled: false, tone: 'blocked' }
  if (!state.result.can_submit) return { label: `Blocked: ${state.result.blocking?.label ?? 'a check failed'}`, enabled: false, tone: 'blocked' }
  if (bid === null) return { label: 'Waiting for a quote', enabled: false, tone: 'wait' }
  return { label: `BUY ${String(state.result.resolved.qty)} ${contract ?? ''} ${entryText(state.result.resolved, built.request.order_type === 'MKT')}`, enabled: true, tone: 'ready' }
}
