// The market around one instrument (19-api: /v1/market/context): the VIX and its regime, the expected move for the day, Moxy for calls and puts, and how many strikes are ready.
// A part the engine cannot work out is null and shown as "—".
import { z } from 'zod'
import { getJson } from './http'
const moxySide = z.object({ mom: z.enum(['BULL', 'BEAR']), accel: z.enum(['UP', 'DOWN']), zero: z.enum(['ABOVE', 'BELOW']) })
const context = z.object({
  symbol: z.string(), instruments: z.array(z.string()),
  vix: z.object({ value: z.number(), tier: z.string(), label: z.string() }).nullable(),
  move: z.object({ amount: z.number(), low: z.number(), high: z.number() }),
  moxy: z.object({ calls: moxySide.nullable(), puts: moxySide.nullable() }).nullable(),
  options: z.object({ ready: z.number(), total: z.number() }),
  at: z.string(),
})
export type MarketContext = z.infer<typeof context>
export type MoxySideView = z.infer<typeof moxySide>
export const fetchContext = (symbol: string) => getJson(`/api/market/context?symbol=${encodeURIComponent(symbol)}`, context)
