import { z } from 'zod'
import { getJson } from './http'

const flowSnapshot = z.object({
  call_premium: z.number(),
  put_premium: z.number(),
  net_premium: z.number(),
  cp_ratio: z.number().nullish(),
  expiry: z.string().nullish(),
  basis: z.string().nullish(),
  contracts_expected: z.number().optional(),
  contracts_live: z.number().optional(),
})

export const flowEnvelopeSchema = z.object({
  status: z.string(),
  reason: z.string().nullish(),
  timestamp: z.string().nullish(),
  data: flowSnapshot.nullish(),
})

const flowPoint = z.object({ ts: z.string(), calls: z.number(), puts: z.number(), net: z.number() })

const flowHistory = z.object({ status: z.string(), data: z.array(flowPoint).nullish() })

export type FlowEnvelope = z.infer<typeof flowEnvelopeSchema>
export type FlowPoint = z.infer<typeof flowPoint>

export const fetchFlow = (symbol: string) => getJson(`/api/flow/${symbol}`, flowEnvelopeSchema)

export const fetchFlowHistory = (symbol: string, limit: number) =>
  getJson(`/api/flow/${symbol}/history?limit=${String(limit)}`, flowHistory)
