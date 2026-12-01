// The health snapshot behind the Dashboard: one schema, one fetch. Fields the backend may leave out
// are optional here, so a missing value is "unknown" in the UI and never silently defaulted.
import { z } from 'zod'
import { getJson } from './http'

const nullableNum = z.number().nullish()

const delta50Leg = z.object({
  strike: nullableNum, delta: nullableNum, age_sec: nullableNum, bid: nullableNum, ask: nullableNum, status: z.string(),
})

const symbolInfo = z.object({
  chain_loaded: z.boolean(),
  greeks_count: z.number(),
  strikes: z.number(),
  delta50: z.object({ C: delta50Leg, P: delta50Leg }).optional(),
  expiry: z.string().nullish(),
  trading_class: z.string().nullish(),
  front_month: z.string().nullish(),
  option_underlying: z.string().nullish(),
  strike_range: z.string().nullish(),
  greeks_range: z.string().nullish(),
  atm_band: z.object({ atm: nullableNum, ready: z.boolean() }).nullish(),
  session_active: z.boolean().optional(),
})

const system = z.object({
  running: z.boolean(),
  pid: z.number().nullable(),
  broker_connected: z.boolean(),
  tastytrade_connected: z.boolean().optional(),
  tradier_connected: z.boolean().optional(),
  schwab_connected: z.boolean().optional(),
  dxfeed_connected: z.boolean().optional(),
  shutdown: z.boolean(),
  environment: z.string(),
  dry_run: z.boolean(),
})

const priceMeta = z.object({ source: z.string().nullish(), age_sec: nullableNum, stale: z.boolean().optional() })

const candle = z.object({
  symbol: z.string(), timeframe: z.string(), bars: z.number(), ok: z.boolean(), age_sec: nullableNum,
})

const data = z.object({
  system,
  prices: z.record(z.string(), nullableNum),
  prices_meta: z.record(z.string(), priceMeta).optional(),
  symbols: z.record(z.string(), symbolInfo),
  instrument: z.object({ primary_trade: z.string(), configured_trade: z.string().optional() }),
  mdm: z.object({ total: z.number(), limit: z.number(), by_owner: z.record(z.string(), z.number()) }),
  es_gate: z.object({ open: z.boolean(), label: z.string() }),
  candles: z.array(candle),
  es_2m_closes: z.array(z.number()),
  es_2m_timestamps: z.array(z.string()),
  greek_streaming: z.record(z.string(), z.number()),
  strategy_scanners: z.array(z.string()),
})

const processMetrics = z.object({
  memory_mb: z.number().optional(),
  memory_source: z.enum(['phys_footprint', 'rss']).optional(),
  restart_mb: z.number().optional(),
  rss_mb: z.number(),
  cpu_percent: z.number(),
  uptime_seconds: z.number(),
  memory_status: z.enum(['healthy', 'warning', 'critical']),
  threads: z.number(),
  open_fds: z.number().nullable(),
  gc_collections: z.number(),
  db_size_mb: z.number().nullable(),
})

const marketDataMetrics = z.object({
  slots_by_type: z.object({ prices: z.number(), greeks: z.number(), other: z.number() }),
  chain_contracts_expected: z.number(),
  chain_contracts_live: z.number(),
  timeframes_active: z.number(),
  total_bars_cached: z.number(),
})

const syncWorker = z.object({
  heartbeat_alive: z.boolean(),
  heartbeat_age_ms: z.number().nullable(),
  types: z.record(z.string(), z.object({ healthy: z.boolean(), age_ms: z.number().nullable() })),
})

const pipelineMonitor = z.object({
  components: z.record(z.string(), z.object({ status: z.string(), details: z.string() })),
  trading_safe: z.boolean(),
})

export const healthSnapshotSchema = z.object({
  status: z.string(),
  timestamp: z.string(),
  seq: z.number(),
  mode: z.string().optional(),
  source: z.string().optional(),
  data_source: z.string().optional(),
  degraded_reason: z.string().nullish(),
  runtime_info: z.object({
    data_source: z.string().optional(),
    runtime_event_mode: z.string().optional(),
    sync_ages: z.record(z.string(), z.number().nullable()).optional(),
  }).nullish(),
  v2_engine: z.object({ running: z.boolean(), shadow_mode: z.boolean(), active_trade_count: z.number() }).nullish(),
  sync_worker: syncWorker.nullish(),
  pipeline_monitor: pipelineMonitor.nullish(),
  broker_routing: z.object({ data_broker: z.string(), execution_broker: z.string() }).nullish(),
  process_metrics: processMetrics.nullish(),
  broker_metrics: z.object({ latency_ms: z.number().nullable(), last_ping_age_s: z.number().nullable() }).nullish(),
  market_data_metrics: marketDataMetrics.nullish(),
  data,
})

export type HealthSnapshot = z.infer<typeof healthSnapshotSchema>
export type SymbolInfo = z.infer<typeof symbolInfo>
export type Delta50Leg = z.infer<typeof delta50Leg>
export type CandleStatus = z.infer<typeof candle>

export const fetchHealth = () => getJson('/api/health/full', healthSnapshotSchema)

export type PipelineMonitor = z.infer<typeof pipelineMonitor>

/** Pipeline component health, polled on its own when the snapshot does not carry it. */
export const fetchPipeline = () => getJson('/api/health/pipeline', pipelineMonitor)
