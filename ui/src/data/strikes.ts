// The strikes of one instrument, for choosing which option's chart to look at (19 §4, `market.strikes`),
// inside the app only. The bars of the one chosen contract come from `market.bars`.
import { z } from 'zod'
import type { Strikes } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'

const text = z.string()
const count = z.number().int().nonnegative()
const strikes = contractSchema<Strikes>()(z.strictObject({
  symbol: text, currency: text, zone: text, atm_strike: text.nullable(), min_bars: count, instruments: z.array(text),
  strikes: z.array(z.strictObject({
    contract_id: text, side: z.enum(['CALL', 'PUT']), strike: text,
    state: z.enum(['UNFILLED', 'FILLING', 'COMPLETE', 'GAPPED', 'LISTED_LATE', 'VENDOR_UNAVAILABLE']), bars: count,
  })),
}))

export interface StrikesEngine {
  readonly strikes: (symbol: string) => Promise<Answer<Strikes>>
}

/** The engine's strikes, or null in a browser, where there is no engine. */
export function strikesEngine(inside: () => boolean = insideApp, transport?: Transport): StrikesEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return { strikes: (symbol) => bridge.query('market.strikes', { symbol }, strikes) }
}
