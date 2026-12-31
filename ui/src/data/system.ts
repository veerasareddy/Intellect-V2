// The running system: the contract check at start, and how far the start is.
import { z } from 'zod'
import type { DataState, SystemVersion } from '@/contract/types'
import { CONTRACT_VERSION } from '@/contract/version'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Transport } from './bridge'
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

/** How far the start is (19 §4). Only `ready` lets the app show. `quitWaits`: a Quit was asked and follows the end of the check. */
export type StartStep =
  | { readonly kind: 'ready' }
  | { readonly kind: 'waiting'; readonly step: Exclude<DataState, 'READY'>; readonly quitWaits?: true }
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
    const { data_state, quit_waits } = answer.data
    if (data_state === 'READY') return { kind: 'ready' }
    return quit_waits === true ? { kind: 'waiting', step: data_state, quitWaits: true } : { kind: 'waiting', step: data_state }
  }
}

export const askStart = startQuestion()

/**
 * Quit where no engine runs (ADR-0044, R12): nothing can be asked, so the shell ends the process on this call.
 * Its answer is the rejection of a failed start, which the page has no use for.
 */
export function quitQuestion(transport?: Transport) {
  const bridge = createBridge(transport)
  return async (): Promise<void> => { await bridge.command('system.shutdown', {}, ACCEPTED).send() }
}

export const quitWithoutEngine = quitQuestion()

/**
 * The start check. Inside the app the engine is asked once, and every read gets that one answer.
 * In a browser there is no engine: no call is made and the result is null.
 */
export function engineCheck(inside: () => boolean = insideApp, transport?: Transport) {
  let asked: Promise<EngineCheck> | null = null
  return (): Promise<EngineCheck> | null => (inside() ? (asked ??= askEngine(transport)) : null)
}

export const checkEngine = engineCheck()
