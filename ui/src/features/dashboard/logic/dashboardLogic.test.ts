import { describe, expect, it } from 'vitest'
import type { HealthSnapshot } from '@/data/health'
import { chainReadiness, flowReadiness, optionBarsItem } from './readiness'
import { RESTART_WINDOW_MS, checklist, isBack, parseSavedRestart, readyMessage, startupOf } from './restart'
import { dotTone, pipelineView } from './pipelineView'

interface Overrides {
  broker?: boolean; dxfeed?: boolean; tasty?: boolean; status?: string
  monitor?: { trading_safe: boolean; components: Record<string, { status: string; details: string }> } | null
  prices?: Record<string, number | null>; chains?: string[]; greeks?: Record<string, number>
}

function snap(o: Overrides = {}): HealthSnapshot {
  const symbols = Object.fromEntries((o.chains ?? []).map((s) => [s, { chain_loaded: true, greeks_count: 10, strikes: 41 }]))
  return {
    status: o.status ?? 'live', timestamp: '2026-11-16T15:00:00Z', seq: 1,
    pipeline_monitor: o.monitor ?? null,
    data: {
      system: { running: true, shutdown: false, pid: 1, broker_connected: o.broker ?? true, dxfeed_connected: o.dxfeed ?? false, tastytrade_connected: o.tasty ?? false, environment: 'paper', dry_run: false },
      prices: o.prices ?? { ES: 5900, SPX: 5950 }, symbols, instrument: { primary_trade: 'SPX', configured_trade: 'SPX' },
      mdm: { total: 1, limit: 95, by_owner: {} }, es_gate: { open: true, label: 'OPEN' }, candles: [], es_2m_closes: [], es_2m_timestamps: [],
      greek_streaming: o.greeks ?? { SPX: 82 }, strategy_scanners: [],
    },
  }
}

const healthy = { trading_safe: true, components: { ib_connection: { status: 'HEALTHY', details: 'ok' }, fill_dispatcher: { status: 'healthy', details: 'ok' } } }

describe('pipelineView', () => {
  it('shows a venue as offline when it is not connected', () => {
    const view = pipelineView(snap({ broker: false }), null)
    expect(view.sections.find((s) => s.tag === 'TWS')?.dots).toBeNull()
    expect(view.sections.find((s) => s.tag === 'DXFeed')?.dots).toBeNull()
  })

  it('maps component statuses, ignoring case, to short labels', () => {
    const dots = pipelineView(snap({ monitor: healthy }), null).sections[0]?.dots
    expect(dots?.map((d) => [d.label, d.state])).toEqual([['ib', true], ['fills', true]])
  })

  it('treats DEGRADED as loading and an unhealthy component as failed', () => {
    const monitor = { trading_safe: true, components: { ib_connection: { status: 'DEGRADED', details: '' }, order_status_cache: { status: 'DOWN', details: 'stuck' } } }
    const dots = pipelineView(snap({ monitor }), null).sections[0]?.dots
    expect(dots?.map((d) => d.state)).toEqual([null, false])
  })

  it('uses the fallback monitor when the snapshot carries none, and defaults to safe', () => {
    expect(pipelineView(snap(), { trading_safe: false, components: {} }).safe).toBe(false)
    expect(pipelineView(snap(), null).safe).toBe(true)
  })

  it('shows loading dots for a connected broker with no component data yet', () => {
    const dots = pipelineView(snap(), null).sections[0]?.dots
    expect(dots).toHaveLength(4)
    expect(dots?.every((d) => d.state === null)).toBe(true)
  })

  it('reports the instrument chain and greeks', () => {
    const view = pipelineView(snap({ chains: ['SPX'] }), null)
    const spx = view.sections.find((s) => s.tag === 'SPX')
    expect(spx?.dots?.map((d) => d.state)).toEqual([true, true])
    expect(pipelineView(snap({ greeks: {} }), null).sections.find((s) => s.tag === 'SPX')?.dots?.map((d) => d.state)).toEqual([false, false])
  })

  it('makes a failure amber while safe and red only when trading is blocked', () => {
    expect(dotTone(false, true)).toBe('warn')
    expect(dotTone(false, false)).toBe('bad')
    expect(dotTone(null, false)).toBe('idle')
    expect(dotTone(true, false)).toBe('ok')
  })
})

describe('readiness', () => {
  it('says Outside RTH, Ready, Warming or Loading for a chain', () => {
    expect(chainReadiness(undefined)).toEqual({ tone: 'loading', text: 'Loading' })
    expect(chainReadiness({ chain_loaded: false, greeks_count: 4, strikes: 0 })).toEqual({ tone: 'loading', text: 'Warming' })
    expect(chainReadiness({ chain_loaded: true, greeks_count: 4, strikes: 0 })).toEqual({ tone: 'ready', text: 'Ready' })
    expect(chainReadiness({ chain_loaded: true, greeks_count: 4, strikes: 0, session_active: false })).toEqual({ tone: 'closed', text: 'Outside RTH' })
  })

  it('moves flow from loading to ready after ten samples, and fails honestly', () => {
    expect(flowReadiness(null, 0).text).toBe('Loading')
    expect(flowReadiness({ status: 'warming' }, 0).text).toBe('Warming (0)')
    expect(flowReadiness({ status: 'live' }, 5).text).toBe('Warming (5)')
    expect(flowReadiness({ status: 'live' }, 11).tone).toBe('ready')
    expect(flowReadiness({ status: 'failed' }, 50)).toEqual({ tone: 'failed', text: 'No data' })
  })

  it('grades option-history readiness and hides when there is nothing to show', () => {
    const base = { symbol: 'SPX', strikes_total: 100, strikes_ready: 71, strikes_warming: 20, strikes_empty: 9, pct_ready: 71, eta_minutes: 12, vog_min_bars: 200, moxy_warm_bars: 50, window_sessions: 5, window_bars: 975, strikes_vog_ready: 71, strikes_moxy_warm: 80, strikes_full_history: 10, ready: false, gate_pct: 100, data_source: 'dxfeed', last_topup_at: '2026-11-12T15:30:00.000Z', next_topup_at: '2026-11-12T16:00:00.000Z', states: { COMPLETE: 71, FILLING: 20, GAPPED: 0, LISTED_LATE: 0, VENDOR_UNAVAILABLE: 0, UNFILLED: 9 }, excluded: [] }
    expect(optionBarsItem(null)).toBeNull()
    expect(optionBarsItem({ ...base, strikes_total: 0 })).toBeNull()
    expect(optionBarsItem({ ...base, pct_ready: 100 })).toMatchObject({ tone: 'ready', text: 'Ready' })
    expect(optionBarsItem({ ...base, pct_ready: 85 })).toMatchObject({ tone: 'loading', text: '85% (~12m)' })
    expect(optionBarsItem(base)).toMatchObject({ tone: 'error', text: '71% ⚠ ~12m' })
    expect(optionBarsItem(base)?.title).toContain('20 warming, 9 not started')
    expect(optionBarsItem(base)?.title).not.toContain('left out')
    expect(optionBarsItem({ ...base, pct_ready: 100, states: { ...base.states, LISTED_LATE: 24 } })?.title).toContain('24 listed late or unavailable, left out')
  })
})

describe('restart', () => {
  it('is back only when live, connected and priced', () => {
    expect(isBack(snap())).toBe(true)
    expect(isBack(snap({ status: 'degraded' }))).toBe(false)
    expect(isBack(snap({ broker: false }))).toBe(false)
    expect(isBack(snap({ prices: {} }))).toBe(false)
  })

  it('builds the checklist from what has come up', () => {
    expect(checklist(startupOf(snap({ broker: false, prices: {} })))).toBe('… IBKR  … Prices  … Chains')
    expect(checklist(startupOf(snap({ chains: ['SPX'] })))).toBe('✓ IBKR  ✓ Prices  ✓ Chains (SPX)  ✓ Greeks')
    expect(readyMessage(snap({ chains: ['SPX'] }))).toContain('🔵 PAPER')
  })

  it('only resumes a restart saved within the last 90 seconds', () => {
    const saved = JSON.stringify({ ts: 1000, notice: '⏳ Stopping services…' })
    expect(parseSavedRestart(saved, 1000 + RESTART_WINDOW_MS - 1)?.notice).toBe('⏳ Stopping services…')
    expect(parseSavedRestart(saved, 1000 + RESTART_WINDOW_MS)).toBeNull()
    expect(parseSavedRestart(null, 0)).toBeNull()
    expect(parseSavedRestart('not json', 0)).toBeNull()
    expect(parseSavedRestart('{"ts":"x"}', 0)).toBeNull()
  })
})
