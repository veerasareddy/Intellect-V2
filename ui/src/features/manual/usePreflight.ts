// The check of the ticket (REQ-UI-018): asked again on every change and, while the page is seen, every few
// seconds, because a check counts for one order and a short time. What is older than that says so.
import { useCallback, useEffect, useRef, useState } from 'react'
import type { OrderTicket, Preflight } from '@/contract/types'
import type { TicketEngine } from '@/data/ticketEngine'
import { useStable } from '@/shared/useStable'
import { sameTicket } from './logic/request'

const DEBOUNCE_MS = 150
const RENEW_MS = 3000
/** After this long a check is old. Shorter than the shipped time a token counts for (18, 10 s). */
export const STALE_MS = 5000
const GIVE_UP_MS = 10_000

export type CheckState =
  | { readonly status: 'idle' }
  | { readonly status: 'checking' }
  | { readonly status: 'ready'; readonly ticket: OrderTicket; readonly result: Preflight; readonly at: number }
  | { readonly status: 'failed'; readonly message: string }

interface Checker {
  readonly state: CheckState
  /** Checks this very ticket now and gives the answer. */
  readonly check: (ticket: OrderTicket) => Promise<CheckState>
  /** Forgets the answer: its token has been used. */
  readonly drop: () => void
}

const sameOrder = (a: OrderTicket, b: OrderTicket): boolean => sameTicket({ ...a, limit_px: '' }, { ...b, limit_px: '' })

async function ask(engine: TicketEngine, ticket: OrderTicket): Promise<CheckState> {
  const gaveUp = new Promise<CheckState>((done) => { setTimeout(() => { done({ status: 'failed', message: 'The order could not be checked: no answer from Intellect.' }) }, GIVE_UP_MS) })
  const asked = engine.preflight(ticket).then((answer): CheckState => {
    if (answer.kind === 'answer') return { status: 'ready', ticket, result: answer.data, at: Date.now() }
    const why = answer.kind === 'refused' ? `${answer.refusal.message} (${answer.refusal.reason_code})` : 'no answer from Intellect.'
    return { status: 'failed', message: `The order could not be checked: ${why}` }
  })
  return Promise.race([asked, gaveUp])
}

export function usePreflight(engine: TicketEngine, requested: OrderTicket | null, quoteKey: string, active: boolean): Checker {
  const [state, setState] = useState<CheckState>({ status: 'idle' })
  const sequence = useRef(0)
  const ticket = useStable(requested)
  const check = useCallback(async (asked: OrderTicket) => {
    const mine = ++sequence.current
    const next = await ask(engine, asked)
    if (mine === sequence.current) setState(next)
    return next
  }, [engine])
  const drop = useCallback(() => { sequence.current++; setState({ status: 'checking' }) }, [])
  useEffect(() => {
    if (ticket === null) { sequence.current++; setState({ status: 'idle' }); return }
    // An answer for another order is never shown as this one's. A price that moves with the market is the
    // same order: the last answer stands on the screen until the next, and a press checks again.
    setState((s) => (s.status === 'ready' && sameOrder(s.ticket, ticket) ? s : { status: 'checking' }))
    if (!active) return
    const first = setTimeout(() => { void check(ticket) }, DEBOUNCE_MS)
    const again = setInterval(() => { void check(ticket) }, RENEW_MS)
    return () => { clearTimeout(first); clearInterval(again) }
  }, [ticket, quoteKey, active, check])
  return { state, check, drop }
}
