import type { PortfolioAccount } from '@/data/portfolio'
/** What a venue's state means for the owner, in one word. */
export function stateWord(state: string): string {
  if (state === 'READY') return 'connected'
  if (state === 'NOT_LINKED') return 'not linked'
  if (state === 'DEGRADED') return 'degraded'
  if (state === 'DOWN' || state === 'DISCONNECTED') return 'offline'
  return state.toLowerCase().replace(/_/g, ' ')
}
/** Figures are shown only while the account is connected; a stale balance is not passed off as current. */
export const showsFigures = (a: PortfolioAccount): boolean => a.linked && a.state === 'READY' && a.net_liq !== null
