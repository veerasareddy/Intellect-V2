// The strikes of one instrument, for choosing which option's chart to look at (19-api: /v1/market/strikes). A list of what exists and how complete its stored history is; the bars of the one chosen contract come from the bars endpoint.
import { z } from 'zod'
import { getJson } from './http'
const strikes = z.object({
  symbol: z.string(), currency: z.string(), zone: z.string(), atm: z.number(), min_bars: z.number(), instruments: z.array(z.string()),
  strikes: z.array(z.object({ contract_id: z.string(), strike: z.number(), side: z.enum(['CALL', 'PUT']), state: z.enum(['COMPLETE', 'FILLING', 'GAPPED', 'LISTED_LATE', 'VENDOR_UNAVAILABLE', 'UNFILLED']), bars: z.number() })),
})
export type StrikeList = z.infer<typeof strikes>
export type StrikeEntry = StrikeList['strikes'][number]
export const fetchStrikes = (symbol: string) => getJson(`/api/market/strikes?symbol=${encodeURIComponent(symbol)}`, strikes)
