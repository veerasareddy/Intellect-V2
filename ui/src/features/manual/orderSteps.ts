// What a press or a confirm does, step by step. Each step waits for the engine, and after every wait looks
// again: at its run (Cancel, Esc, leaving the page), at the staged order and at the market.
import type { OrderTicket, Preflight } from '@/contract/types'
import { firstFailed } from './logic/checks'
import { movedMoreThanOneTick } from './logic/moveGuard'
import { sameTicket } from './logic/request'
import type { CheckState } from './usePreflight'
import type { Live } from './useRuns'
import type { FlowInput, Staged } from './useOrderFlow'

const CHANGED_WHILE_CHECKING = 'The ticket changed while it was being checked. Try again.'
const NOT_SENT = 'Nothing was sent. Check the new numbers and confirm again.'

export interface Now { readonly input: FlowInput; readonly staged: Staged | null }

/** What a step works with: the ticket as it was at the press, the latest of what can change, and the ways to act. */
export interface Desk {
  readonly input: FlowInput
  readonly latest: { readonly current: Now }
  readonly send: (ticket: OrderTicket, how: { readonly preflight_token: string } | { readonly quick: true }) => void
  readonly setStaged: (staged: Staged | null) => void
  readonly setNotice: (notice: string | null) => void
  readonly setError: (error: string | null) => void
}

type Checked = { readonly at: number; readonly result: Preflight } | { readonly error: string }

function judged(answer: CheckState, ticket: OrderTicket): Checked {
  if (answer.status !== 'ready') return { error: answer.status === 'failed' ? answer.message : 'The order cannot be checked yet.' }
  if (!answer.result.can_submit) return { error: `The order is blocked: ${firstFailed(answer.result.checks)}.` }
  return sameTicket(answer.ticket, ticket) ? answer : { error: CHANGED_WHILE_CHECKING }
}

/** A check of this very ticket, asked now. Null when there is nothing to go on with. */
async function check({ input, latest, setError }: Desk, ticket: OrderTicket, live: Live) {
  const answer = judged(await input.check(ticket), ticket)
  if (!live()) return null
  if ('error' in answer) { setError(answer.error); return null }
  if (latest.current.input.choices !== input.choices) { setError(CHANGED_WHILE_CHECKING); return null }
  return answer
}

/** Stages the order with the numbers just checked. */
export async function stage(desk: Desk, mode: Staged['mode'], live: Live): Promise<void> {
  const { ticket, choices } = desk.input
  desk.setError(null); desk.setNotice(null)
  if (ticket === null || choices === null) return
  const found = await check(desk, ticket, live)
  if (found !== null) desk.setStaged({ mode, ticket, choices, result: found.result, at: Date.now() })
}

/** Quick mode: no confirmation. The engine checks everything again when the order arrives. */
export async function quickPress(desk: Desk, live: Live): Promise<void> {
  const { ticket } = desk.input
  desk.setError(null); desk.setNotice(null)
  if (ticket === null) return
  if ((await check(desk, ticket, live)) !== null) desk.send(ticket, { quick: true })
}

const money = (n: string | null | undefined): string => (n ?? '—')

/** Why the bid the owner saw no longer stands, or null while it does. */
function whyMoved(staged: Staged, bid: string | null): string | null {
  const was = staged.result.quote.bid
  if (was === null || bid === null) return was === bid ? null : `The bid was ${money(was)} and is now ${money(bid)}. ${NOT_SENT}`
  return movedMoreThanOneTick(Number(was), Number(bid), Number(staged.result.tick)) ? `The market moved: the bid was ${money(was)} and is now ${money(bid)}. ${NOT_SENT}` : null
}

/** Everything the dialog says of the check: if one of these differs, the owner has not seen it. */
const said = (r: Preflight): string => JSON.stringify([r.summary.cost, r.summary.max_loss, r.summary.target_px, r.summary.target_gain, r.route, r.warnings])

/** What is shown next is what would be sent: the ticket as it stands now, with a check of its own. */
async function restage(desk: Desk, staged: Staged, live: Live, why: string): Promise<void> {
  const { ticket, choices } = desk.latest.current.input
  if (ticket === null || choices === null) { desk.setStaged(null); desk.setError(why); return }
  const found = judged(await desk.input.check(ticket), ticket)
  if (!live() || desk.latest.current.staged !== staged) return
  if ('error' in found) { desk.setStaged(null); desk.setError(`${why} ${found.error}`); return }
  desk.setStaged({ mode: staged.mode, ticket, choices, result: found.result, at: Date.now() })
  desk.setNotice(why)
}

/** Sends the staged order with a check asked in this moment, if it and the market still say what the owner saw. */
export async function confirmStaged(desk: Desk, staged: Staged, live: Live): Promise<void> {
  const found = judged(await desk.input.check(staged.ticket), staged.ticket)
  // Whatever took the order away during the wait has had the last word.
  if (!live() || desk.latest.current.staged !== staged) return
  if ('error' in found) { desk.setStaged(null); desk.setError(found.error); return }
  const moved = whyMoved(staged, found.result.quote.bid) ?? whyMoved(staged, desk.latest.current.input.bid)
  const changed = said(found.result) === said(staged.result) ? null : `The check of the order changed. ${NOT_SENT}`
  const why = moved ?? changed
  if (why === null) desk.send(staged.ticket, { preflight_token: found.result.token })
  else await restage(desk, staged, live, why)
}
