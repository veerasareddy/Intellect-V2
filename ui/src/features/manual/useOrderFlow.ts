import { useCallback, useEffect, useRef, useState } from 'react'
import { placeOrder, type Preflight, type TicketRequest } from '@/data/manual'
import { failureText } from '@/shared/failureText'
import { movedMoreThanOneTick } from './logic/moveGuard'
import { sameRequest } from './logic/request'
import type { Placed } from './logic/follow'
import type { PreflightState } from './usePreflight'
/** An order the owner has asked for and has not yet confirmed: shown in a dialog (`confirm`) or armed on the ticket (`armed`). */
export interface Staged { readonly mode: 'confirm' | 'armed'; readonly request: TicketRequest; readonly choices: string; readonly result: Preflight; readonly bid: number; readonly at: number }
interface FlowInput {
  readonly request: TicketRequest | null
  /** What the owner chose, apart from the price the market gives (see `Built`), or null when the ticket cannot be built. */
  readonly choices: string | null
  readonly preflight: { readonly state: PreflightState; readonly refresh: () => Promise<PreflightState> }
  readonly bid: number | null
  readonly tick: number | null
  readonly quick: boolean
  readonly armWindowS: number
  readonly summary: string
  readonly onPlaced: () => void
}
export interface OrderFlow {
  readonly staged: Staged | null
  readonly busy: boolean
  readonly notice: string | null
  readonly error: string | null
  readonly placed: Placed | null
  readonly press: () => void
  readonly arm: () => void
  readonly commit: () => void
  readonly cancel: () => void
  readonly dismiss: () => void
}
const TOKEN_MARGIN_MS = 1000
const CHANGED_WHILE_CHECKING = 'The ticket changed while it was being checked. Try again.'
const money = (n: number): string => n.toFixed(2)
const sameNumbers = (a: Preflight, b: Preflight): boolean => a.resolved.cost === b.resolved.cost && a.resolved.qty === b.resolved.qty && a.resolved.price === b.resolved.price
interface Guards { readonly staged: Staged | null; readonly choices: string | null; readonly armWindowS: number; readonly clear: (why: string) => void }
/**
 * A staged order is dropped, with the reason, when the owner changes the ticket under it or when an armed order outlives its
 * window. A price that moves by itself leaves it staged: it shows, and would send, the numbers it was staged with.
 */
function useStagedGuards({ staged, choices, armWindowS, clear }: Guards): void {
  useEffect(() => {
    if (staged && staged.choices !== choices) clear('The ticket changed, so the order was cancelled. Nothing was sent.')
  }, [staged, choices, clear])
  useEffect(() => {
    if (staged?.mode !== 'armed') return
    const timer = setTimeout(() => { clear('Disarmed: the arm window passed. Nothing was sent.') }, armWindowS * 1000)
    return () => { clearTimeout(timer) }
  }, [staged, armWindowS, clear])
}
type Answer = { readonly at: number; readonly result: Preflight } | { readonly error: string }
/** An answer that is for this very ticket and says it can be sent: the one on screen if it is current, otherwise a fresh one. */
async function currentAnswer(preflight: FlowInput['preflight'], request: TicketRequest | null): Promise<Answer> {
  const shown = preflight.state
  const fresh = shown.status === 'ready' && !shown.pending && shown.result.can_submit && sameRequest(shown.request, request) ? shown : await preflight.refresh()
  if (fresh.status !== 'ready') return { error: fresh.status === 'failed' ? fresh.message : 'The order cannot be checked yet.' }
  if (!fresh.result.can_submit) return { error: fresh.result.blocking?.label ?? 'The order cannot be sent yet.' }
  return sameRequest(fresh.request, request) ? { at: fresh.at, result: fresh.result } : { error: CHANGED_WHILE_CHECKING }
}
interface Now { readonly bid: number | null; readonly choices: string | null; readonly staged: Staged | null }
/** What must be looked at again when a wait ends, as of the latest render. */
function useAfterWait(preflight: FlowInput['preflight'], now: Now) {
  const latest = useRef(now)
  latest.current = now
  /** A new check of a staged order, or null when that order is no longer the one staged: whatever took it away has had the last word. */
  const recheck = async (s: Staged): Promise<PreflightState | null> => {
    const fresh = await preflight.refresh()
    return latest.current.staged === s ? fresh : null
  }
  /** The first check of a press: its answer is no good when the ticket has changed while it ran. */
  const check = async (request: TicketRequest | null, choices: string | null): Promise<Answer> => {
    const a = await currentAnswer(preflight, request)
    return 'error' in a || latest.current.choices === choices ? a : { error: CHANGED_WHILE_CHECKING }
  }
  return { latest, recheck, check, once: useOneAtATime() }
}
/** Runs one confirm or press at a time: while one is still on its way, another does nothing. */
function useOneAtATime(): (step: () => Promise<void>) => void {
  const running = useRef(false)
  return (step) => {
    if (running.current) return
    running.current = true
    void step().finally(() => { running.current = false })
  }
}
/**
 * One BUY from press to acknowledgement (REQ-UI-019, REQ-UI-020). The order is staged with the numbers the owner saw. At the
 * moment of confirming, if the bid has moved by more than a tick, or the pre-flight has expired and now says something
 * different, nothing is sent: the new numbers are shown and the owner confirms again. Quick mode skips only the confirmation.
 */
export function useOrderFlow(input: FlowInput): OrderFlow {
  const { request, choices, preflight, bid, tick, quick, armWindowS, summary, onPlaced } = input
  const [staged, setStaged] = useState<Staged | null>(null)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [placed, setPlaced] = useState<Placed | null>(null)
  const clear = useCallback((why: string): void => { setStaged(null); setNotice(why) }, [])
  useStagedGuards({ staged, choices, armWindowS, clear })
  const { latest, recheck, check, once } = useAfterWait(preflight, { bid, choices, staged })
  const send = async (r: TicketRequest, qty: number, how: { token: string } | { quick: true }, pressedAt: number): Promise<void> => {
    setBusy(true); setError(null); setNotice(null)
    const result = await placeOrder(r, qty, how)
    setBusy(false); setStaged(null)
    if (!result.ok) { setError(failureText(result.failure)); return }
    setPlaced({ orderId: result.data.order_id ?? '', tradeId: result.data.trade_id, ackMs: Math.round(performance.now() - pressedAt), summary })
    onPlaced()
  }
  /** The fresh numbers together with the request they are for, so what is shown next is what would be sent. */
  const restage = (s: Staged, fresh: PreflightState, why: string): void => {
    if (fresh.status === 'ready' && fresh.result.can_submit) setStaged({ ...s, request: fresh.request, result: fresh.result, bid: latest.current.bid ?? s.bid, at: Date.now() })
    else setStaged(null)
    setNotice(why)
  }
  const commit = (): void => {
    if (!staged) return
    const pressedAt = performance.now()
    once(async () => {
      const now = latest.current.bid
      if (now !== null && tick !== null && movedMoreThanOneTick(staged.bid, now, tick)) {
        const moved = await recheck(staged)
        if (moved) restage(staged, moved, `The market moved: the bid was ${money(staged.bid)} and is now ${money(now)}. Nothing was sent. Check the new numbers and confirm again.`)
        return
      }
      if (Date.now() - staged.at < staged.result.expires_in_ms - TOKEN_MARGIN_MS) { await send(staged.request, staged.result.resolved.qty, { token: staged.result.token }, pressedAt); return }
      const fresh = await recheck(staged)
      if (!fresh) return
      // The new token is good only for the price it was checked with, which must be the price on screen.
      if (fresh.status === 'ready' && fresh.result.can_submit && sameRequest(fresh.request, staged.request) && sameNumbers(fresh.result, staged.result)) await send(staged.request, fresh.result.resolved.qty, { token: fresh.result.token }, pressedAt)
      else restage(staged, fresh, 'The checks were out of date and have changed. Nothing was sent. Check the new numbers and confirm again.')
    })
  }
  const stage = async (mode: Staged['mode']): Promise<void> => {
    setError(null); setNotice(null)
    // The bid that goes with the price being checked: a move while the check runs must count at the moment of confirming.
    const seen = latest.current.bid
    const a = await check(request, choices)
    if ('error' in a) { setError(a.error); return }
    if (request === null || choices === null || seen === null) { setError('Waiting for a quote.'); return }
    setPlaced(null)
    setStaged({ mode, request, choices, result: a.result, bid: seen, at: a.at })
  }
  const press = async (): Promise<void> => {
    if (!quick) { await stage('confirm'); return }
    const a = await check(request, choices)
    if ('error' in a) { setError(a.error); return }
    if (request !== null) { setPlaced(null); await send(request, a.result.resolved.qty, { quick: true }, performance.now()) }
  }
  return {
    staged, busy, notice, error, placed, press: () => { once(press) }, arm: () => { once(() => stage('armed')) }, commit,
    cancel: () => { if (!busy) { setStaged(null); setNotice(null) } }, dismiss: () => { setPlaced(null); setError(null); setNotice(null) },
  }
}
