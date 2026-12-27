// How one trade was taken (19 §4, `trades.study`), inside the app only.
import { z } from 'zod'
import type { TradeStudy } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'
import { BARS } from './market'
import { TRADE } from './trades'

const text = z.string()
const study = contractSchema<TradeStudy>()(z.strictObject({
  trade: TRADE,
  vog: z.enum(['GO', 'NO_GO', 'INSUFFICIENT_DATA', 'BYPASSED']).nullable(),
  shield: z.enum(['RAPID', 'DAY']).nullable(),
  target_pct: text.nullable(),
  fills: z.array(z.strictObject({ at: text, side: z.enum(['BUY', 'SELL']), qty: text, px: text, instrument_px: text.nullable() })),
  currency: text,
  time_zone: text,
  trigger: text.nullable(),
  charts: z.strictObject({ instrument: BARS, option: BARS }).nullable(),
}))

export interface StudiesEngine {
  readonly study: (tradeId: string) => Promise<Answer<TradeStudy>>
}

/** The engine's trade studies, or null in a browser, where there is no engine. */
export function studiesEngine(inside: () => boolean = insideApp, transport?: Transport): StudiesEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return { study: (tradeId) => bridge.query('trades.study', { trade_id: tradeId }, study) }
}
