import { useCallback, useEffect, useRef, useState } from 'react'
import { runPreflight, type Preflight, type TicketRequest } from '@/data/manual'
import { failureText } from '@/shared/failureText'
import { useStable } from '@/shared/useStable'
import { sameRequest } from './logic/request'
const DEBOUNCE_MS = 150
export type PreflightState =
  | { readonly status: 'idle' }
  | { readonly status: 'checking' }
  /** `pending` is true while a newer answer is on its way: what is shown is the last answer, still good to read, never blanked out. */
  | { readonly status: 'ready'; readonly request: TicketRequest; readonly result: Preflight; readonly at: number; readonly pending: boolean }
  | { readonly status: 'failed'; readonly message: string }
/**
 * Runs pre-flight on every ticket change and every quote change, at most once per 150 ms (REQ-UI-018). Live prices move the
 * entry price all the time, so a new answer replaces the last one in place: the screen never blanks out to say "checking"
 * once it has an answer, and only the figures change. A slow answer to an old request is dropped. `refresh` checks again now
 * and gives back the answer.
 */
export function usePreflight(requested: TicketRequest | null, quoteKey: string): { state: PreflightState; refresh: () => Promise<PreflightState> } {
  const [state, setState] = useState<PreflightState>({ status: 'idle' })
  const sequence = useRef(0)
  const request = useStable(requested)
  const run = useCallback(async (r: TicketRequest): Promise<PreflightState> => {
    const mine = ++sequence.current
    const result = await runPreflight(r)
    const next: PreflightState = result.ok ? { status: 'ready', request: r, result: result.data, at: Date.now(), pending: false } : { status: 'failed', message: failureText(result.failure) }
    if (mine === sequence.current) setState(next)
    return next
  }, [])
  useEffect(() => {
    if (request === null) { sequence.current++; setState({ status: 'idle' }); return }
    setState((s) => (s.status === 'ready' ? (sameRequest(s.request, request) ? s : { ...s, pending: true }) : { status: 'checking' }))
    const timer = setTimeout(() => { void run(request) }, DEBOUNCE_MS)
    return () => { clearTimeout(timer) }
  }, [request, quoteKey, run])
  const refresh = useCallback(async (): Promise<PreflightState> => (request === null ? { status: 'idle' } : run(request)), [request, run])
  return { state, refresh }
}
