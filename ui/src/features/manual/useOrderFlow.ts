import { useCallback, useEffect, useRef, useState } from 'react'
import { placeOrder, type Preflight, type TicketRequest } from '@/data/manual'
import { failureText } from '@/shared/failureText'
import { movedMoreThanOneTick } from './logic/moveGuard'
import { sameRequest } from './logic/request'
import type { Placed } from './logic/follow'
import type { PreflightState } from './usePreflight'
/** An order the owner has asked for and has not yet confirmed: shown in a dialog (`confirm`) or armed on the ticket (`armed`). */
export interface Staged { readonly mode: 'confirm' | 'armed'; readonly request: TicketRequest; readonly result: Preflight; readonly bid: number; readonly at: number }
interface FlowInput {
  readonly request: TicketRequest | null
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
const money = (n: number): string => n.toFixed(2)
const sameNumbers = (a: Preflight, b: Preflight): boolean => a.resolved.cost === b.resolved.cost && a.resolved.qty === b.resolved.qty && a.resolved.price === b.resolved.price
interface Guards { readonly staged: Staged | null; readonly request: TicketRequest | null; readonly armWindowS: number; readonly clear: (why: string) => void }
/** A staged order is dropped, with the reason, when the ticket changes under it or when an armed order outlives its window. */
function useStagedGuards({ staged, request, armWindowS, clear }: Guards): void {
  useEffect(() => {
    if (staged && !sameRequest(staged.request, request)) clear('The ticket changed, so the order was cancelled. Nothing was sent.')
  }, [staged, request, clear])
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
  return sameRequest(fresh.request, request) ? { at: fresh.at, result: fresh.result } : { error: 'The ticket changed while it was being checked. Try again.' }
}
/**
 * One BUY from press to acknowledgement (REQ-UI-019, REQ-UI-020). The order is staged with the numbers the owner saw. At the
 * moment of confirming, if the bid has moved by more than a tick, or the pre-flight has expired and now says something
 * different, nothing is sent: the new numbers are shown and the owner confirms again. Quick mode skips only the confirmation.
 */
export function useOrderFlow(input: FlowInput): OrderFlow {
  const { request, preflight, bid, tick, quick, armWindowS, summary, onPlaced } = input
  const [staged, setStaged] = useState<Staged | null>(null)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [placed, setPlaced] = useState<Placed | null>(null)
  const clear = useCallback((why: string): void => { setStaged(null); setNotice(why) }, [])
  useStagedGuards({ staged, request, armWindowS, clear })
  const latestBid = useRef(bid)
  latestBid.current = bid
  const send = async (r: TicketRequest, qty: number, how: { token: string } | { quick: true }, pressedAt: number): Promise<void> => {
    setBusy(true); setError(null); setNotice(null)
    const result = await placeOrder(r, qty, how)
    setBusy(false); setStaged(null)
    if (!result.ok) { setError(failureText(result.failure)); return }
    setPlaced({ orderId: result.data.order_id ?? '', tradeId: result.data.trade_id, ackMs: Math.round(performance.now() - pressedAt), summary })
    onPlaced()
  }
  const restage = (s: Staged, fresh: PreflightState, why: string): void => {
    if (fresh.status === 'ready' && fresh.result.can_submit) setStaged({ ...s, result: fresh.result, bid: latestBid.current ?? s.bid, at: Date.now() })
    else setStaged(null)
    setNotice(why)
  }
  const commit = (): void => {
    if (!staged || busy) return
    const pressedAt = performance.now()
    void (async () => {
      const now = latestBid.current
      if (now !== null && tick !== null && movedMoreThanOneTick(staged.bid, now, tick)) {
        restage(staged, await preflight.refresh(), `The market moved: the bid was ${money(staged.bid)} and is now ${money(now)}. Nothing was sent. Check the new numbers and confirm again.`)
        return
      }
      if (Date.now() - staged.at < staged.result.expires_in_ms - TOKEN_MARGIN_MS) { await send(staged.request, staged.result.resolved.qty, { token: staged.result.token }, pressedAt); return }
      const fresh = await preflight.refresh()
      if (fresh.status === 'ready' && fresh.result.can_submit && sameNumbers(fresh.result, staged.result)) await send(staged.request, fresh.result.resolved.qty, { token: fresh.result.token }, pressedAt)
      else restage(staged, fresh, 'The checks were out of date and have changed. Nothing was sent. Check the new numbers and confirm again.')
    })()
  }
  const stage = async (mode: Staged['mode']): Promise<void> => {
    setError(null); setNotice(null)
    const a = await currentAnswer(preflight, request)
    if ('error' in a) { setError(a.error); return }
    if (request === null || latestBid.current === null) { setError('Waiting for a quote.'); return }
    setPlaced(null)
    setStaged({ mode, request, result: a.result, bid: latestBid.current, at: a.at })
  }
  const press = async (): Promise<void> => {
    if (!quick) { await stage('confirm'); return }
    const a = await currentAnswer(preflight, request)
    if ('error' in a) { setError(a.error); return }
    if (request !== null) { setPlaced(null); await send(request, a.result.resolved.qty, { quick: true }, performance.now()) }
  }
  return {
    staged, busy, notice, error, placed, press: () => { void press() }, arm: () => { void stage('armed') }, commit,
    cancel: () => { if (!busy) { setStaged(null); setNotice(null) } }, dismiss: () => { setPlaced(null); setError(null); setNotice(null) },
  }
}
