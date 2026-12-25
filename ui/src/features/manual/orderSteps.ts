// What a confirm or a press does, step by step. Each step waits for the engine, and after every wait looks again: at its run
// (Cancel, Esc, leaving the page), at the ticket, at the staged order and at the market.
import type { Preflight, TicketRequest } from '@/data/manual'
import { movedMoreThanOneTick } from './logic/moveGuard'
import { sameRequest } from './logic/request'
import type { FlowInput, Staged } from './useOrderFlow'
import type { PreflightState } from './usePreflight'
import type { Live } from './useRuns'
const TOKEN_MARGIN_MS = 1000
const CHANGED_WHILE_CHECKING = 'The ticket changed while it was being checked. Try again.'
const money = (n: number): string => n.toFixed(2)
const sameNumbers = (a: Preflight, b: Preflight): boolean => a.resolved.cost === b.resolved.cost && a.resolved.qty === b.resolved.qty && a.resolved.price === b.resolved.price
export interface Now { readonly bid: number | null; readonly choices: string | null; readonly staged: Staged | null }
/** What a step works with: the ticket as it was at the press, the latest of what can change, and the ways to act. */
export interface Desk {
  readonly input: FlowInput
  readonly latest: { readonly current: Now }
  readonly send: (r: TicketRequest, qty: number, how: { token: string } | { quick: true }) => Promise<void>
  readonly setStaged: (staged: Staged | null) => void
  readonly setNotice: (notice: string | null) => void
  readonly setError: (error: string | null) => void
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
/** The first check of a press. Null when there is nothing to go on with: the run has ended, or the reason is now on screen. */
async function check({ input, latest, setError }: Desk, live: Live): Promise<{ readonly at: number; readonly result: Preflight } | null> {
  const a = await currentAnswer(input.preflight, input.request)
  if (!live()) return null
  if ('error' in a) { setError(a.error); return null }
  if (latest.current.choices !== input.choices) { setError(CHANGED_WHILE_CHECKING); return null }
  return a
}
/** Stages the order with the numbers just checked, and with the page's bid that the request's price was made from. */
export async function stage(desk: Desk, mode: Staged['mode'], live: Live): Promise<void> {
  const { request, choices, bid } = desk.input
  desk.setError(null); desk.setNotice(null)
  const a = await check(desk, live)
  if (a === null) return
  if (request === null || choices === null || bid === null) { desk.setError('Waiting for a quote.'); return }
  desk.setStaged({ mode, request, choices, result: a.result, bid, at: a.at })
}
/** The figures on the BUY button, or null when it shows none. */
const onButton = ({ state }: FlowInput['preflight']): Preflight['resolved'] | null => (state.status === 'ready' && state.result.can_submit ? state.result.resolved : null)
/** Why a checked order is not the one the button offered, or null when it may go. A market order shows no price, only a quantity. */
function notAsShown({ request, tick }: FlowInput, shown: Preflight['resolved'] | null, checked: Preflight['resolved']): string | null {
  if (shown === null) return 'The button showed no price or quantity. Nothing was sent. Press BUY again.'
  const was = Number(shown.price)
  const now = Number(checked.price)
  if (request?.order_type === 'LMT' && tick !== null && movedMoreThanOneTick(was, now, tick)) return `The market moved: the price was ${money(was)} and is now ${money(now)}. Nothing was sent. Press BUY again.`
  if (checked.qty > shown.qty) return `The quantity changed: it was ${String(shown.qty)} and is now ${String(checked.qty)}. Nothing was sent. Press BUY again.`
  return null
}
/** Quick mode: no confirmation, so what goes must not be dearer or larger than the button showed when it was pressed. */
export async function quickPress(desk: Desk, live: Live): Promise<void> {
  const { request, preflight } = desk.input
  const shown = onButton(preflight)
  const a = await check(desk, live)
  if (a === null || request === null) return
  const why = notAsShown(desk.input, shown, a.result.resolved)
  if (why !== null) { desk.setError(why); return }
  await desk.send(request, a.result.resolved.qty, { quick: true })
}
const NOT_SENT = 'Nothing was sent. Check the new numbers and confirm again.'
/**
 * Why the staged price no longer stands, or null while it does: a bid more than a tick from the one it was made from. The
 * answer of a new check and the page's latest are newer than that bid. The answer the order was staged with may be older or
 * newer, so its text claims neither.
 */
function whyMoved({ input, latest }: Desk, staged: Staged, checked: number | null = null): string | null {
  const { tick } = input
  const off = (bid: number | null): bid is number => bid !== null && tick !== null && movedMoreThanOneTick(staged.bid, bid, tick)
  const now = [checked, latest.current.bid].find(off)
  if (now !== undefined) return `The market moved: the bid was ${money(staged.bid)} and is now ${money(now)}. ${NOT_SENT}`
  const answered = staged.result.quote.bid
  return off(answered) ? `The price and its check do not match: the bid is ${money(staged.bid)} on the page and was ${money(answered)} in the check. ${NOT_SENT}` : null
}
/** The fresh numbers together with the request they are for, so what is shown next is what would be sent. `bid` is the page's when they were asked for. */
function restage(desk: Desk, s: Staged, fresh: PreflightState, bid: number | null, why: string): void {
  if (fresh.status === 'ready' && fresh.result.can_submit) desk.setStaged({ ...s, request: fresh.request, result: fresh.result, bid: bid ?? s.bid, at: Date.now() })
  else desk.setStaged(null)
  desk.setNotice(why)
}
/** Sends the staged order if the market and the checks still stand, and otherwise shows the new numbers. */
export async function confirmStaged(desk: Desk, staged: Staged, live: Live): Promise<void> {
  const before = whyMoved(desk, staged)
  if (before === null && Date.now() - staged.at < staged.result.expires_in_ms - TOKEN_MARGIN_MS) { await desk.send(staged.request, staged.result.resolved.qty, { token: staged.result.token }); return }
  const page = desk.latest.current.bid
  const fresh = await desk.input.preflight.refresh()
  // Whatever took the order away during the wait has had the last word.
  if (!live() || desk.latest.current.staged !== staged) return
  const why = whyMoved(desk, staged, fresh.status === 'ready' ? fresh.result.quote.bid : null) ?? before
  if (why !== null) { restage(desk, staged, fresh, page, why); return }
  // The new token is good only for the price it was checked with, which must be the price on screen.
  if (fresh.status === 'ready' && fresh.result.can_submit && sameRequest(fresh.request, staged.request) && sameNumbers(fresh.result, staged.result)) await desk.send(staged.request, fresh.result.resolved.qty, { token: fresh.result.token })
  else restage(desk, staged, fresh, page, `The checks were out of date and have changed. ${NOT_SENT}`)
}
