// @vitest-environment jsdom
// The order flow with the engine's answers given by hand: what may still happen when an answer comes late, and what must not
// be sent when the market or the owner has moved on.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { OrderTicket } from '@/contract/types'
import { preflight, TICKET } from './testData'
import { useOrderFlow, type OrderFlow } from './useOrderFlow'
import type { CheckState } from './usePreflight'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const NOT_SENT = 'Nothing was sent. Check the new numbers and confirm again.'
const CHANGED = 'The ticket changed, so the order was cancelled. Nothing was sent.'

interface Props { readonly ticket: OrderTicket; readonly choices: string; readonly bid: string; readonly quick: boolean; readonly lock: string | null; readonly busy: boolean }
let props: Props
let root: Root
let mounted: boolean
let flow: OrderFlow
let waiting: { readonly ticket: OrderTicket; readonly done: (state: CheckState) => void }[]
const send = vi.fn()
const check = (ticket: OrderTicket): Promise<CheckState> => new Promise((done) => { waiting.push({ ticket, done }) })

function Harness(p: Props) {
  flow = useOrderFlow({ ...p, check, send })
  return null
}
const show = (change: Partial<Props> = {}) => { props = { ...props, ...change }; act(() => { root.render(<Harness {...props} />) }) }
const leave = () => { act(() => { root.unmount() }); mounted = false }
/** One step of the owner or the engine, and whatever follows from it without another wait. */
const settle = (step: () => void) => act(async () => { step(); await Promise.resolve() })
/** Answers every check that waits, for the ticket it was asked about. */
const answer = (over: Parameters<typeof preflight>[0] = {}) => settle(() => {
  for (const { ticket, done } of waiting.splice(0)) done({ status: 'ready', ticket, result: preflight(over), at: Date.now() })
})
async function staged(): Promise<void> {
  await settle(() => { flow.press() })
  await answer()
}
/** An order in the dialog, confirmed, with its new check still unanswered. */
async function rechecking(): Promise<void> {
  await staged()
  await settle(() => { flow.commit() })
}

beforeEach(() => {
  send.mockReset()
  waiting = []
  props = { ticket: TICKET, choices: 'one', bid: '2.00', quick: false, lock: null, busy: false }
  root = createRoot(document.createElement('div'))
  mounted = true
  show()
})
afterEach(() => { if (mounted) leave(); vi.useRealTimers() })

describe('a press (REQ-UI-019)', () => {
  it('stages with a check and sends nothing', async () => {
    await staged()
    expect(flow.staged?.mode).toBe('confirm')
    expect(send).not.toHaveBeenCalled()
  })
  it('sends the staged ticket with the token of a check asked at the confirm, not of the one that was read', async () => {
    await rechecking()
    await answer({ token: 'tok-2' })
    expect(send).toHaveBeenCalledExactlyOnceWith(TICKET, { preflight_token: 'tok-2' })
  })
  it('sends one order when Confirm is pressed twice during the check', async () => {
    await rechecking()
    await settle(() => { flow.commit() })
    await answer()
    expect(send).toHaveBeenCalledTimes(1)
  })
  it('sends nothing on a press while an order is on its way', async () => {
    show({ busy: true })
    await settle(() => { flow.press() })
    await settle(() => { flow.arm() })
    expect(waiting).toEqual([])
  })
  it('quick mode sends with the quick consent after a check, one order for two presses', async () => {
    show({ quick: true })
    await settle(() => { flow.press(); flow.press() })
    await answer()
    expect(send).toHaveBeenCalledExactlyOnceWith(TICKET, { quick: true })
    expect(flow.staged).toBeNull()
  })
  it('shows the reason of a check that blocks, and stages nothing', async () => {
    await settle(() => { flow.press() })
    await answer({ failed: 'The market is closed' })
    expect(flow.staged).toBeNull()
    expect(flow.error).toBe('The order is blocked: Market session.')
  })
})

describe('what the owner read is what goes out', () => {
  it('asks again when the bid moved by more than a tick before the confirm', async () => {
    await staged()
    show({ bid: '2.15' })
    await settle(() => { flow.commit() })
    await answer()
    // The restage asks a check of its own for the ticket as it stands now.
    await answer({ bid: '2.15' })
    expect(send).not.toHaveBeenCalled()
    expect(flow.notice).toBe(`The market moved: the bid was 2.00 and is now 2.15. ${NOT_SENT}`)
    expect(flow.staged?.result.quote.bid).toBe('2.15')
  })
  it('sends when the bid moved by one tick', async () => {
    await staged()
    show({ bid: '2.05' })
    await settle(() => { flow.commit() })
    await answer({ bid: '2.05' })
    expect(send).toHaveBeenCalledTimes(1)
  })
  it('asks again when the check now says another cost', async () => {
    await rechecking()
    await answer({ cost: '220.00' })
    await answer({ cost: '220.00' })
    expect(send).not.toHaveBeenCalled()
    expect(flow.notice).toContain('The check of the order changed.')
    expect(flow.staged?.result.summary.cost.amount).toBe('220.00')
  })
  it('asks again when a warning appears', async () => {
    await rechecking()
    await answer({ warnings: [{ reason_code: 'PRICE_AWAY', message: 'The price is far from the market' }] })
    await answer()
    expect(send).not.toHaveBeenCalled()
  })
  it('restages the ticket as it stands now, and sends that one', async () => {
    await staged()
    const moved = { ...TICKET, limit_px: '2.25' }
    show({ ticket: moved, bid: '2.15' })
    await settle(() => { flow.commit() })
    await answer({ bid: '2.15' })
    await answer({ bid: '2.15' })
    await settle(() => { flow.commit() })
    await answer({ bid: '2.15' })
    expect(send).toHaveBeenCalledExactlyOnceWith(moved, { preflight_token: 'tok-1' })
  })
})

describe('a run that is over', () => {
  it('sends nothing when the ticket changes during the check at the confirm', async () => {
    await rechecking()
    show({ choices: 'two' })
    await answer()
    expect(send).not.toHaveBeenCalled()
    expect(flow.notice).toBe(CHANGED)
  })
  it('stages nothing when the ticket changes during the first check', async () => {
    await settle(() => { flow.press() })
    show({ choices: 'two' })
    await answer()
    expect(flow.staged).toBeNull()
    expect(flow.error).toContain('The ticket changed')
  })
  it('sends nothing when the owner cancels during the check', async () => {
    await rechecking()
    act(() => { flow.cancel() })
    await answer()
    expect(send).not.toHaveBeenCalled()
    expect(flow.staged).toBeNull()
  })
  it('sends nothing when the page is left during the check', async () => {
    await rechecking()
    leave()
    await answer()
    expect(send).not.toHaveBeenCalled()
  })
  it('disarms when the arm window passes, and BUY works again though the check never answers', async () => {
    vi.useFakeTimers()
    await settle(() => { flow.arm() })
    await answer()
    await settle(() => { flow.commit() })
    act(() => { vi.advanceTimersByTime(5_000) })
    expect(flow.notice).toContain('Disarmed')
    await answer()
    expect(send).not.toHaveBeenCalled()
  })
})

describe('a lock', () => {
  const LOCK = 'New entries are blocked.'
  it('neither stages nor arms', async () => {
    show({ lock: LOCK })
    await settle(() => { flow.press() })
    await settle(() => { flow.arm() })
    expect(waiting).toEqual([])
    expect(flow.notice).toBe(`${LOCK} Nothing was sent.`)
  })
  it('drops a staged order when it comes', async () => {
    await staged()
    show({ lock: LOCK })
    expect(flow.staged).toBeNull()
    await settle(() => { flow.commit() })
    expect(waiting).toEqual([])
  })
  it('stops a quick press that waits for its check', async () => {
    show({ quick: true })
    await settle(() => { flow.press() })
    show({ lock: LOCK })
    await answer()
    expect(send).not.toHaveBeenCalled()
  })
})
