import type { Delta50Leg, SymbolInfo } from '@/data/health'

const REASON: Readonly<Record<string, string>> = {
  outside_rth: 'Outside RTH', no_chain: 'No chain loaded', no_atm: 'No ATM price', stale_greeks: 'Stale greeks (>120s)',
  near_atm: 'Near ATM quote', approx: 'Approx Δ50', unavailable: 'Unavailable',
}

/** Why there is no quote: the leg's status in words, or that the whole session is closed. */
export function reasonFor(leg: Delta50Leg | undefined, info: SymbolInfo): string {
  if (leg?.status === 'outside_rth' || info.session_active === false) return 'Outside RTH'
  return (leg && REASON[leg.status]) ?? 'Waiting for live ATM greeks'
}

