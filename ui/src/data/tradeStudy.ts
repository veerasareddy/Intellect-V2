// A closed trade laid out to learn from (19-api: GET /v1/trades/{id}/study): the instrument's 15-minute chart and the option's 2-minute chart
// around the trade, where each fill fell, and how the trade was taken. One schema, validated at this boundary.
import { z } from 'zod'
import { bars } from './manual'
import { getJson } from './http'
const average = z.object({ t: z.string(), option_price: z.number() })
/** One fill: when, which way, how many, the option's price, and the instrument's own price at that moment. */
const fill = z.object({ t: z.string(), side: z.enum(['BUY', 'SELL']), qty: z.number(), option_price: z.number(), underlying_price: z.number().nullable() })
const chart = z.object({ frame: z.string(), covered: z.boolean(), bars })
const study = z.object({
  trade_id: z.string(), symbol: z.string(), contract_id: z.string(), contract_label: z.string(), currency: z.string().length(3), zone: z.string(), direction: z.string(), qty: z.number(), strategy: z.string(),
  exit_reason: z.string().nullable(), pnl: z.number(), return_pct: z.number().nullable(), entry: average, exit: average, fills: z.array(fill), underlying: chart, option: chart,
  how: z.object({ by_hand: z.boolean(), scanner: z.string().nullable(), trigger: z.string().nullable(), vog: z.string().nullable(), shield: z.string().nullable(), target_pct: z.number().nullable() }),
})
export type TradeStudy = z.infer<typeof study>
export const fetchStudy = (tradeId: string) => getJson(`/api/trades/${encodeURIComponent(tradeId)}/study`, study)
