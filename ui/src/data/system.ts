// Commands that change the running system. Each one is a deliberate user action, confirmed in the UI.
import { z } from 'zod'
import { getJson, postJson, type ApiResult } from './http'

const ack = z.object({ status: z.string().optional(), message: z.string().optional() })

export const restartSystem = (): Promise<ApiResult<z.infer<typeof ack>>> => postJson('/api/system/restart', {}, ack)

export const stopSystem = (): Promise<ApiResult<z.infer<typeof ack>>> => postJson('/api/system/stop', {}, ack)

/** `enabled` goes in the query string: the endpoint reads it there, and ignores a body. */
export const setDryRun = (enabled: boolean): Promise<ApiResult<z.infer<typeof ack>>> =>
  postJson(`/api/system/dry-run?enabled=${String(enabled)}`, {}, ack)

/** Engage or release the kill switch: new entries stop, exits and cancels keep working. The flag goes in the query string, as for Dry Run. */
export const setKillSwitch = (engaged: boolean): Promise<ApiResult<z.infer<typeof ack>>> => postJson(`/api/system/kill-switch?engaged=${String(engaged)}`, {}, ack)
const readiness = z.object({
  symbol: z.string(),
  strikes_total: z.number(),
  strikes_ready: z.number(),
  strikes_warming: z.number(),
  strikes_empty: z.number(),
  pct_ready: z.number(),
  eta_minutes: z.number().nullable(),
  vog_min_bars: z.number(), moxy_warm_bars: z.number(), window_sessions: z.number(), window_bars: z.number(),
  strikes_vog_ready: z.number(), strikes_moxy_warm: z.number(), strikes_full_history: z.number(),
  ready: z.boolean(), gate_pct: z.number(), data_source: z.string(), last_topup_at: z.string(), next_topup_at: z.string(),
  states: z.object({ COMPLETE: z.number(), FILLING: z.number(), GAPPED: z.number(), LISTED_LATE: z.number(), VENDOR_UNAVAILABLE: z.number(), UNFILLED: z.number() }),
  excluded: z.array(z.object({ contract: z.string(), state: z.string(), reason: z.string() })),
})

export type OptionReadiness = z.infer<typeof readiness>

export const fetchOptionReadiness = (symbol?: string) => getJson(symbol === undefined ? '/api/health/option-readiness' : `/api/health/option-readiness?symbol=${encodeURIComponent(symbol)}`, readiness)

/** True when the app's own page can be fetched, i.e. the frontend server is back after a restart. */
export async function isFrontendReachable(): Promise<boolean> {
  try {
    await fetch('/', { method: 'HEAD', cache: 'no-store' })
    return true
  } catch {
    return false
  }
}
