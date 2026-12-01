// The Options Intelligence page (REQ-MD-010, REQ-UI-055): what the option chain of one instrument says, worked out by the engine. One schema, one fetch. A figure the engine
// cannot work out yet is null and shown as "—", never as zero. Prices are integer micro-dollars; ratios, volatilities and greeks are plain numbers.
import { z } from 'zod'
import { getJson } from './http'
const lean = z.enum(['BULL', 'BEAR', 'NEUTRAL'])
const price = z.number()
const strikeGamma = z.object({ strike: price, gamma: z.number() })
const side = z.object({
  excluded: z.number(),
  points: z.array(z.object({ t: z.string(), mom: z.number(), signal: z.number(), hist: z.number() })),
  mom: z.enum(['BULL', 'BEAR']), accel: z.enum(['UP', 'DOWN']), zero: z.enum(['ABOVE', 'BELOW']), strikes: z.number(), chip: z.enum(['BULL', 'BEAR']), headline: z.string(), detail: z.string(),
})
const intel = z.object({
  symbol: z.string(), instruments: z.array(z.string()), generated_at: z.string(), expiry: z.string(), dte: z.number(), spot: price, multiplier: z.number(),
  signal: z.object({ verdict: lean, text: z.string(), used: z.number(), of: z.number(), up: z.number(), down: z.number(), flat: z.number() }),
  iv: z.object({
    call_iv: z.number(), put_iv: z.number(), atm_iv: z.number(), call_tag: z.string().nullable(), put_tag: z.string().nullable(), hv: z.object({ value: z.number(), days: z.number() }).nullable(), iv_rv: z.number().nullable(),
    spread: price, gamma: z.number(), theta: z.number(), vega: z.number(), iv_rank: z.number().nullable(), iv_rank_note: z.string(),
    headline: z.string(), detail: z.string(), action: z.string().nullable(), lean: lean.nullable(),
  }),
  move: z.object({ amount: price, pct: z.number(), low: price, high: price, spot: price, prior_close: price, prior_position: z.number().nullable(), lean, headline: z.string(), detail: z.string() }),
  flow: z.object({ ratio: z.number().nullable(), call_premium: price, put_premium: price, call_pct: z.number().nullable(), lean, headline: z.string(), detail: z.string() }),
  gamma: z.object({
    net_gex_m: z.number(), regime: z.enum(['SHORT', 'LONG']), call_wall: price.nullable(), put_wall: price.nullable(), top_calls: z.array(z.object({ strike: price, share: z.number() })),
    resistance: z.array(strikeGamma), support: z.array(strikeGamma), headline: z.string(), detail: z.string(),
  }),
  zones: z.object({ max_pain: price.nullable(), atm_gamma: z.number(), resistance: z.array(strikeGamma), support: z.array(strikeGamma), spot: price, lean, detail: z.string() }),
  moxy: z.object({ calls: side, puts: side, pressure: z.string(), lean }).nullable(),
})
export type Intel = z.infer<typeof intel>
export type Lean = z.infer<typeof lean>
export type MoxySide = z.infer<typeof side>
export const fetchIntel = (symbol: string | null) => getJson(symbol === null ? '/api/market/intelligence' : `/api/market/intelligence?symbol=${encodeURIComponent(symbol)}`, intel)
