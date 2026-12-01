// The status strip at the bottom of the Dashboard: one dot per check, grouped by broker and engine.
// true = healthy, null = loading / not applicable (never alarming), false = failed.
// A failure is amber while trading is still safe, and red only when trading is blocked.
import type { HealthSnapshot, PipelineMonitor } from '@/data/health'

export type DotState = boolean | null
type DotTone = 'ok' | 'idle' | 'warn' | 'bad'

export interface Dot {
  readonly label: string
  readonly state: DotState
  readonly tip: string
}

export interface Section {
  readonly tag: string
  /** Null means the venue is not connected: show "offline" instead of dots. */
  readonly dots: readonly Dot[] | null
}

export interface PipelineView {
  readonly safe: boolean
  readonly sections: readonly Section[]
}

const COMPONENT_LABEL: Readonly<Record<string, string>> = {
  ib_connection: 'ib', order_status_cache: 'orders', portfolio_cache: 'portfolio', fill_dispatcher: 'fills', execution_pipeline: 'exec pipeline',
}

export const dotTone = (state: DotState, safe: boolean): DotTone =>
  state === true ? 'ok' : state === null ? 'idle' : safe ? 'warn' : 'bad'

function twsDots(monitor: PipelineMonitor | null | undefined, brokerConnected: boolean): readonly Dot[] {
  const components = monitor?.components
  if (components && Object.keys(components).length > 0) {
    return Object.entries(components).map(([key, c]) => {
      const status = c.status.toUpperCase()
      return {
        label: COMPONENT_LABEL[key] ?? key.replace(/_/g, ' '),
        state: status === 'HEALTHY' ? true : status === 'DEGRADED' ? null : brokerConnected ? false : null,
        tip: brokerConnected ? (c.details || c.status) : 'N/A (broker offline)',
      }
    })
  }
  if (!brokerConnected) return [{ label: 'ib', state: null, tip: 'broker offline' }]
  return ['ib', 'orders', 'portfolio', 'fills'].map((label) => ({ label, state: null, tip: 'loading' }))
}

function syncState(snapshot: HealthSnapshot, key: string): DotState {
  const type = snapshot.sync_worker?.types[key]
  return type ? type.healthy : null
}

function instrumentDots(snapshot: HealthSnapshot, symbol: string): readonly Dot[] {
  const greeks = snapshot.data.greek_streaming[symbol] ?? 0
  const chain = snapshot.data.symbols[symbol]
  return [
    { label: 'greeks', state: greeks > 0, tip: `${String(greeks)} streaming` },
    {
      label: 'chain',
      state: chain ? chain.chain_loaded && chain.greeks_count > 0 : false,
      tip: chain ? `${String(chain.strikes)} strikes · ${String(chain.greeks_count)} greeks` : 'not loaded',
    },
  ]
}

function engineDots(snapshot: HealthSnapshot): readonly Dot[] {
  const engine = snapshot.v2_engine
  const total = Object.values(snapshot.data.greek_streaming).reduce((a, b) => a + b, 0)
  return [
    { label: 'v2', state: engine ? engine.running : null, tip: engine ? `${String(engine.active_trade_count)} trades${engine.shadow_mode ? ' · shadow' : ''}` : 'not started' },
    { label: 'mkt data', state: total > 0, tip: `${String(total)} greeks streaming across all symbols` },
  ]
}

export function pipelineView(snapshot: HealthSnapshot | null, fallback: PipelineMonitor | null): PipelineView {
  if (!snapshot) return { safe: true, sections: [] }
  const monitor = snapshot.pipeline_monitor ?? fallback
  const { system, instrument } = snapshot.data
  const symbol = (instrument.configured_trade ?? instrument.primary_trade).toUpperCase()
  const chain = snapshot.data.symbols[symbol]
  const greeks = snapshot.data.greek_streaming[symbol] ?? 0
  return {
    safe: monitor?.trading_safe ?? true,
    sections: [
      { tag: 'TWS', dots: system.broker_connected ? twsDots(monitor, true) : null },
      {
        tag: 'DXFeed',
        dots: system.dxfeed_connected
          ? [
              { label: 'prices', state: syncState(snapshot, 'prices'), tip: 'streaming' },
              { label: 'greeks', state: greeks > 0, tip: String(greeks) },
              { label: 'chain', state: chain ? chain.chain_loaded : null, tip: chain ? `${String(chain.strikes)} strikes` : '' },
            ]
          : null,
      },
      {
        tag: 'Tastytrade',
        dots: system.tastytrade_connected
          ? [{ label: 'exec', state: true, tip: 'order gateway ready' }, { label: 'account', state: true, tip: 'connected' }]
          : null,
      },
      { tag: symbol, dots: instrumentDots(snapshot, symbol) },
      { tag: 'engine', dots: engineDots(snapshot) },
    ],
  }
}
