/**
 * KIRO-06 fix 2 — Live Feed rows must re-render only when their own trade changed.
 *
 * Production defect (measured 2026-10-26): with 386 trades the Live Feed page
 * took a ~245 ms long task on every 5 s poll and re-rendered every row (and
 * every cell inside it) on each page render. Root cause: LiveFeedPage rebuilt
 * the per-trade grouping on every render and rendered rows inline in
 * tradeOrder.map, so a poll that changed one trade (or only the header's
 * system/total fields) re-rendered all rows.
 *
 * Expected: a page re-render whose items are unchanged renders 0 rows; a poll
 * that changes one trade's events renders exactly that 1 row. All rows stay
 * mounted and visible (no row limit; operator decision).
 *
 * Row renders are counted through RuleChecklist: every fixture trade has one
 * STRATEGY rule, so each row render renders exactly one RuleChecklist, named
 * after its trade.
 */
import { describe, it, expect, beforeAll, afterAll, vi } from 'vitest'
import { act } from 'react'
import { installMiniDom, type MiniDomHandle } from './test-utils/miniDom'

type Item = {
  id: string; trade_id: string; session_trade_num: number; bucket: string; stage: string
  title: string; timestamp: string; details: string[]; direction: string; symbol: string
}
type Json = {
  status: string
  data: {
    system: { running: boolean; broker_connected: boolean; environment: string }
    items: Item[]; bucket_counts: Record<string, number>; total: number
    trade_outcomes: Record<string, unknown>
  }
}

const h = vi.hoisted(() => {
  const listeners = new Set<() => void>()
  const store: { json: unknown } = { json: undefined }
  const rowRenders: Record<string, number> = {}
  return {
    store, rowRenders,
    subscribe: (cb: () => void) => { listeners.add(cb); return () => { listeners.delete(cb) } },
    get: () => store.json,
    publish: (json: unknown) => { store.json = json; for (const l of listeners) l() },
  }
})

// useApi stands in for React Query: it returns exactly the object the test
// publishes, so the test controls reference identity the way structural
// sharing does in production (unchanged items keep their references).
vi.mock('../hooks/useApi', async () => {
  const React = await import('react')
  return { useApi: () => ({ data: React.useSyncExternalStore(h.subscribe, h.get) }) }
})
vi.mock('../components/trading/RuleChecklist', async (importActual) => {
  const actual = await importActual<typeof import('../components/trading/RuleChecklist')>()
  return {
    ...actual,
    RuleChecklist: ({ rules }: { rules: Array<{ name: string }> }) => {
      const tid = rules[0]?.name ?? '?'
      h.rowRenders[tid] = (h.rowRenders[tid] ?? 0) + 1
      return null
    },
  }
})

const N = 400
function tradeItems(n: number, orderStage = 'buy_submitted'): Item[] {
  const tid = `T${n}`
  const base = { trade_id: tid, session_trade_num: n, direction: 'CALL', symbol: 'ES', timestamp: '2026-10-26T14:00:00Z' }
  return [
    { ...base, id: `${tid}-scan`, bucket: 'SCANNER', stage: 'scanner_signal', title: 'signal', details: ['Scanner: s1'] },
    { ...base, id: `${tid}-strat`, bucket: 'STRATEGY', stage: 'strategy_pass', title: 'pass', details: ['Strategy: s1', `Rule/${tid}: ✅ passed`] },
    { ...base, id: `${tid}-pre`, bucket: 'PRETRADE', stage: 'option_selected', title: 'option', details: ['Contract: ES 5800C'] },
    { ...base, id: `${tid}-ord`, bucket: 'ORDER', stage: orderStage, title: orderStage, details: ['Qty: 1'] },
  ]
}
function feed(items: Item[], running = true): Json {
  return {
    status: 'live',
    data: {
      system: { running, broker_connected: true, environment: 'paper' },
      items, bucket_counts: {}, total: items.length, trade_outcomes: {},
    },
  }
}
function resetCounts() { for (const k of Object.keys(h.rowRenders)) delete h.rowRenders[k] }
function totalRenders() { return Object.values(h.rowRenders).reduce((a, b) => a + b, 0) }

let dom: MiniDomHandle
const realFetch = globalThis.fetch
beforeAll(() => {
  dom = installMiniDom()
  globalThis.fetch = (() => new Promise(() => {})) as typeof fetch
})
afterAll(() => {
  globalThis.fetch = realFetch
  dom.uninstall()
})

describe('LiveFeedPage rows', () => {
  it('re-render only the trade whose events changed', async () => {
    const { createRoot } = await import('react-dom/client')
    const { LiveFeedPage } = await import('../pages/LiveFeedPage')

    const perTrade: Item[][] = Array.from({ length: N }, (_, i) => tradeItems(i + 1))
    const items1 = perTrade.flat()
    h.publish(feed(items1))

    const root = createRoot(dom.container() as unknown as Element)
    await act(async () => { root.render(<LiveFeedPage />) })
    expect(totalRenders(), 'every trade row renders once on mount').toBe(N)
    expect(Object.keys(h.rowRenders)).toHaveLength(N)

    // Page re-render with identical items (only the header's system field changed).
    resetCounts()
    await act(async () => { h.publish(feed(items1, false)) })
    expect(totalRenders(), 'rows re-rendered although no trade changed').toBe(0)

    // One trade's ORDER event changes; every other item keeps its reference.
    resetCounts()
    const k = 137
    const changed = perTrade.map((arr, i) => (i === k - 1 ? tradeItems(k, 'buy_filled') : arr))
    await act(async () => { h.publish(feed(changed.flat(), false)) })
    expect(h.rowRenders, 'exactly the changed trade re-renders').toEqual({ [`T${k}`]: 1 })

    await act(async () => { root.unmount() })
  })
})
