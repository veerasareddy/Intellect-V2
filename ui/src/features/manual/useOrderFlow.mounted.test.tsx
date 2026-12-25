// @vitest-environment jsdom
// What may still happen when the pre-flight answers late: the owner has moved on while the check was running.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { placeOrder, type Preflight, type TicketRequest } from '@/data/manual'
import { useOrderFlow, type OrderFlow, type Staged } from './useOrderFlow'
import type { PreflightState } from './usePreflight'

vi.mock('@/data/manual', () => ({ placeOrder: vi.fn(() => Promise.resolve({ ok: true, data: { order_id: 'o', trade_id: 't' } })) }))
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const request: TicketRequest = { contract_id: 'c', order_type: 'LMT', limit_px: '2.1', qty_mode: 'AUTO', qty: 0, capital: 5000, target: { enabled: true, pct: 25 } }
/** An answer whose token has already run out, so confirming has to check again. */
const result: Preflight = {
  token: 't', expires_in_ms: 0, can_submit: true, blocking: null, checks: [], warnings: [], quote: { bid: 2, ask: 2.1, mid: 2.05, tick: 0.05 },
  resolved: { qty: 20, price: '2.10', cost: '4200.00', one_contract: '210.00', left_over: '0.00', capped: false, target_px: '2.65', target_gain: '1100.00', max_loss: '4200.00' },
}
const ready: PreflightState = { status: 'ready', request, result, at: 0, pending: false }

let root: Root
let flow: OrderFlow
/** Every staged order any render showed. */
let shown: Staged[] = []
let waiting: ((state: PreflightState) => void)[] = []
const refresh = (): Promise<PreflightState> => new Promise((done) => { waiting.push(done) })

function Harness({ choices, state, quick }: { choices: string; state: PreflightState; quick: boolean }) {
  flow = useOrderFlow({ request, choices, preflight: { state, refresh }, bid: 2, tick: 0.05, quick, armWindowS: 30, summary: 'BUY', onPlaced: () => undefined })
  if (flow.staged) shown.push(flow.staged)
  return null
}
const ticket = (choices: string, state: PreflightState = ready, quick = false) => { act(() => { root.render(<Harness choices={choices} state={state} quick={quick} />) }) }
/** One step of the owner or the engine, and whatever follows from it without another wait. */
const settle = (step: () => void) => act(async () => { step(); await Promise.resolve() })
const late = () => settle(() => { for (const done of waiting.splice(0)) done(ready) })

beforeEach(() => {
  vi.mocked(placeOrder).mockClear()
  shown = []
  waiting = []
  root = createRoot(document.createElement('div'))
})
afterEach(() => { act(() => { root.unmount() }) })

/** An order in the dialog, confirmed, with its new check still unanswered. */
async function rechecking(): Promise<void> {
  ticket('asked')
  await settle(() => { flow.press() })
  await settle(() => { flow.commit() })
}

describe('useOrderFlow while a check is running (REQ-UI-019)', () => {
  it('sends the order when nothing has changed by the time the check answers', async () => {
    await rechecking()
    await late()
    expect(placeOrder).toHaveBeenCalledTimes(1)
  })
  it('sends nothing when the ticket changes during the re-check', async () => {
    await rechecking()
    ticket('changed')
    await late()
    expect(placeOrder).not.toHaveBeenCalled()
    expect(flow.notice).toBe('The ticket changed, so the order was cancelled. Nothing was sent.')
  })
  it('sends nothing when the owner cancels during the re-check', async () => {
    await rechecking()
    act(() => { flow.cancel() })
    await late()
    expect(placeOrder).not.toHaveBeenCalled()
    expect(flow.staged).toBeNull()
  })
  it('stages nothing when the ticket changes during the first check', async () => {
    ticket('asked', { status: 'checking' })
    act(() => { flow.arm() })
    ticket('changed', { status: 'checking' })
    await late()
    expect(shown).toEqual([])
    expect(flow.error).toBe('The ticket changed while it was being checked. Try again.')
  })
  it('sends one order when Confirm is pressed twice during the re-check', async () => {
    await rechecking()
    await settle(() => { flow.commit() })
    await late()
    expect(placeOrder).toHaveBeenCalledTimes(1)
  })
  it('sends one order for two quick presses', async () => {
    ticket('asked', { status: 'checking' }, true)
    await settle(() => { flow.press() })
    await settle(() => { flow.press() })
    await late()
    expect(placeOrder).toHaveBeenCalledTimes(1)
  })
  it('sends nothing in quick mode when the ticket changes during the check', async () => {
    ticket('asked', { status: 'checking' }, true)
    await settle(() => { flow.press() })
    ticket('changed', { status: 'checking' }, true)
    await late()
    expect(placeOrder).not.toHaveBeenCalled()
    expect(flow.error).toBe('The ticket changed while it was being checked. Try again.')
  })
})
