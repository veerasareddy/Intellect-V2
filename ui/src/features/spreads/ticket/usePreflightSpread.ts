import { useCallback, useEffect, useRef, useState } from 'react'
import { preflightSpread, type SpreadPreflight, type SpreadRequest } from '@/data/spreads'
import { failureText } from '@/shared/failureText'
import { useStable } from '@/shared/useStable'
import { sameRequest } from '../logic/ticketForm'
const DEBOUNCE_MS = 150
export type SpreadCheckState =
  | { readonly status: 'idle' }
  | { readonly status: 'checking' }
  /** `pending` is true while a newer answer is on its way: what is shown is the last answer, never blanked out. */
  | { readonly status: 'ready'; readonly request: SpreadRequest; readonly result: SpreadPreflight; readonly pending: boolean }
  | { readonly status: 'refused'; readonly code: string | null; readonly message: string }
/**
 * Checks the spread on every change to the form and every `tick` (prices move), at most once per 150 ms. A new answer replaces the
 * last in place, so the dialog does not blank out to say "checking" once it has an answer. A slow answer to an old request is dropped.
 * `refresh` checks again now and gives back the answer.
 */
export function usePreflightSpread(requested: SpreadRequest | null, tick: number): { state: SpreadCheckState; refresh: () => Promise<SpreadCheckState> } {
  const [state, setState] = useState<SpreadCheckState>({ status: 'idle' })
  const sequence = useRef(0)
  const request = useStable(requested)
  const run = useCallback(async (r: SpreadRequest): Promise<SpreadCheckState> => {
    const mine = ++sequence.current
    const result = await preflightSpread(r)
    const next: SpreadCheckState = result.ok
      ? { status: 'ready', request: r, result: result.data, pending: false }
      : { status: 'refused', code: result.failure.kind === 'http' ? (result.failure.reasonCode ?? null) : null, message: failureText(result.failure) }
    if (mine === sequence.current) setState(next)
    return next
  }, [])
  useEffect(() => {
    if (request === null) { sequence.current++; setState({ status: 'idle' }); return }
    setState((s) => (s.status === 'ready' ? (sameRequest(s.request, request) ? s : { ...s, pending: true }) : { status: 'checking' }))
    const timer = setTimeout(() => { void run(request) }, DEBOUNCE_MS)
    return () => { clearTimeout(timer) }
  }, [request, tick, run])
  const refresh = useCallback(async (): Promise<SpreadCheckState> => (request === null ? { status: 'idle' } : run(request)), [request, run])
  return { state, refresh }
}
