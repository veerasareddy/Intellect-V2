import type { FlowEnvelope } from '@/data/flow'

export type Bias = 'BULLISH' | 'BEARISH' | 'NEUTRAL'

interface FlowSummary {
  readonly net: number | null
  readonly ratio: number | null
  readonly bias: Bias
}

/** Calls vs puts premium. A call/put ratio above 1.1 is bullish, below 0.9 bearish. */
export function summariseFlow(flow: FlowEnvelope['data']): FlowSummary {
  if (!flow) return { net: null, ratio: null, bias: 'NEUTRAL' }
  const ratio = flow.cp_ratio ?? (flow.put_premium !== 0 ? flow.call_premium / flow.put_premium : null)
  const bias: Bias = ratio == null ? 'NEUTRAL' : ratio > 1.1 ? 'BULLISH' : ratio < 0.9 ? 'BEARISH' : 'NEUTRAL'
  return { net: flow.call_premium - flow.put_premium, ratio, bias }
}

/** Why there is no flow chart yet, in words. */
export function flowWaitingReason(
  snapshot: FlowEnvelope | null,
  symbol: string,
  atm: number | null | undefined,
): string {
  const flow = snapshot?.data
  if (snapshot?.status === 'warming' && flow?.contracts_expected) {
    const live = flow.contracts_live ?? 0
    return live === 0
      ? `Waiting for ${symbol} option quotes${atm != null ? ` (ATM ${String(atm)})` : ''}`
      : `${String(live)}/${String(flow.contracts_expected)} contracts live`
  }
  return snapshot?.reason ?? 'Waiting for flow data...'
}

/** 20261112 → 11/12. */
export const expiryLabel = (expiry: string | null | undefined): string =>
  expiry && expiry.length >= 8 ? `${expiry.slice(4, 6)}/${expiry.slice(6, 8)}` : ''
