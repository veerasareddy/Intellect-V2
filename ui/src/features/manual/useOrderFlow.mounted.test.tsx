// @vitest-environment jsdom
// The order flow with the engine's answers given by hand: what may still happen when an answer comes late, and what must not
// be sent when the market or the owner has moved on.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { placeOrder, type OptionView, type Preflight } from '@/data/manual'
import { buildRequest } from './logic/request'
import { initialTicket, ticketReducer, type Ticket } from './logic/ticket'
import { useOrderFlow, type OrderFlow, type Staged } from './useOrderFlow'
import type { PreflightState } from './usePreflight'

vi.mock('@/data/manual', () => ({ placeOrder: vi.fn() }))
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const PLACED = { ok: true, data: { command_id: 'c', order_id: 'o', trade_id: 't' } } as const
const CHANGED = 'The ticket changed while it was being checked. Try again.'
const ticket = initialTicket({ delta: 0.3, capital: 5000, target_pct: 25, quick_mode: false })
const smaller = ticketReducer(ticket, { kind: 'capital', text: '4000' })
const option = (ask: number): OptionView => ({
  contract_id: 'c', label: 'SPX 5950C', itm: false, bid: 2, ask, mid: 2.05, delta: 0.5, iv: 20, age_ms: 0, moxy: 'bull', tick: 0.05, entry_prices: [{ key: 'ASK', label: 'Ask', price: ask }],
})
interface Check { readonly ask?: number; readonly bid?: number; readonly cost?: string; readonly ttl?: number; readonly pending?: boolean; readonly price?: string; readonly qty?: number }
/** The engine's answer for the ticket at this ask. Its token has run out unless `ttl` says otherwise, so confirming checks again. */
function answered({ ask = 2.1, bid = 2, cost = '4200.00', ttl = 0, pending = false, price = ask.toFixed(2), qty = 20 }: Check = {}): PreflightState {
  const built = buildRequest(ticket, option(ask))
  if (!built.ok) throw new Error(built.reason)
  const result: Preflight = {
    token: 't', expires_in_ms: ttl, can_submit: true, blocking: null, checks: [], warnings: [], quote: { bid, ask, mid: 2.05, tick: 0.05 },
    resolved: { qty, price, cost, one_contract: '210.00', left_over: '0.00', capped: false, target_px: null, target_gain: null, max_loss: cost },
  }
  return { status: 'ready', request: built.request, result, at: Date.now(), pending }
}

interface Props { readonly ticket: Ticket; readonly ask: number; readonly bid: number; readonly quick: boolean; readonly state: PreflightState; readonly lock: string | null }
let props: Props
let root: Root
let mounted: boolean
let flow: OrderFlow
/** Every staged order any render showed. */
let shown: Staged[]
let waiting: ((state: PreflightState) => void)[]
const refresh = (): Promise<PreflightState> => new Promise((done) => { waiting.push(done) })

function Harness(p: Props) {
  const built = buildRequest(p.ticket, option(p.ask))
  flow = useOrderFlow({
    request: built.ok ? built.request : null, choices: built.ok ? built.choices : null, preflight: { state: p.state, refresh },
    bid: p.bid, tick: 0.05, quick: p.quick, armWindowS: 30, summary: 'BUY', onPlaced: () => undefined, lock: p.lock,
  })
  if (flow.staged) shown.push(flow.staged)
  return null
}
const show = (change: Partial<Props> = {}) => { props = { ...props, ...change }; act(() => { root.render(<Harness {...props} />) }) }
const leave = () => { act(() => { root.unmount() }); mounted = false }
/** One step of the owner or the engine, and whatever follows from it without another wait. */
const settle = (step: () => void) => act(async () => { step(); await Promise.resolve() })
const answer = (state: PreflightState = answered()) => settle(() => { for (const done of waiting.splice(0)) done(state) })
const sent = () => vi.mocked(placeOrder).mock.calls
/** Keeps the acknowledgement back until the test gives it. */
function unacknowledged(): () => void {
  let give: () => void = () => undefined
  vi.mocked(placeOrder).mockReturnValue(new Promise((done) => { give = () => { done(PLACED) } }))
  return () => { give() }
}
/** An order in the dialog, confirmed, with its new check still unanswered. */
async function rechecking(): Promise<void> {
  show({ state: answered() })
  await settle(() => { flow.press() })
  await settle(() => { flow.commit() })
}
/** A quick press while the button still shows its last figures and a newer check is on its way, so the press has to wait. */
async function quickPressed(): Promise<void> {
  show({ quick: true, state: answered({ pending: true }) })
  await settle(() => { flow.press() })
}

beforeEach(() => {
  vi.mocked(placeOrder).mockReset().mockResolvedValue(PLACED)
  shown = []
  waiting = []
  props = { ticket, ask: 2.1, bid: 2, quick: false, state: { status: 'checking' }, lock: null }
  root = createRoot(document.createElement('div'))
  mounted = true
})
afterEach(() => { if (mounted) leave(); vi.useRealTimers() })

describe('a price that moves by itself (REQ-UI-019)', () => {
  it('keeps the order staged as it was shown', async () => {
    show({ state: answered() })
    await settle(() => { flow.press() })
    show({ ask: 2.25 })
    expect(flow.staged?.request.limit_px).toBe('2.1')
    expect(flow.notice).toBeNull()
  })
  it('restages with the request the new numbers are for, and sends that one', async () => {
    show({ state: answered() })
    await settle(() => { flow.press() })
    show({ bid: 2.15, ask: 2.25 })
    await settle(() => { flow.commit() })
    await answer(answered({ ask: 2.25, bid: 2.15, ttl: 10_000 }))
    expect(sent()).toEqual([])
    await settle(() => { flow.commit() })
    expect(sent()[0]?.[0].limit_px).toBe('2.25')
  })
  it('does not send after an expired check whose numbers have changed', async () => {
    await rechecking()
    await answer(answered({ cost: '4300.00' }))
    expect(sent()).toEqual([])
    expect(flow.staged?.result.resolved.cost).toBe('4300.00')
  })
})

describe('the bid of a staged order', () => {
  it('is the page bid the price was made from, not the newer one of the answer', async () => {
    show({ state: answered({ bid: 2.15, ttl: 10_000 }) })
    await settle(() => { flow.press() })
    expect(flow.staged?.bid).toBe(2)
    show({ bid: 2.15 })
    await settle(() => { flow.commit() })
    expect(sent()).toEqual([])
    await answer(answered({ bid: 2.15 }))
    expect(flow.notice).toContain('the bid was 2.00 and is now 2.15')
  })
  it('is the page bid at the press, not the one the page shows when the first check answers', async () => {
    show()
    await settle(() => { flow.arm() })
    show({ bid: 2.15 })
    await answer()
    expect(flow.staged?.bid).toBe(2)
  })
  it('is compared with the bid of the answer it was staged with, before the page has followed', async () => {
    show({ state: answered({ bid: 2.15, ttl: 10_000 }) })
    await settle(() => { flow.press() })
    await settle(() => { flow.commit() })
    expect(sent()).toEqual([])
    await answer()
    expect(flow.notice).toContain('the bid is 2.00 on the page and was 2.15 in the check')
  })
  it('claims no order in time when only the answer it was staged with differs, which may be older than the page', async () => {
    show({ bid: 2.15, state: answered({ bid: 2, ttl: 30_000 }) })
    await settle(() => { flow.press() })
    await settle(() => { flow.commit() })
    await answer(answered({ bid: 2.15 }))
    expect(sent()).toHaveLength(0)
    expect(flow.notice).toBe('The price and its check do not match: the bid is 2.15 on the page and was 2.00 in the check. Nothing was sent. Check the new numbers and confirm again.')
  })
  it('after a restage is the page bid at the moment the new check was asked for', async () => {
    show({ state: answered() })
    await settle(() => { flow.press() })
    show({ bid: 2.15 })
    await settle(() => { flow.commit() })
    show({ bid: 2.3 })
    await answer(answered({ ask: 2.25, bid: 2.17, ttl: 10_000 }))
    expect(flow.staged?.bid).toBe(2.15)
    await settle(() => { flow.commit() })
    expect(sent()).toEqual([])
  })
  it('is compared again after the re-check: nothing goes when the market has moved meanwhile', async () => {
    await rechecking()
    show({ bid: 2.15 })
    await answer()
    expect(sent()).toEqual([])
    expect(flow.notice).toContain('the bid was 2.00 and is now 2.15')
  })
  it('is compared with the bid of the re-check too, which may be newer than the page', async () => {
    await rechecking()
    await answer(answered({ bid: 2.15 }))
    expect(sent()).toEqual([])
    expect(flow.notice).toContain('is now 2.15')
  })
})

describe('a run that is over', () => {
  it('leaves BUY working when the arm window passes while a check never answers', async () => {
    vi.useFakeTimers()
    show({ state: answered() })
    await settle(() => { flow.arm() })
    await settle(() => { flow.commit() })
    act(() => { vi.advanceTimersByTime(31_000) })
    expect(flow.notice).toContain('Disarmed')
    await settle(() => { flow.press() })
    expect(flow.staged?.mode).toBe('confirm')
  })
  it('does not release the run that came after it when it finishes late', async () => {
    await quickPressed()
    act(() => { flow.cancel() })
    await settle(() => { flow.press() })
    const [first, second] = waiting.splice(0)
    await settle(() => { first?.(answered()) })
    await settle(() => { flow.press() })
    await settle(() => { second?.(answered()) })
    await answer()
    expect(sent()).toHaveLength(1)
  })
  it('sends nothing when the ticket changes during the re-check', async () => {
    await rechecking()
    show({ ticket: smaller })
    await answer()
    expect(sent()).toEqual([])
    expect(flow.notice).toBe('The ticket changed, so the order was cancelled. Nothing was sent.')
  })
  it('sends nothing when the owner cancels during the re-check', async () => {
    await rechecking()
    act(() => { flow.cancel() })
    await answer()
    expect(sent()).toEqual([])
    expect(flow.staged).toBeNull()
  })
  it('sends nothing when the page is left during the re-check', async () => {
    await rechecking()
    leave()
    await answer()
    expect(sent()).toEqual([])
  })
  it('sends nothing when the page is left during a quick press', async () => {
    await quickPressed()
    leave()
    await answer()
    expect(sent()).toEqual([])
  })
  it('stages nothing when Esc takes it back during the first check', async () => {
    show()
    await settle(() => { flow.arm() })
    act(() => { flow.cancel() })
    await answer()
    expect(shown).toEqual([])
  })
  it('lets BUY work again after Cancel when a check never answers', async () => {
    await quickPressed()
    act(() => { flow.cancel() })
    waiting = []
    await settle(() => { flow.press() })
    await answer()
    expect(sent()).toHaveLength(1)
  })
  it('stages nothing when the ticket changes during the first check', async () => {
    show()
    await settle(() => { flow.arm() })
    show({ ticket: smaller })
    await answer()
    expect(shown).toEqual([])
    expect(flow.error).toBe(CHANGED)
  })
})

describe('one order for one decision', () => {
  it('sends one order when Confirm is pressed twice during the re-check', async () => {
    await rechecking()
    await settle(() => { flow.commit() })
    await answer()
    expect(sent()).toHaveLength(1)
  })
  it('sends one order for two quick presses', async () => {
    await quickPressed()
    await settle(() => { flow.press() })
    await answer()
    expect(sent()).toHaveLength(1)
  })
  it('sends one order when Confirm comes again between the acknowledgement and the redraw', async () => {
    const acknowledge = unacknowledged()
    show({ state: answered({ ttl: 10_000 }) })
    await settle(() => { flow.press() })
    await settle(() => { flow.commit() })
    await act(async () => { acknowledge(); await new Promise((done) => { setTimeout(done, 0) }); flow.commit() })
    expect(sent()).toHaveLength(1)
  })
  it('never says "Nothing was sent" about an order that is on its way', async () => {
    vi.useFakeTimers()
    unacknowledged()
    show({ state: answered({ ttl: 100_000 }) })
    await settle(() => { flow.arm() })
    await settle(() => { flow.commit() })
    act(() => { vi.advanceTimersByTime(31_000) })
    expect(flow.notice).toBeNull()
    show({ ticket: smaller })
    expect(flow.notice).toBeNull()
  })
})

describe('while an order is on its way, before the screen has said so', () => {
  it('takes neither Esc nor a second BUY', async () => {
    unacknowledged()
    show({ quick: true, state: answered() })
    await act(async () => {
      flow.press()
      await Promise.resolve()
      await Promise.resolve()
      flow.cancel()
      flow.press()
      await Promise.resolve()
      await Promise.resolve()
    })
    expect(sent()).toHaveLength(1)
  })
  it('does not say "Nothing was sent" when the arm window passes in that moment', async () => {
    vi.useFakeTimers()
    unacknowledged()
    show({ state: answered({ ttl: 100_000 }) })
    await settle(() => { flow.arm() })
    act(() => { flow.commit(); vi.advanceTimersByTime(31_000) })
    expect(flow.notice).toBeNull()
  })
  it('keeps the order on screen when Esc is pressed', async () => {
    unacknowledged()
    show({ state: answered({ ttl: 10_000 }) })
    await settle(() => { flow.press() })
    await settle(() => { flow.commit() })
    act(() => { flow.cancel() })
    expect(flow.staged).not.toBeNull()
  })
})

describe('a restage after an expired check', () => {
  it('does not send the staged request with a token checked for another price', async () => {
    show({ state: answered() })
    await settle(() => { flow.press() })
    show({ ask: 2.12 })
    await settle(() => { flow.commit() })
    await answer(answered({ ask: 2.12, price: '2.10' }))
    expect(sent()).toEqual([])
    expect(flow.staged?.request.limit_px).toBe('2.12')
  })
})

describe('quick mode', () => {
  it('sends nothing when the checked quantity is larger than the button showed', async () => {
    show({ quick: true, state: answered({ pending: true }) })
    await settle(() => { flow.press() })
    await answer(answered({ qty: 21 }))
    expect(sent()).toEqual([])
    expect(flow.error).toContain('it was 20 and is now 21')
  })
  it('sends a smaller quantity', async () => {
    show({ quick: true, state: answered({ pending: true }) })
    await settle(() => { flow.press() })
    await answer(answered({ qty: 19 }))
    expect(sent()[0]?.[1]).toBe(19)
  })
  it('sends nothing when the button showed no figures, and says to press again', async () => {
    show({ quick: true, state: { status: 'checking' } })
    await settle(() => { flow.press() })
    await answer()
    expect(sent()).toEqual([])
    expect(flow.error).toContain('Press BUY again')
  })
  it('sends nothing when the price is more than a tick from the one the button showed', async () => {
    show({ quick: true, ask: 2.25, state: answered({ pending: true }) })
    await settle(() => { flow.press() })
    await answer(answered({ ask: 2.25 }))
    expect(sent()).toEqual([])
    expect(flow.error).toContain('The market moved')
  })
  it('sends when the price has moved by one tick', async () => {
    show({ quick: true, ask: 2.15, state: answered({ pending: true }) })
    await settle(() => { flow.press() })
    await answer(answered({ ask: 2.15 }))
    expect(sent()).toHaveLength(1)
  })
  it('sends nothing when the ticket changes during the check', async () => {
    await quickPressed()
    show({ ticket: smaller })
    await answer()
    expect(sent()).toEqual([])
    expect(flow.error).toBe(CHANGED)
  })
})

describe('T-UI-058 a lock of the engine reaches the order flow, by button and by key alike', () => {
  const LOCK = 'The engine link is lost.'
  it('neither arms, nor stages, nor sends while locked', async () => {
    show({ state: answered(), lock: LOCK })
    await settle(() => { flow.arm() })
    await settle(() => { flow.press() })
    await settle(() => { flow.commit() })
    expect(flow.staged).toBeNull()
    expect(flow.notice).toContain(LOCK)
    expect(sent()).toEqual([])
  })
  it('drops an armed order when the lock comes', async () => {
    show({ state: answered() })
    await settle(() => { flow.arm() })
    expect(flow.staged?.mode).toBe('armed')
    show({ lock: LOCK })
    expect(flow.staged).toBeNull()
    await settle(() => { flow.commit() })
    expect(sent()).toEqual([])
  })
  it('sends nothing when the lock comes while a quick press waits for its check', async () => {
    await quickPressed()
    show({ lock: LOCK })
    await answer()
    expect(sent()).toEqual([])
  })
})
