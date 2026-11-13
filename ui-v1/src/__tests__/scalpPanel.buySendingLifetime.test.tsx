/**
 * KIRO-06 fix 8 — the BUY button's "sending" state ended on a fixed timer.
 *
 * Production defect (ScalpPanel.tsx handleBuy): setBuyState('sending') was
 * reset by setTimeout(..., 1500) regardless of the order POST. The page's
 * in-flight state was never passed in (ManualOrdersPage passed only
 * `disabled`), so a POST slower than 1.5 s left the button looking idle and
 * clickable while the order was still in flight.
 *
 * Expected: the button stays SENDING and disabled until the promise returned
 * by onBuy settles, ignores a second click meanwhile, and returns to idle on
 * both resolve and reject (the page shows the error, unchanged). There is no
 * timer that re-enables it while the request is pending. When onBuy returns
 * nothing (the confirm-dialog flow sends no request), the button is idle again.
 */
import { describe, it, expect, beforeAll, afterAll, beforeEach, afterEach, vi } from 'vitest'
import { act } from 'react'
import { installMiniDom, type MiniDomHandle } from './test-utils/miniDom'
import type { DeltaLadderSnapshot, DeltaLadderRow, ManualOrderState } from '../types/manual-orders'

vi.mock('../hooks/useConfig', () => ({ useConfigDomain: () => ({ data: undefined }) }))
vi.mock('../services/manualOrdersApi', () => ({ sendPreTradeAlert: vi.fn(() => Promise.resolve()) }))
vi.mock('../components/core/Toast', () => ({
  toast: { info: vi.fn(), success: vi.fn(), error: vi.fn(), warning: vi.fn() },
}))

import { ScalpPanel } from '../components/manual-orders/ScalpPanel'

const row = (strike: number, delta: number): DeltaLadderRow => ({
  delta_target: Math.round(Math.abs(delta) * 100), strike, contract_symbol: `ES${strike}`,
  delta, bid: 5, ask: 5.5,
} as DeltaLadderRow)

const SNAP = {
  type: 'full', symbol: 'ES', underlying_price: 6000, data_version: 1,
  timestamp: '2026-10-27T15:00:00+00:00', chain_expiry: '20261027',
  calls: [row(6000, 0.5), row(6010, 0.3), row(6020, 0.2)],
  puts: [row(5990, -0.3)],
} as unknown as DeltaLadderSnapshot

const STATE: ManualOrderState = {
  symbol: 'ES', selectedStrike: null, selectedRight: null, quantity: 1, orderType: 'limit',
  limitPrice: null, sellPercentage: 10, trgMode: false, confirmDialogOpen: false, preflightResult: null,
}

// ── miniDom helpers ─────────────────────────────────────────────────────────
type Node = { nodeName: string; childNodes: Node[]; textContent: string } & Record<string, unknown>
function findAll(n: Node, pred: (n: Node) => boolean, out: Node[] = []): Node[] {
  if (pred(n)) out.push(n)
  for (const c of n.childNodes ?? []) findAll(c, pred, out)
  return out
}
function reactProps(n: Node): Record<string, unknown> {
  const key = Object.keys(n).find(k => k.startsWith('__reactProps$'))
  if (!key) throw new Error('no react props on node')
  return n[key] as Record<string, unknown>
}

let dom: MiniDomHandle
let container: Node
beforeAll(() => { dom = installMiniDom() })
afterAll(() => { dom.uninstall() })
beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'Date'] })
  vi.setSystemTime(new Date('2026-10-27T15:00:00Z'))
})
afterEach(() => { vi.useRealTimers() })

async function flush() {
  for (let i = 0; i < 5; i++) await act(async () => { await Promise.resolve() })
}
async function advance(ms: number) {
  await act(async () => { await vi.advanceTimersByTimeAsync(ms) })
  await flush()
}
async function mount(onBuy: (p: unknown) => void | Promise<unknown>) {
  const { createRoot } = await import('react-dom/client')
  container = dom.container() as unknown as Node
  const root = createRoot(container as unknown as Element)
  await act(async () => {
    root.render(
      <ScalpPanel snapshot={SNAP} state={STATE} onStateChange={() => {}} onBuy={onBuy}
        disabled={false} selectedBroker="ibkr" />,
    )
  })
  await flush()
  return root
}
/** The BUY button: the only button whose label is BUY … / SENDING… */
function buyButton(): Node {
  const btns = findAll(container, n => n.nodeName === 'BUTTON' && /BUY \d+ @|SENDING/.test(n.textContent))
  expect(btns, 'BUY button not rendered').toHaveLength(1)
  return btns[0]
}
const label = () => buyButton().textContent
const isDisabled = () => reactProps(buyButton()).disabled === true
async function click() {
  await act(async () => { (reactProps(buyButton()).onClick as () => void)() })
  await flush()
}
function deferred() {
  let resolve!: () => void, reject!: (e: Error) => void
  const promise = new Promise<void>((res, rej) => { resolve = res; reject = rej })
  return { promise, resolve, reject }
}

describe('ScalpPanel BUY button: sending lasts as long as the order request', () => {
  it('slow onBuy (3 s): still sending at 2 s, no second submit, idle after resolve', async () => {
    const d = deferred()
    const onBuy = vi.fn(() => d.promise)
    const root = await mount(onBuy)
    expect(label()).toMatch(/BUY \d+ @/)
    expect(isDisabled()).toBe(false)

    await click()
    expect(onBuy).toHaveBeenCalledTimes(1)
    expect(label()).toMatch(/SENDING/)

    await advance(2_000)
    expect(label(), 'button re-enabled at 2 s while the POST is still pending').toMatch(/SENDING/)
    expect(isDisabled()).toBe(true)
    await click()
    expect(onBuy, 'second submit while the first is in flight').toHaveBeenCalledTimes(1)

    await advance(1_000)
    await act(async () => { d.resolve() })
    await flush()
    expect(label()).toMatch(/BUY \d+ @/)
    expect(isDisabled()).toBe(false)
    await act(async () => { root.unmount() })
  })

  it('rejected onBuy: sending until the rejection, then idle and clickable again', async () => {
    const d = deferred()
    const onBuy = vi.fn(() => d.promise)
    const root = await mount(onBuy)
    await click()
    await advance(2_000)
    expect(label()).toMatch(/SENDING/)
    await act(async () => { d.reject(new Error('Network error')) })
    await flush()
    expect(label()).toMatch(/BUY \d+ @/)
    expect(isDisabled()).toBe(false)
    await click()
    expect(onBuy).toHaveBeenCalledTimes(2)
    await act(async () => { d.resolve() })
    await act(async () => { root.unmount() })
  })

  it('onBuy that sends no request (confirm-dialog flow) leaves the button idle', async () => {
    const onBuy = vi.fn(() => undefined)
    const root = await mount(onBuy)
    await click()
    expect(onBuy).toHaveBeenCalledTimes(1)
    expect(label()).toMatch(/BUY \d+ @/)
    expect(isDisabled()).toBe(false)
    await act(async () => { root.unmount() })
  })
})
