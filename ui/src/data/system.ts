// The running system: the contract check at start, and commands that change the system. Each command
// is a deliberate user action, confirmed in the UI.
import { z } from 'zod'
import type { DataState, SystemVersion } from '@/contract/types'
import { CONTRACT_VERSION } from '@/contract/version'
import { contractSchema, createBridge, insideApp, type Transport } from './bridge'
import { getJson, postJson, type ApiResult } from './http'
import { STATUS } from './owner'

const version = contractSchema<SystemVersion>()(z.strictObject({ build_version: z.string(), build_commit: z.string(), contract_version: z.string() }))

/**
 * The engine could not start, or cannot say how far it is. `reason` is shown whole (25 §7).
 * `advise`: the reason is the page's own, so the screen adds what to do; the host's says it itself.
 */
interface StartFailed { readonly kind: 'failed'; readonly reason: string; readonly advise?: true }

/** `engine` is there where `system.version` had answered before the call that failed. */
interface Unanswered { readonly kind: 'unanswered'; readonly ui: string; readonly reason: string; readonly engine?: SystemVersion }

/** What the engine's answer means for the UI (19 §1). Only after a `match` is the start asked about. */
export type EngineCheck =
  | { readonly kind: 'match'; readonly engine: SystemVersion }
  | { readonly kind: 'mismatch'; readonly ui: string; readonly engine: SystemVersion }
  | Unanswered
  | StartFailed

/** How far the start is (19 §4). Only `ready` lets the app show. */
export type StartStep =
  | { readonly kind: 'ready' }
  | { readonly kind: 'waiting'; readonly step: Exclude<DataState, 'READY'> }
  | Unanswered
  | StartFailed

async function askEngine(transport: Transport | undefined): Promise<EngineCheck> {
  const answer = await createBridge(transport).query('system.version', {}, version)
  if (answer.kind === 'refused') {
    return { kind: 'unanswered', ui: CONTRACT_VERSION, reason: `${answer.refusal.reason_code}: ${answer.refusal.message}` }
  }
  if (answer.kind === 'bridge_error') {
    if (answer.startFailed !== undefined) return { kind: 'failed', reason: answer.startFailed }
    return { kind: 'unanswered', ui: CONTRACT_VERSION, reason: answer.message }
  }
  if (answer.data.contract_version !== CONTRACT_VERSION) return { kind: 'mismatch', ui: CONTRACT_VERSION, engine: answer.data }
  return { kind: 'match', engine: answer.data }
}

/** One `system.status` a call, with no time limit: an update can take minutes. */
export function startQuestion(transport?: Transport) {
  const bridge = createBridge(transport)
  return async (): Promise<StartStep> => {
    const answer = await bridge.query('system.status', {}, STATUS)
    if (answer.kind === 'refused') return { kind: 'failed', reason: `Intellect’s engine refused to say whether it has started (${answer.refusal.reason_code}).`, advise: true }
    if (answer.kind === 'bridge_error') {
      if (answer.startFailed !== undefined) return { kind: 'failed', reason: answer.startFailed }
      // A rejection by Tauri itself: the two parts of the app do not fit.
      if (answer.fromShell) return { kind: 'unanswered', ui: CONTRACT_VERSION, reason: answer.message }
      return { kind: 'failed', reason: 'Intellect could not read from its engine whether it has started.', advise: true }
    }
    const { data_state } = answer.data
    return data_state === 'READY' ? { kind: 'ready' } : { kind: 'waiting', step: data_state }
  }
}

export const askStart = startQuestion()

/**
 * The start check. Inside the app the engine is asked once, and every read gets that one answer.
 * In a browser there is no engine: no call is made and the result is null.
 */
export function engineCheck(inside: () => boolean = insideApp, transport?: Transport) {
  let asked: Promise<EngineCheck> | null = null
  return (): Promise<EngineCheck> | null => (inside() ? (asked ??= askEngine(transport)) : null)
}

export const checkEngine = engineCheck()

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

export const fetchOptionReadiness = () => getJson('/api/health/option-readiness', readiness)

/** True when the app's own page can be fetched, i.e. the frontend server is back after a restart. */
export async function isFrontendReachable(): Promise<boolean> {
  try {
    await fetch('/', { method: 'HEAD', cache: 'no-store' })
    return true
  } catch {
    return false
  }
}
