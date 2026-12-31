// The brokers that the engine names in `venues.list` (19 §4), with the simulator while a day is
// loaded (ADR-0060). Inside the app only; the answer is passed on as the engine sent it.
import { z } from 'zod'
import type { Venues } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'
export const VENUES = contractSchema<Venues>()(z.strictObject({
  venues: z.array(z.strictObject({
    id: z.enum(['ibkr', 'tastytrade', 'sim']),
    state: z.enum(['DISCONNECTED', 'CONNECTING', 'AUTHENTICATED', 'SYNCING', 'PROTECTION_SWEEP', 'READY', 'DEGRADED', 'DOWN']).nullable(),
    accounts: z.array(z.strictObject({ account: z.string(), shown: z.string() })),
  })),
}))
/** The question, or null in a browser, where there is no engine. */
export function venuesEngine(inside: () => boolean = insideApp, transport?: Transport): (() => Promise<Answer<Venues>>) | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return () => bridge.query('venues.list', {}, VENUES)
}
