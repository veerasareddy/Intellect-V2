import type {
  AlertsFullSnapshot,
  AnalyticsFullSnapshot,
  ChainData,
  ConfigDomainListItem,
  ConfigDomainPayload,
  ConfigExportPayload,
  ConfigMeta,
  ConfigValidationResult,
  Envelope,
  FeatureTogglePayload,
  FlowPoint,
  FlowSnapshot,
  HealthFullSnapshot,
  InstrumentSummary,
  MOCImbalanceData,
  OrderPositionRow,
  OrdersFullSnapshot,
  PortfolioFullSnapshot,
  PriceRow,
  RejectionsFullSnapshot,
  ReadinessRow,
  SystemStatus,
  TradeActionResult,
  UiPreferencesPayload,
  WatchdogFullSnapshot,
  WealthFullSnapshot,
  WealthModelsResponse,
  WorkingOrderRow,
} from '../types/api'
import { apiUrl } from '../config'

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const url = apiUrl(path)
  // Timeout: trade actions (sell, cancel) should never take more than 15s.
  // Without this, a deadlocked backend leaves the UI stuck at "Placing..." forever.
  const controller = new AbortController()
  const timeoutId = setTimeout(() => controller.abort(), 15_000)
  // An optional caller signal (e.g. a cancelled background prewarm) aborts the
  // same request; the 15 s timeout still applies. A caller abort rejects with
  // the AbortError itself, never the timeout message. Callers that pass no
  // signal are unchanged.
  const callerSignal = init?.signal ?? undefined
  const onCallerAbort = () => controller.abort()
  if (callerSignal) {
    if (callerSignal.aborted) controller.abort()
    else callerSignal.addEventListener('abort', onCallerAbort, { once: true })
  }
  try {
    return await apiFetch<T>(url, init, controller, timeoutId, callerSignal)
  } finally {
    callerSignal?.removeEventListener('abort', onCallerAbort)
  }
}

async function apiFetch<T>(
  url: string,
  init: RequestInit | undefined,
  controller: AbortController,
  timeoutId: ReturnType<typeof setTimeout>,
  callerSignal: AbortSignal | undefined,
): Promise<T> {
  let res: Response
  try {
    res = await fetch(url, {
      cache: 'no-store',
      headers: { 'Content-Type': 'application/json' },
      ...init,
      signal: controller.signal,
    })
  } catch (err) {
    clearTimeout(timeoutId)
    if (err instanceof DOMException && err.name === 'AbortError') {
      if (callerSignal?.aborted) throw err
      throw new Error('Request timed out — backend may be busy. Try again.')
    }
    throw err
  }
  clearTimeout(timeoutId)
  if (!res.ok) {
    let message = `HTTP ${res.status}`
    try {
      const payload = await res.json()
      const detail = payload?.detail
      if (typeof detail === 'string') {
        message = detail
      } else if (detail && typeof detail === 'object') {
        // Preflight gate returns { message, failed_checks }
        message = detail.message || JSON.stringify(detail)
        if (detail.failed_checks) {
          const checks = detail.failed_checks as Array<{ name: string; expected: string; actual: string; description: string }>
          const reasons = checks.map((c: { name: string; description: string; expected: string; actual: string }) => `${c.description} (expected: ${c.expected}, got: ${c.actual})`).join('\n')
          message = `${message}\n\n${reasons}`
        }
      } else {
        message = payload?.error || payload?.reason || message
      }
    } catch {
      // Ignore JSON parsing errors on unsuccessful responses.
    }
    throw new Error(message)
  }
  return res.json()
}

function withEnv(path: string, env?: string): string {
  if (!env) return path
  const joiner = path.includes('?') ? '&' : '?'
  return `${path}${joiner}env=${encodeURIComponent(env)}`
}

export const getPrices = () => api<Envelope<PriceRow[]>>('/api/prices')
export const getFlow = (symbol: string) => api<Envelope<FlowSnapshot>>(`/api/flow/${symbol}`)
export const getFlowHistory = (symbol: string, limit = 60) => api<Envelope<FlowPoint[]>>(`/api/flow/${symbol}/history?limit=${limit}`)
export const getReadiness = () => api<Envelope<ReadinessRow[]>>('/api/readiness')
export const getChain = (symbol: 'SPX' | 'ES') => api<Envelope<ChainData>>(`/api/chains/${symbol}`)
export const getInstrumentSummary = () => api<Envelope<InstrumentSummary>>('/api/instrument/summary')
export const getSystemStatus = () => api<Envelope<SystemStatus>>('/api/system/status')
export const getConfigMeta = (env?: string) => api<Envelope<ConfigMeta>>(withEnv('/api/config/meta', env))
export const getConfigDomains = (env?: string) => api<Envelope<ConfigDomainListItem[]>>(withEnv('/api/config/domains', env))
export const getConfigDomain = (domain: string, env?: string) => api<Envelope<ConfigDomainPayload>>(withEnv(`/api/config/domain/${domain}`, env))
export const saveConfigDomain = (domain: string, values: Record<string, unknown>, env?: string) => api<Envelope<ConfigDomainPayload>>(withEnv(`/api/config/domain/${domain}`, env), { method: 'PUT', body: JSON.stringify({ values }) })
export const getFeatureToggles = (env?: string) => api<Envelope<FeatureTogglePayload>>(withEnv('/api/config/feature-toggles', env))
export const saveFeatureToggles = (values: Record<string, boolean>, env?: string) => api<Envelope<FeatureTogglePayload>>(withEnv('/api/config/feature-toggles', env), { method: 'PUT', body: JSON.stringify({ values }) })
export const getUiPreferences = (env?: string) => api<Envelope<UiPreferencesPayload>>(withEnv('/api/config/ui-preferences', env))
export const saveUiPreferences = (values: Record<string, unknown>, env?: string) => api<Envelope<UiPreferencesPayload>>(withEnv('/api/config/ui-preferences', env), { method: 'PUT', body: JSON.stringify({ values }) })
export const getConfigExport = (env?: string) => api<Envelope<ConfigExportPayload>>(withEnv('/api/config/export', env))
export const buildConfigDownloadExportUrl = (dir: string) => `/api/config/download-export?dir=${encodeURIComponent(dir)}`
export const getConfigAuditLog = (limit = 25, env?: string) => api<Envelope<any[]>>(withEnv(`/api/config/audit-log?limit=${limit}`, env))
export const getRuntimeState = () => api<Envelope<any>>('/api/config/runtime-state')
export const applyConfig = (source: string, env?: string) => api<Envelope<any>>(withEnv('/api/config/apply', env), { method: 'POST', body: JSON.stringify({ source }) })
export const validateConfig = (env?: string) => api<Envelope<ConfigValidationResult>>(withEnv('/api/config/validate', env))
export const switchConfigEnvironment = (environment: string, restart: boolean = false) => api<Envelope<any>>('/api/config/switch-env', { method: 'POST', body: JSON.stringify({ environment, restart }) })
export const restartConfig = (env?: string) => api<Envelope<any>>(withEnv('/api/config/restart', env), { method: 'POST' })
export const getGreeksStatus = () => api<Envelope<{ available: boolean; trade_preference: string; subscribed: Record<string, boolean>; ready: boolean; ticker_count: number }>>('/api/config/greeks-status')
export const getLiveReadiness = () => api<Envelope<{ passed: boolean; checked_at: string; warning?: string; checks: Array<{ name: string; passed: boolean; expected: string; actual: string; description: string }> }>>('/api/config/live-readiness')

// System control endpoints
export const systemRestart = () => api<Envelope<{ message: string; action: string; estimated_downtime_seconds: number }>>('/api/system/restart', { method: 'POST' })
export const systemStop = () => api<Envelope<{ message: string; action: string }>>('/api/system/stop', { method: 'POST' })
// `enabled` MUST go in the query string: the endpoint declares it as a query
// parameter (`toggle_dry_run(enabled: bool)`), not a body field.
//
// This used to send `body: JSON.stringify({ enabled })` with no query param, so
// FastAPI ignored the body entirely and fell back to the parameter default of
// `True`. The call therefore did the OPPOSITE of what was asked:
// systemToggleDryRun(false) — "go live" — silently turned dry-run ON and
// persisted it to config_ib. Captured on 2026-09-10 at 20:54:27Z by the
// config_ib_audit trigger, correlated to
// "DRY RUN toggled: False → True | Orders BLOCKED".
export const systemToggleDryRun = (enabled: boolean) => api<Envelope<{ message: string; dry_run: boolean; previous: boolean }>>(`/api/system/dry-run?enabled=${enabled ? 'true' : 'false'}`, { method: 'POST' })

// V2 Execution Circuit Breaker
export const getV2CircuitBreakerStatus = () => api<any>('/api/v2/execution/circuit-breaker/status')
export const resetV2CircuitBreaker = (stage: string) => api<any>('/api/v2/execution/circuit-breaker/reset', { method: 'POST', body: JSON.stringify({ stage }) })

// V2 Execution per-strategy gate rejection feed
export const getStrategyRejections = (strategy?: string) =>
  api<{ rejections: Record<string, StrategyRejection[]> }>(
    `/api/v2/execution/strategy-rejections${strategy ? `?strategy=${encodeURIComponent(strategy)}` : ''}`,
  )

export const getLegacyConfigSnapshot = () => api<Envelope<any>>("/api/config/legacy-snapshot")
export const importConfigBundle = (bundle: Record<string, unknown>, env?: string) => api<Envelope<any>>(withEnv("/api/config/import", env), { method: "POST", body: JSON.stringify({ bundle }) })
export const syncConfigToEnv = (source: string, target: string) => api<Envelope<any>>("/api/config/sync-to-env", { method: "POST", body: JSON.stringify({ source, target }) })
export const getOrdersStatus = () => api<OrdersFullSnapshot>("/api/orders/status")

// Full health data (matches legacy HealthInfo.html)
export const getHealthFull = () => api<HealthFullSnapshot>("/api/health/full")
export const getMocImbalance = () => api<MOCImbalanceData>("/api/health/moc-imbalance")

export interface Bars1mResponse {
  status: string
  symbol: string
  timeframe: string
  closes: number[]
  timestamps: string[]
  bars: number
}
export const getBars1m = (symbol: string) => api<Bars1mResponse>(`/api/health/bars-1m?symbol=${encodeURIComponent(symbol)}`)

export interface OhlcBar {
  t: string
  o: number
  h: number
  l: number
  c: number
}
export interface Bars5mResponse {
  status: string
  symbol: string
  timeframe: string
  candles: OhlcBar[]
  bars: number
}
export const getBars5m = (symbol: string) => api<Bars5mResponse>(`/api/health/bars-5m?symbol=${encodeURIComponent(symbol)}`)

// Re-exported so callers of getBarsMulti do not need a second import path.
export type { Availability, DataState } from '../components/DataAvailabilityBanner'
import type { Availability } from '../components/DataAvailabilityBanner'

// Multi-timeframe bar response — used by the Health page candle grid
export interface BarsMultiTfEntry {
  candles: OhlcBar[]
  actual_tf: string
  bars: number
}
export interface BarsMultiResponse {
  symbol: string
  timeframes: Record<string, BarsMultiTfEntry>  // key = compact label e.g. "1m", "5m"
  /**
   * Why the bars are empty, when they are. Absent on older backends.
   * An empty candle array alone cannot distinguish "no broker connected" from
   * "account not entitled to this market data" from "still warming up" — which
   * is why blank charts used to look like a broken product.
   */
  availability?: Availability
  status?: string
}
export const getBarsMulti = (symbol: string, timeframes = '1 min,2 mins,5 mins,10 mins', maxBars = 60) =>
  api<BarsMultiResponse>(`/api/health/bars-multi?symbol=${encodeURIComponent(symbol)}&timeframes=${encodeURIComponent(timeframes)}&max_bars=${maxBars}`)

// ── Option Strike Bars (OptionChainBarCache) ─────────────────────────────────
// Used by the Option Chart popup in the Manual Orders page.
// Returns 2-minute OHLC bars for a specific option strike from OCBC.

export interface OptionBarsResponse {
  status: 'ok' | 'not_subscribed' | 'no_bars' | 'not_available' | 'invalid_right' | 'backfill_pending'
  symbol: string
  strike: number
  right: string
  bars: OhlcBar[]   // same {t,o,h,l,c} shape as underlying bars
  bar_count: number
  con_id: number | null
}

export const getOptionBars = (
  symbol: string,
  strike: number,
  right: 'C' | 'P',
  n = 120,
) =>
  api<OptionBarsResponse>(
    `/api/health/option-bars?symbol=${encodeURIComponent(symbol)}&strike=${strike}&right=${encodeURIComponent(right)}&n=${n}`,
  )

// Full option chart data — canonical Python math: HA, EMA 8/21/50, Veera Moxy
// All computations are TOS-exact (SMA-seeded EMA, SMA-ATR, signal on raw momentum)

export interface OptionMoxyBar {
  t: string
  mom: number        // ATR-normalized momentum (cyan line)
  sig: number        // ATR-normalized signal   (yellow line)
  hist: number       // mom − sig
  hist_color: 'green' | 'dark_green' | 'red' | 'dark_red'
  warm: boolean
  mom_bull: boolean  // momentum > signal
  accel_up: boolean  // hist > prev hist
  above_zero: boolean
}

export interface OptionBarsFullResponse {
  status: 'ok' | 'not_subscribed' | 'no_bars' | 'not_available' | 'invalid_right' | 'backfill_pending'
  symbol: string
  strike: number
  right: string
  bars: OhlcBar[]         // raw 2-min OHLC
  ha_bars: OhlcBar[]      // Heikin-Ashi candles
  ema8:  (number | null)[]  // EMA 8  on HA closes, null before warmup
  ema21: (number | null)[]  // EMA 21 on HA closes
  ema50: (number | null)[]  // EMA 50 on HA closes
  moxy: OptionMoxyBar[]
  bar_count: number
  con_id: number | null
  /** First displayed bar's time — the server decides the chart window (one rule). */
  display_start_t?: string | null
  data_source?: 'ibkr' | 'dxfeed'  // which data broker provided these bars
  live_bid?: number | null           // live bid from IBKR/DXFeed tick stream
  live_ask?: number | null           // live ask from IBKR/DXFeed tick stream
  live_delta?: number | null         // live delta from IBKR/DXFeed greek stream
}

export const getOptionBarsFull = (
  symbol: string,
  strike: number,
  right: 'C' | 'P',
  n = 120,
  timeframe: 120 | 300 = 120,
  signal?: AbortSignal,
) =>
  api<OptionBarsFullResponse>(
    `/api/health/option-bars-full?symbol=${encodeURIComponent(symbol)}&strike=${strike}&right=${encodeURIComponent(right)}&n=${n}&timeframe=${timeframe}`,
    signal ? { signal } : undefined,
  )

// ── Option Bar Readiness ──────────────────────────────────────────────────────
export interface OptionReadinessResponse {
  symbol: string
  ready: boolean          // true when >= 80% of subscribed strikes have full bars
  strikes_total: number
  strikes_ready: number   // >= 2000 bars (full 5-day history)
  strikes_warming: number // 1-1999 bars (backfill in progress)
  strikes_empty: number   // 0 bars (not yet started)
  pct_ready: number       // 0.0–100.0
  eta_minutes: number | null  // estimated minutes until 100% ready
  data_source: 'ibkr' | 'dxfeed' | 'unknown'
  backfill_running: boolean
  error?: string
  // ── VOG/Moxy transparency fields (added for Options Intelligence page) ──
  // Values sourced from canonical backend constants — not hardcoded in UI
  vog_min_bars?: number           // StrikeChartGateConfig.min_bars_required (200)
  moxy_warm_bars?: number         // VeeraMoxyComputer.MIN_WARM_BARS (50)
  full_history_bars?: number      // threshold for "fully ready" (2000)
  strikes_vog_ready?: number      // count of strikes with >= vog_min_bars bars
  strikes_moxy_warm?: number      // count of strikes with >= moxy_warm_bars bars
  // Circuit breaker state per symbol — non-empty when IBKR has paused backfill
  backfill_breaker?: Record<string, { consecutive_no_data: number; open_for_s: number }>
}

export const getOptionReadiness = (symbol?: string) =>
  api<OptionReadinessResponse>(
    `/api/health/option-readiness${symbol ? `?symbol=${encodeURIComponent(symbol)}` : ''}`,
  )

// ── Veera Moxy V2 Indicator API ──────────────────────────────────────────────

export interface MoxyBar {
  timestamp: string | null
  momentum_value: number   // cyan line
  signal_value:   number   // yellow line
  hist_value:     number   // histogram
  mom_state:   'BULL' | 'BEAR' | 'FLAT'
  accel_state: 'UP'   | 'DOWN' | 'FLAT'
  zero_state:  'ABOVE' | 'BELOW' | 'AT_ZERO'
  hist_color:  'green' | 'dark_green' | 'red' | 'dark_red'
  is_warm:    boolean
  bull_cross: boolean
  bear_cross: boolean
}

export interface MoxyResponse {
  symbol:    string
  timeframe: string
  bars:      MoxyBar[]
  error?:    string
}

export const getMoxyData = (symbol: string, timeframe = '5 mins', maxBars = 200) =>
  api<MoxyResponse>(`/api/charts/moxy?symbol=${encodeURIComponent(symbol)}&timeframe=${encodeURIComponent(timeframe)}&max_bars=${maxBars}`)
export const getPortfolioFull = () => api<PortfolioFullSnapshot>('/api/portfolio/full')
export const getAlertsFull = (trade?: string) => api<AlertsFullSnapshot>(trade ? `/api/alerts/full?trade=${encodeURIComponent(trade)}` : '/api/alerts/full')
export const getWatchdogFull = () => api<WatchdogFullSnapshot>('/api/watchdog/full')
export const getAnalyticsFull = () => api<AnalyticsFullSnapshot>('/api/analytics/full')
export const getRejectionsFull = () => api<RejectionsFullSnapshot>('/api/rejections/full')
export const getWealthFull = (model?: string, env?: string) => {
  // CRITICAL: Add cache-busting timestamp to prevent browser caching stale data
  // Browser may cache API responses even with cache: 'no-store' header
  const cacheBuster = `_t=${Date.now()}`
  const modelParam = model ? `model=${encodeURIComponent(model)}&` : ''
  const envParam = env ? `env=${encodeURIComponent(env)}&` : ''
  return api<WealthFullSnapshot>(`/api/wealth/full?${modelParam}${envParam}${cacheBuster}`)
}
export const getWealthModels = () => {
  // CRITICAL: Add cache-busting timestamp to prevent browser caching stale data
  const cacheBuster = `_t=${Date.now()}`
  return api<WealthModelsResponse>(`/api/wealth/models?${cacheBuster}`)
}

export const postWealthReset = (model: string) =>
  api<{ ok: boolean; error?: string; env?: string; reset_to?: { week: number; capital: number; phase: string } }>(
    '/api/wealth/reset',
    { method: 'POST', body: JSON.stringify({ model }) },
  )

export const postWealthAdjust = (model: string, week: number, milestone: string) =>
  api<{ ok: boolean; error?: string; env?: string; adjusted_to?: { week: number; milestone: string; capital: number; phase: string } }>(
    '/api/wealth/adjust',
    { method: 'POST', body: JSON.stringify({ model, week, milestone }) },
  )

/** One model's row from the read-only ledger check (book_capital_check). */
export interface WealthLedgerCheckRow {
  model: string
  environment: string
  chain_gap: number | null
  pnl_gap: number
  trade_rows: number
  wpa_rows: number
  drift: number | null   // null = model has no ledger row (absent, not zero)
}

export interface WealthUnappliedTrade {
  trade_id: string
  closed_at: string | null
  realized_pnl: number | null
  wealth_model: string | null
}

export interface WealthReconcileCheckResponse {
  ok: boolean
  error?: string
  read_only?: true
  environment?: string
  models?: WealthLedgerCheckRow[]
  unapplied_closed_trades?: WealthUnappliedTrade[]
  unapplied_count?: number
}

/** Read-only: compares each model's capital with its ledger. Writes nothing. */
export const postWealthReconcileCheck = (model?: string, env?: string) =>
  api<WealthReconcileCheckResponse>(
    '/api/wealth/reconcile',
    { method: 'POST', body: JSON.stringify({ model: model ?? null, env: env ?? null }) },
  )

// Trade visibility endpoints (unified-visibility-layer Phase 5)
export const getTradeTimeline = (tradeId: string) => api<any>(`/api/trades/${encodeURIComponent(tradeId)}/timeline`)
export const getTradeSummary = (tradeId: string) => api<any>(`/api/trades/${encodeURIComponent(tradeId)}/summary`)
export const getTradeLedger = () => api<any>('/api/trades/ledger')

// Trade Story (trade-story-visibility)
import type { TradeStoryResponse } from '../types/tradeStory'
export const getTradeStory = (tradeId: string) => api<TradeStoryResponse>(`/api/trades/${encodeURIComponent(tradeId)}/story`)

// AI Postmortem
export const getTradePostmortem = (tradeId: string) => api<any>(`/api/trades/${encodeURIComponent(tradeId)}/postmortem`)

// AI Postmortem Theatre (charts + markers)
export const getTradeTheatre = (tradeId: string) => api<any>(`/api/trades/${encodeURIComponent(tradeId)}/theatre`)

export const getWatchdogOperator = () => api<any>('/api/watchdog/operator')
export const getWatchdogAudit = (tradeId?: string) => api<any>(tradeId ? `/api/watchdog/audit/${encodeURIComponent(tradeId)}` : '/api/watchdog/audit')

export const emergencySell = (payload: Record<string, unknown>) => api<TradeActionResult>('/api/trade/emergency-sell', { method: 'POST', body: JSON.stringify(payload) })
export const limitSell = (payload: Record<string, unknown>) => api<TradeActionResult>('/api/trade/limit-sell', { method: 'POST', body: JSON.stringify(payload) })
export const cancelOrder = (payload: Record<string, unknown>) => api<TradeActionResult>('/api/trade/cancel-order', { method: 'POST', body: JSON.stringify(payload) })
export const closeAllPositions = (payload: Record<string, unknown>) => api<TradeActionResult>('/api/trade/close-all', { method: 'POST', body: JSON.stringify(payload) })
export const cancelAllOrders = (payload: Record<string, unknown>) => api<TradeActionResult>('/api/trade/cancel-all-orders', { method: 'POST', body: JSON.stringify(payload) })

// ═══════════════════════════════════════════════════════════════════
// SCANNER MANAGEMENT API (new backend endpoints)
// ═══════════════════════════════════════════════════════════════════

export interface ScannerGlobal {
  email_all: boolean
  telegram_all: boolean
  es_only_mode: boolean
  es_market_gate_enabled: boolean
  live_detection_enabled: boolean
  es_enabled: boolean
  spx_enabled: boolean
  spy_enabled: boolean
  qqq_enabled: boolean
  nq_enabled: boolean
  vix_enabled: boolean
}

export interface ScannerItem {
  enabled: boolean
  email: boolean
  telegram: boolean
  owner: string
  cooldown?: number
}

export interface ScannerConfigPayload {
  environment: string
  global: ScannerGlobal
  scanners: Record<string, ScannerItem>
}

export const getScanners = (env?: string) => api<Envelope<ScannerConfigPayload>>(withEnv('/api/config/scanners', env))
export const saveScanner = (name: string, data: Partial<ScannerItem>, env?: string) => 
  api<Envelope<any>>(withEnv('/api/config/scanners', env), { method: 'POST', body: JSON.stringify({ name, ...data }) })
export const saveScannerGlobal = (global: Partial<ScannerGlobal>, env?: string) => 
  api<Envelope<any>>(withEnv('/api/config/scanner-global', env), { method: 'POST', body: JSON.stringify(global) })
export const deleteScanner = (name: string, env?: string) => 
  api<Envelope<any>>(withEnv('/api/config/scanner-delete', env), { method: 'POST', body: JSON.stringify({ name }) })

// ═══════════════════════════════════════════════════════════════════
// OPTION STRIKE SCANNER API
// ═══════════════════════════════════════════════════════════════════

export interface OSSConfig {
  scanner_id: string
  name: string
  enabled: boolean
  instrument: string       // 'ACTIVE' | 'SPX' | 'ES' | 'NQ' | 'SPY' | 'QQQ'
  direction: string        // 'CALL' | 'PUT' | 'BOTH'
  price_min: number
  price_max: number
  min_bars_required: number
  timeframe_seconds: number // 120=2min, 300=5min

  // ── Legacy option-chart fields (kept for compat) ───────────────
  require_moxy_mom?: boolean
  require_moxy_accel?: boolean
  require_ha_direction?: boolean
  ha_bars_required?: number
  fast_length?: number
  slow_length?: number
  signal_length?: number
  atr_length?: number

  // ── Option chart: SMA 18 position check (left-chart purple line) ──────
  oss_sma18_enabled?: boolean       // enable SMA18 price check on option chart
  oss_sma18_period?: number         // SMA period (default 18)
  oss_sma18_above?: boolean         // true=price above SMA, false=price below
  oss_sma18_slope_enabled?: boolean // additionally check SMA slope direction
  oss_sma18_slope_above?: boolean   // true=slope rising, false=slope falling

  // ── Option chart: Price vs EMA 8/21/50 position (right-chart EMAs) ────
  // Position check — is price above/below this EMA RIGHT NOW? (not a crossover)
  oss_price_ema_enabled?: boolean   // master switch for all price-vs-EMA checks
  oss_price_ema_8_enabled?: boolean
  oss_price_ema_8_above?: boolean   // true=above EMA8, false=below
  oss_price_ema_21_enabled?: boolean
  oss_price_ema_21_above?: boolean
  oss_price_ema_50_enabled?: boolean
  oss_price_ema_50_above?: boolean

  // ── Option chart: EMA alignment (e.g. 21 EMA above 50 EMA on option chart) ─
  oss_ema_align_8_vs_21_enabled?: boolean
  oss_ema_align_8_vs_21_above?: boolean   // true=EMA8>EMA21, false=EMA8<EMA21
  oss_ema_align_8_vs_50_enabled?: boolean
  oss_ema_align_8_vs_50_above?: boolean
  oss_ema_align_21_vs_50_enabled?: boolean
  oss_ema_align_21_vs_50_above?: boolean  // true=EMA21>EMA50, false=EMA21<EMA50

  // ── Option chart Layer 2: EMA crossover ───────────────────────
  oss_ema_cross_enabled?: boolean  // EMA crossover check enabled
  oss_ema_cross_live?: boolean     // live-tick (true) vs bar-close only
  oss_ema_cross_above?: boolean    // true=cross above, false=cross below
  oss_ema_fast?: number            // default 8
  oss_ema_slow?: number            // default 21
  oss_ema_third?: number           // default 50 (for stack check)
  oss_ema_third_enabled?: boolean  // optional: require slow EMA to be above/below 3rd EMA
  // Trigger mode (what fires the scanner) + EMA-cross-then-retest params (2026-10-31)
  oss_trigger_mode?: 'ema_cross' | 'ema_cross_then_sma18_retest' | 'ema8_cross_then_ema21_pullback'
    | 'ema50_pullback' | 'moxy_aggregate_zero_cross' | string
  oss_cross_fast?: number
  oss_cross_slow?: number
  oss_cross_window_bars?: number
  oss_retest_max_above_pct?: number
  oss_ema_stack_enabled?: boolean  // legacy alias  // require fast>slow>third

  // ── Option chart Layer 2: Moxy on option chart ────────────────
  oss_moxy_enabled?: boolean
  oss_moxy_fast_gt_slow?: boolean  // legacy — same as oss_moxy_fast_dir=true
  oss_moxy_fast_dir?: boolean      // true=fast>slow (bullish), false=fast<slow (bearish/credit)
  oss_moxy_above_zero?: boolean    // enable zero-line check
  oss_moxy_zero_dir?: boolean      // true=above zero, false=below zero
  oss_moxy_accel?: boolean         // enable acceleration check
  oss_moxy_accel_dir?: boolean     // true=accel up (growing histogram), false=accel down (shrinking)
  oss_moxy_fast_length?: number    // default 12
  oss_moxy_slow_length?: number    // default 26
  oss_moxy_signal_length?: number  // default 9
  oss_moxy_atr_length?: number     // default 14

  // ── Option chart Layer 2: Heikin-Ashi on option chart ─────────
  oss_ha_enabled?: boolean
  oss_ha_tf_seconds?: number       // timeframe (120=2m, 300=5m)
  oss_ha_green?: boolean           // true=require green, false=require red
  oss_ha_lookback?: number         // consecutive bars required

  // ── Underlying Veera Rules (Layer 1) master switch ────────────
  veera_rules_enabled?: boolean

  // ── Underlying Veera Rules — Trend Filters ────────────────────
  veera_rule_spy_ema_enabled?: boolean
  veera_rule_vix_ema_enabled?: boolean
  veera_rule_macd_enabled?: boolean
  veera_rule_ema_slope_enabled?: boolean
  veera_rule_vix_21_200_enabled?: boolean
  veera_rule_adx_5m_enabled?: boolean
  veera_rule_daily_4_8_ema_enabled?: boolean

  // ── Underlying Veera Rules — Cross-Market ─────────────────────
  veera_rule_stoch_10m_enabled?: boolean
  veera_rule_es_5_12_10m_enabled?: boolean
  veera_rule_nq_5_12_10m_enabled?: boolean
  veera_rule_qqq_5_12_10m_enabled?: boolean
  veera_rule_vix_12_5_10m_enabled?: boolean

  // ── Underlying Veera Rules — Risk Guards ──────────────────────
  veera_rule_spike_guard_enabled?: boolean
  veera_rule_overextension_guard_enabled?: boolean

  // ── Underlying Veera Rules — Trend Decision ───────────────────
  veera_rule_trend_decision_enabled?: boolean

  // ── Underlying Veera Rules — SMA 18 (4 timeframes) ───────────
  veera_rule_sma18_2m_enabled?: boolean
  veera_rule_sma18_5m_enabled?: boolean
  veera_rule_sma18_10m_enabled?: boolean
  veera_rule_sma18_30m_enabled?: boolean
  veera_rule_hma_2m_enabled?: boolean
  veera_rule_hma_5m_enabled?: boolean
  veera_rule_hma_15m_enabled?: boolean
  veera_rule_hma_30m_enabled?: boolean
  veera_rule_hma_1h_enabled?: boolean

  // ── Underlying Veera Rules — Heikin-Ashi (4 timeframes) ──────
  veera_rule_ha_2m_enabled?: boolean
  veera_rule_ha_5m_enabled?: boolean
  veera_rule_ha_10m_enabled?: boolean
  veera_rule_ha_30m_enabled?: boolean
  ha_lookback_bars?: number

  // ── Underlying Veera Rules — Volume ───────────────────────────
  veera_rule_volume_enabled?: boolean
  veera_rule_rvol_enabled?: boolean

  // ── Underlying Veera Rules — Veera Moxy (4 timeframes) ───────
  veera_rule_moxy_2m_enabled?: boolean
  veera_rule_moxy_2m_mom?: boolean
  veera_rule_moxy_2m_accel?: boolean
  veera_rule_moxy_2m_zero?: boolean
  veera_rule_moxy_2m_slope?: boolean
  veera_rule_moxy_2m_slope_min?: number

  veera_rule_moxy_5m_enabled?: boolean
  veera_rule_moxy_5m_mom?: boolean
  veera_rule_moxy_5m_accel?: boolean
  veera_rule_moxy_5m_zero?: boolean
  veera_rule_moxy_5m_slope?: boolean
  veera_rule_moxy_5m_slope_min?: number

  veera_rule_moxy_10m_enabled?: boolean
  veera_rule_moxy_10m_mom?: boolean
  veera_rule_moxy_10m_accel?: boolean
  veera_rule_moxy_10m_zero?: boolean
  veera_rule_moxy_10m_slope?: boolean
  veera_rule_moxy_10m_slope_min?: number

  veera_rule_moxy_30m_enabled?: boolean
  veera_rule_moxy_30m_mom?: boolean
  veera_rule_moxy_30m_accel?: boolean
  veera_rule_moxy_30m_zero?: boolean
  veera_rule_moxy_30m_slope?: boolean
  veera_rule_moxy_30m_slope_min?: number

  // ── Underlying Veera Rules — EMA Stack (2m + 5m) ─────────────
  veera_rule_ema_2m_enabled?: boolean
  veera_rule_ema_2m_price_vs_8?: boolean
  veera_rule_ema_2m_price_vs_21?: boolean
  veera_rule_ema_2m_price_vs_50?: boolean
  veera_rule_ema_2m_price_below_8?: boolean   // mean-reversion: CALL needs price below EMA8
  veera_rule_ema_2m_price_below_21?: boolean  // mean-reversion: CALL needs price below EMA21
  veera_rule_ema_2m_price_below_50?: boolean  // mean-reversion: CALL needs price below EMA50
  veera_rule_ema_2m_8_vs_21?: boolean
  veera_rule_ema_2m_8_vs_50?: boolean
  veera_rule_ema_2m_21_vs_50?: boolean
  veera_rule_ema_2m_slope_8?: boolean
  veera_rule_ema_2m_slope_21?: boolean
  veera_rule_ema_2m_slope_50?: boolean
  veera_rule_ema_2m_slope_8_min?: number
  veera_rule_ema_2m_slope_21_min?: number
  veera_rule_ema_2m_slope_50_min?: number

  veera_rule_ema_5m_enabled?: boolean
  veera_rule_ema_5m_price_vs_8?: boolean
  veera_rule_ema_5m_price_vs_21?: boolean
  veera_rule_ema_5m_price_vs_50?: boolean
  veera_rule_ema_5m_price_below_8?: boolean
  veera_rule_ema_5m_price_below_21?: boolean
  veera_rule_ema_5m_price_below_50?: boolean
  veera_rule_ema_5m_8_vs_21?: boolean
  veera_rule_ema_5m_8_vs_50?: boolean
  veera_rule_ema_5m_21_vs_50?: boolean
  veera_rule_ema_5m_slope_8?: boolean
  veera_rule_ema_5m_slope_21?: boolean
  veera_rule_ema_5m_slope_50?: boolean
  veera_rule_ema_5m_slope_8_min?: number
  veera_rule_ema_5m_slope_21_min?: number
  veera_rule_ema_5m_slope_50_min?: number

  created_at?: string
  updated_at?: string
}

export const getOptionStrikeScanners = () =>
  api<Envelope<{ scanners: OSSConfig[] }>>('/api/config/option-strike-scanners')

export const createOptionStrikeScanner = (data: Omit<OSSConfig, 'created_at' | 'updated_at'> & Record<string, unknown>) =>
  api<Envelope<any>>('/api/config/option-strike-scanners', { method: 'PUT', body: JSON.stringify(data) })

export const updateOptionStrikeScanner = (id: string, data: Partial<OSSConfig>) =>
  api<Envelope<any>>(`/api/config/option-strike-scanners/${encodeURIComponent(id)}`, { method: 'POST', body: JSON.stringify(data) })

export const deleteOptionStrikeScanner = (id: string) =>
  api<Envelope<any>>(`/api/config/option-strike-scanners/${encodeURIComponent(id)}`, { method: 'DELETE' })
// STRATEGY LANES API
// ═══════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════
// STRATEGY CUSTOM — per-strategy config overrides
// ═══════════════════════════════════════════════════════════════════

export type EntryPriceMode = 'bid' | 'mid' | 'ask' | 'offset'
export type DeltaOverride = 0.20 | 0.35 | 0.50 | null

export interface StrategyCustomEntry {
  entry_price_mode?: EntryPriceMode
  buy_discount_enabled?: boolean
  buy_discount_pct?: number        // 1–60
  order_timeout_seconds?: number
  max_hold_minutes?: number
  breakeven_pct?: number
}

export interface StrategyCustomProfit {
  profit_target_pct?: number       // e.g. 25 = 25%
  extended_hours_profit_pct?: number
  exit_mode?: 'target' | 'ratchet' | 'both'  // "target" (default) | "ratchet" (let runners run) | "both"
}

export interface StrategyCustomStrike {
  trade_preference?: string  // Validated server-side via InstrumentRegistry
  delta_override?: number | null   // null = use session-based delta
}

export interface StrategyCustomTimeWindow {
  enabled?: boolean
  windows?: Array<{ start: string; end: string }>  // multiple ET time ranges
  // legacy single-window fields (kept for backward compat)
  start?: string
  end?: string
}

export interface StrategyCustom {
  enabled: boolean
  entry?: StrategyCustomEntry
  profit?: StrategyCustomProfit
  /** Removed 2026-10-31: per-strategy shield overrides no longer exist. A
   *  strategy picks Rapid Shield or Day Shield with its `shield` field. */
  shield?: Record<string, unknown>
  strike?: StrategyCustomStrike
  time_window?: StrategyCustomTimeWindow
  cooldown_minutes?: number      // Per-strategy trade cooldown (overrides global)
  loss_cooldown_minutes?: number // Per-strategy loss cooldown (overrides global)
}

export interface StrategyLane {
  lane_id: string
  name: string
  enabled: boolean
  direction?: string
  scanner_patterns: string[] | string
  scanner_patterns_call?: string[] | string
  scanner_patterns_put?: string[] | string
  priority: number
  edge_description?: string
  // hunter_profile / hunterloop removed — HunterLoop retired
  hunterloop?: Record<string, string>     // kept for compat; UI reads it gracefully
  time_gate_enabled?: boolean
  time_gate_start_minutes?: number
  time_gate_end_minutes?: number
  veera_rules_enabled?: boolean
  veera_rule_spy_ema_enabled?: boolean
  veera_rule_vix_ema_enabled?: boolean
  veera_rule_macd_enabled?: boolean
  veera_rule_ema_slope_enabled?: boolean
  veera_rule_vix_21_200_enabled?: boolean
  veera_rule_adx_5m_enabled?: boolean
  veera_rule_stoch_10m_enabled?: boolean
  veera_rule_es_5_12_10m_enabled?: boolean
  veera_rule_nq_5_12_10m_enabled?: boolean
  veera_rule_qqq_5_12_10m_enabled?: boolean
  veera_rule_vix_12_5_10m_enabled?: boolean
  veera_rule_spike_guard_enabled?: boolean
  veera_rule_daily_4_8_ema_enabled?: boolean
  veera_rule_overextension_guard_enabled?: boolean
  veera_rule_trend_decision_enabled?: boolean
  veera_rule_bullish_candle_enabled?: boolean  // deprecated — kept for backward compat
  veera_rule_bearish_candle_enabled?: boolean  // deprecated — kept for backward compat
  // SMA 18 — 4 independent timeframes (trading instrument)
  veera_rule_sma18_2m_enabled?: boolean
  veera_rule_sma18_5m_enabled?: boolean
  veera_rule_sma18_10m_enabled?: boolean
  veera_rule_sma18_30m_enabled?: boolean
  veera_rule_hma_2m_enabled?: boolean
  veera_rule_hma_5m_enabled?: boolean
  veera_rule_hma_15m_enabled?: boolean
  veera_rule_hma_30m_enabled?: boolean
  veera_rule_hma_1h_enabled?: boolean
  // Heikin-Ashi — 4 independent timeframes (trading instrument)
  veera_rule_ha_2m_enabled?: boolean
  veera_rule_ha_5m_enabled?: boolean
  veera_rule_ha_10m_enabled?: boolean
  veera_rule_ha_30m_enabled?: boolean
  /** HA lookback bars: 1 (default) = last bar only, 2 = 2 consecutive, 3 = 3 consecutive */
  ha_lookback_bars?: number
  /** Volume confirmation — current bar volume > threshold. Direction-agnostic. SPX falls back to ES. */
  veera_rule_volume_enabled?: boolean
  /** Relative volume — current volume > 1.3× 20-bar average. Direction-agnostic. SPX falls back to ES. */
  veera_rule_rvol_enabled?: boolean
  // Veera Moxy V2 — 4 independent timeframes (trading instrument)
  veera_rule_moxy_2m_enabled?: boolean
  veera_rule_moxy_2m_mom?: boolean
  veera_rule_moxy_2m_accel?: boolean
  veera_rule_moxy_2m_zero?: boolean
  veera_rule_moxy_2m_slope?: boolean
  veera_rule_moxy_2m_slope_min?: number
  veera_rule_moxy_5m_enabled?: boolean
  veera_rule_moxy_5m_mom?: boolean
  veera_rule_moxy_5m_accel?: boolean
  veera_rule_moxy_5m_zero?: boolean
  veera_rule_moxy_5m_slope?: boolean
  veera_rule_moxy_5m_slope_min?: number
  veera_rule_moxy_10m_enabled?: boolean
  veera_rule_moxy_10m_mom?: boolean
  veera_rule_moxy_10m_accel?: boolean
  veera_rule_moxy_10m_zero?: boolean
  veera_rule_moxy_10m_slope?: boolean
  veera_rule_moxy_10m_slope_min?: number
  veera_rule_moxy_30m_enabled?: boolean
  veera_rule_moxy_30m_mom?: boolean
  veera_rule_moxy_30m_accel?: boolean
  veera_rule_moxy_30m_zero?: boolean
  veera_rule_moxy_30m_slope?: boolean
  veera_rule_moxy_30m_slope_min?: number

  // EMA 8/21/50 Stack
  veera_rule_ema_2m_enabled?: boolean
  veera_rule_ema_2m_price_vs_8?: boolean
  veera_rule_ema_2m_price_vs_21?: boolean
  veera_rule_ema_2m_price_vs_50?: boolean
  veera_rule_ema_2m_price_below_8?: boolean
  veera_rule_ema_2m_price_below_21?: boolean
  veera_rule_ema_2m_price_below_50?: boolean
  veera_rule_ema_2m_8_vs_21?: boolean
  veera_rule_ema_2m_8_vs_50?: boolean
  veera_rule_ema_2m_21_vs_50?: boolean
  veera_rule_ema_2m_slope_8?: boolean
  veera_rule_ema_2m_slope_21?: boolean
  veera_rule_ema_2m_slope_50?: boolean
  veera_rule_ema_2m_slope_8_min?: number
  veera_rule_ema_2m_slope_21_min?: number
  veera_rule_ema_2m_slope_50_min?: number
  veera_rule_ema_5m_enabled?: boolean
  veera_rule_ema_5m_price_vs_8?: boolean
  veera_rule_ema_5m_price_vs_21?: boolean
  veera_rule_ema_5m_price_vs_50?: boolean
  veera_rule_ema_5m_price_below_8?: boolean
  veera_rule_ema_5m_price_below_21?: boolean
  veera_rule_ema_5m_price_below_50?: boolean
  veera_rule_ema_5m_8_vs_21?: boolean
  veera_rule_ema_5m_8_vs_50?: boolean
  veera_rule_ema_5m_21_vs_50?: boolean
  veera_rule_ema_5m_slope_8?: boolean
  veera_rule_ema_5m_slope_21?: boolean
  veera_rule_ema_5m_slope_50?: boolean
  veera_rule_ema_5m_slope_8_min?: number
  veera_rule_ema_5m_slope_21_min?: number
  veera_rule_ema_5m_slope_50_min?: number
  // ── Option Gateway (2-min option chart conditions) ──────────────────────
  option_gw_enabled?: boolean            // master switch — ON required for checks to run
  option_gw_bypass?: boolean             // bypass all checks (rapid-tester / test lanes)
  option_gw_min_bars?: number            // minimum bars before evaluating (default 18)
  option_gw_timeframe_seconds?: number   // bar timeframe in seconds (120 = 2-min)
  option_gw_insufficient_action?: string // 'BYPASS' | 'REJECT' when bars < min_bars
  // SMA 18 on option chart (purple TOS line)
  option_gw_sma18_enabled?: boolean
  option_gw_sma18_price_above?: boolean  // true = price > SMA18, false = price < SMA18
  option_gw_sma18_period?: number
  // EMA on option chart
  option_gw_ema_enabled?: boolean
  option_gw_ema_8_vs_21?: boolean        // EMA8 > EMA21
  option_gw_ema_21_vs_50?: boolean       // EMA21 > EMA50 (full fan)
  option_gw_ema_slope_8?: boolean
  option_gw_ema_slope_8_min?: number
  // Moxy on option chart (ATR-normalized MACD momentum)
  option_gw_moxy_enabled?: boolean
  option_gw_moxy_mom?: boolean           // MOM = BULL (fast line > slow line)
  option_gw_moxy_accel?: boolean         // ACCEL = UP
  option_gw_moxy_zero?: boolean          // above zero line
  option_gw_moxy_fast_length?: number
  option_gw_moxy_slow_length?: number
  option_gw_moxy_signal_length?: number
  option_gw_moxy_atr_length?: number
  // Heikin-Ashi on option chart
  option_gw_ha_enabled?: boolean
  option_gw_ha_direction?: boolean       // true = bullish (green), false = bearish
  option_gw_ha_lookback?: number         // consecutive bars to check (1 = last bar only)
  option_gw_downtrend_block_enabled?: boolean // refuse when EMA50>21>8 AND Moxy < 0 (2-min option chart)
  option_gw_no_go_cooldown_seconds?: number
  option_gw_sma18_slope_up?: boolean
  // EMA cross + retest on the option chart (fast EMA crossed above slow within N bars, close at/under the line)
  option_gw_cross_retest_enabled?: boolean
  option_gw_cross_retest_fast?: number
  option_gw_cross_retest_slow?: number
  option_gw_cross_retest_window_bars?: number
  option_gw_cross_retest_line?: 'ema_or_sma' | 'ema' | 'sma'
  option_gw_cross_retest_max_above_pct?: number
  option_gw_cross_retest_sma_rising?: boolean
  option_gw_cross_retest_moxy_zero?: boolean
  option_gw_cross_retest_at_cross_bars?: number
  wealth_model?: string | null
  shield?: 'rapid_shield' | 'day_shield' | null
  strategy_custom?: StrategyCustom | null
  /** Per-strategy gates JSON. Empty {} means NO gates apply (default). */
  gates?: StrategyGates | null
  /** Multi-leg execution mode: 'single' (default) | 'multi' | 'both' */
  execution_type?: 'single' | 'multi' | 'both'
  /** Spread config JSON when execution_type is multi/both */
  spread_config_json?: string | null
}

/**
 * Per-strategy entry-blocking gates. Owned by the strategy/lane —
 * never inherited from a global table. Empty object ⇒ all gates OFF.
 */
export interface StrategyGates {
  vix?: {
    min_entry?: number | null
    smart_filter?: {
      enabled?: boolean
      vix_threshold?: number
      require_spy_trend_alignment?: boolean
    }
  }
  session?: {
    entry_cutoff_et?: string | null   // "HH:MM"
    eod_cutoff_et?: string | null
    time_windows?: Array<{ start: string; end: string }>
  }
  bias?: {
    daily_4_8_ema?: {
      enabled?: boolean
      symbol?: 'SPX' | 'SPY'
      ema_fast?: number
      ema_slow?: number
      require_slope_confirm?: boolean
    }
  }
  whipsaw?: { intraday_block_enabled?: boolean }
  circuit_breaker?: {
    consec_loss_count?: number | null
    consec_loss_minutes?: number | null
  }
  scalper_de?: {
    vix_min?: number
    rth_only?: boolean
    morning_only?: boolean
    require_3m_strong?: boolean
    require_5m_strong?: boolean
    require_all_frames_strong?: boolean
    two_m_strong_threshold?: number
    eth_vix_min?: number
    eth_net_min?: number
  }
}

/** Strategy rejection feed entry (from /api/v2/execution/strategy-rejections). */
export interface StrategyRejection {
  ts: string
  scanner: string
  direction: string
  gate: string
  reason: string
}

export interface StrategyLanesPayload {
  environment: string
  lanes: StrategyLane[]
}

export const getStrategyLanes = (env?: string) => api<Envelope<StrategyLanesPayload>>(withEnv('/api/config/strategy-lanes', env))
export const saveStrategyLane = (laneId: string, data: Partial<StrategyLane>, env?: string) =>
  api<Envelope<any>>(withEnv(`/api/config/strategy-lanes/${encodeURIComponent(laneId)}`, env), { method: 'POST', body: JSON.stringify(data) })
export const createStrategyLane = (data: { lane_id: string; name: string; priority?: number; edge_description?: string; scanner_patterns_call?: string[]; scanner_patterns_put?: string[]; scanner_confirmation_window_minutes?: number; enabled?: boolean }, env?: string) =>
  api<Envelope<any>>(withEnv('/api/config/strategy-lanes', env), { method: 'PUT', body: JSON.stringify(data) })
export const deleteStrategyLane = (laneId: string, env?: string) =>
  api<Envelope<any>>(withEnv(`/api/config/strategy-lanes/${encodeURIComponent(laneId)}`, env), { method: 'DELETE' })

// ═══════════════════════════════════════════════════════════════════
// VEERA STRATEGIES API
// ═══════════════════════════════════════════════════════════════════

export interface ToggleableFilterConfig {
  enabled?: boolean
  description?: string
  default?: boolean
  [key: string]: unknown
}

export interface VeeraStrategy {
  strategy_id: string
  name: string
  enabled: boolean
  direction: string
  scanner_patterns?: string[] | string
  scanner_patterns_call?: string[] | string
  scanner_patterns_put?: string[] | string
  priority?: number
  description?: string
  // hunter_profile / hunterloop removed — HunterLoop retired
  hunterloop?: Record<string, string>     // kept for compat; UI reads it gracefully
  toggleable_filters?: Record<string, boolean | ToggleableFilterConfig>
  veera_rules_enabled?: boolean
  target_profit_pct?: number
  veera_rule_spy_ema_enabled?: boolean
  veera_rule_vix_ema_enabled?: boolean
  veera_rule_macd_enabled?: boolean
  veera_rule_ema_slope_enabled?: boolean
  veera_rule_vix_21_200_enabled?: boolean
  veera_rule_adx_5m_enabled?: boolean
  veera_rule_stoch_10m_enabled?: boolean
  veera_rule_es_5_12_10m_enabled?: boolean
  veera_rule_nq_5_12_10m_enabled?: boolean
  veera_rule_qqq_5_12_10m_enabled?: boolean
  veera_rule_vix_12_5_10m_enabled?: boolean
  veera_rule_spike_guard_enabled?: boolean
  veera_rule_daily_4_8_ema_enabled?: boolean
  veera_rule_overextension_guard_enabled?: boolean
  veera_rule_trend_decision_enabled?: boolean
  veera_rule_bullish_candle_enabled?: boolean  // deprecated — kept for backward compat
  veera_rule_bearish_candle_enabled?: boolean  // deprecated — kept for backward compat
  // SMA 18 — 4 independent timeframes (trading instrument)
  veera_rule_sma18_2m_enabled?: boolean
  veera_rule_sma18_5m_enabled?: boolean
  veera_rule_sma18_10m_enabled?: boolean
  veera_rule_sma18_30m_enabled?: boolean
  veera_rule_hma_2m_enabled?: boolean
  veera_rule_hma_5m_enabled?: boolean
  veera_rule_hma_15m_enabled?: boolean
  veera_rule_hma_30m_enabled?: boolean
  veera_rule_hma_1h_enabled?: boolean
  // Heikin-Ashi — 4 independent timeframes (trading instrument)
  veera_rule_ha_2m_enabled?: boolean
  veera_rule_ha_5m_enabled?: boolean
  veera_rule_ha_10m_enabled?: boolean
  veera_rule_ha_30m_enabled?: boolean
  /** HA lookback bars: 1 (default) = last bar only, 2 = 2 consecutive, 3 = 3 consecutive */
  ha_lookback_bars?: number
  /** Volume confirmation — current bar volume > threshold. Direction-agnostic. SPX falls back to ES. */
  veera_rule_volume_enabled?: boolean
  /** Relative volume — current volume > 1.3× 20-bar average. Direction-agnostic. SPX falls back to ES. */
  veera_rule_rvol_enabled?: boolean
  // Veera Moxy V2 — 4 independent timeframes (trading instrument)
  veera_rule_moxy_2m_enabled?: boolean
  veera_rule_moxy_2m_mom?: boolean
  veera_rule_moxy_2m_accel?: boolean
  veera_rule_moxy_2m_zero?: boolean
  veera_rule_moxy_2m_slope?: boolean
  veera_rule_moxy_2m_slope_min?: number
  veera_rule_moxy_5m_enabled?: boolean
  veera_rule_moxy_5m_mom?: boolean
  veera_rule_moxy_5m_accel?: boolean
  veera_rule_moxy_5m_zero?: boolean
  veera_rule_moxy_5m_slope?: boolean
  veera_rule_moxy_5m_slope_min?: number
  veera_rule_moxy_10m_enabled?: boolean
  veera_rule_moxy_10m_mom?: boolean
  veera_rule_moxy_10m_accel?: boolean
  veera_rule_moxy_10m_zero?: boolean
  veera_rule_moxy_10m_slope?: boolean
  veera_rule_moxy_10m_slope_min?: number
  veera_rule_moxy_30m_enabled?: boolean
  veera_rule_moxy_30m_mom?: boolean
  veera_rule_moxy_30m_accel?: boolean
  veera_rule_moxy_30m_zero?: boolean
  veera_rule_moxy_30m_slope?: boolean
  veera_rule_moxy_30m_slope_min?: number

  // EMA 8/21/50 Stack
  veera_rule_ema_2m_enabled?: boolean
  veera_rule_ema_2m_price_vs_8?: boolean
  veera_rule_ema_2m_price_vs_21?: boolean
  veera_rule_ema_2m_price_vs_50?: boolean
  veera_rule_ema_2m_price_below_8?: boolean
  veera_rule_ema_2m_price_below_21?: boolean
  veera_rule_ema_2m_price_below_50?: boolean
  veera_rule_ema_2m_8_vs_21?: boolean
  veera_rule_ema_2m_8_vs_50?: boolean
  veera_rule_ema_2m_21_vs_50?: boolean
  veera_rule_ema_2m_slope_8?: boolean
  veera_rule_ema_2m_slope_21?: boolean
  veera_rule_ema_2m_slope_50?: boolean
  veera_rule_ema_2m_slope_8_min?: number
  veera_rule_ema_2m_slope_21_min?: number
  veera_rule_ema_2m_slope_50_min?: number
  veera_rule_ema_5m_enabled?: boolean
  veera_rule_ema_5m_price_vs_8?: boolean
  veera_rule_ema_5m_price_vs_21?: boolean
  veera_rule_ema_5m_price_vs_50?: boolean
  veera_rule_ema_5m_price_below_8?: boolean
  veera_rule_ema_5m_price_below_21?: boolean
  veera_rule_ema_5m_price_below_50?: boolean
  veera_rule_ema_5m_8_vs_21?: boolean
  veera_rule_ema_5m_8_vs_50?: boolean
  veera_rule_ema_5m_21_vs_50?: boolean
  veera_rule_ema_5m_slope_8?: boolean
  veera_rule_ema_5m_slope_21?: boolean
  veera_rule_ema_5m_slope_50?: boolean
  veera_rule_ema_5m_slope_8_min?: number
  veera_rule_ema_5m_slope_21_min?: number
  veera_rule_ema_5m_slope_50_min?: number
  wealth_model?: string | null
  shield?: 'rapid_shield' | 'day_shield' | null
  strategy_custom?: StrategyCustom | null
  // ── Option Gateway (2-min option chart conditions) ──────────────────────
  option_gw_enabled?: boolean
  option_gw_bypass?: boolean
  option_gw_min_bars?: number
  option_gw_timeframe_seconds?: number
  option_gw_insufficient_action?: string
  option_gw_sma18_enabled?: boolean
  option_gw_sma18_price_above?: boolean
  option_gw_sma18_period?: number
  option_gw_ema_enabled?: boolean
  option_gw_ema_8_vs_21?: boolean
  option_gw_ema_21_vs_50?: boolean
  option_gw_ema_slope_8?: boolean
  option_gw_ema_slope_8_min?: number
  option_gw_moxy_enabled?: boolean
  option_gw_moxy_mom?: boolean
  option_gw_moxy_accel?: boolean
  option_gw_moxy_zero?: boolean
  option_gw_moxy_fast_length?: number
  option_gw_moxy_slow_length?: number
  option_gw_moxy_signal_length?: number
  option_gw_moxy_atr_length?: number
  option_gw_ha_enabled?: boolean
  option_gw_ha_direction?: boolean
  option_gw_ha_lookback?: number
  option_gw_downtrend_block_enabled?: boolean
  option_gw_no_go_cooldown_seconds?: number
  option_gw_sma18_slope_up?: boolean
  option_gw_cross_retest_enabled?: boolean
  option_gw_cross_retest_fast?: number
  option_gw_cross_retest_slow?: number
  option_gw_cross_retest_window_bars?: number
  option_gw_cross_retest_line?: 'ema_or_sma' | 'ema' | 'sma'
  option_gw_cross_retest_max_above_pct?: number
  option_gw_cross_retest_sma_rising?: boolean
  option_gw_cross_retest_moxy_zero?: boolean
  option_gw_cross_retest_at_cross_bars?: number
  /** Per-strategy gates JSON. Empty {} means NO gates apply (default). */
  gates?: StrategyGates | null
  state?: Record<string, any>
  /** Multi-leg execution mode: 'single' (default) | 'multi' | 'both' */
  execution_type?: 'single' | 'multi' | 'both'
  /** Spread config JSON when execution_type is multi/both */
  spread_config_json?: string | null
}

export interface VeeraStrategiesPayload {
  environment: string
  strategies: VeeraStrategy[]
}

export const getVeeraStrategies = (env?: string) => api<Envelope<VeeraStrategiesPayload>>(withEnv('/api/config/veera-strategies', env))
export const saveVeeraStrategy = (id: string, data: Partial<VeeraStrategy>, env?: string) => 
  api<Envelope<any>>(withEnv(`/api/config/veera-strategies/${id}`, env), { method: 'POST', body: JSON.stringify(data) })
export const createVeeraStrategy = (data: { strategy_id: string; name: string; scanner_patterns_call?: string[]; scanner_patterns_put?: string[]; scanner_confirmation_window_minutes?: number; enabled?: boolean }, env?: string) =>
  api<Envelope<any>>(withEnv('/api/config/veera-strategies', env), { method: 'PUT', body: JSON.stringify(data) })
export const deleteVeeraStrategy = (strategyId: string, env?: string) =>
  api<Envelope<any>>(withEnv(`/api/config/veera-strategies/${encodeURIComponent(strategyId)}`, env), { method: 'DELETE' })
export const resetVeeraStrategyState = (id: string, direction: string, env?: string) =>
  api<Envelope<any>>(withEnv(`/api/config/veera-strategies/${id}/reset_state?direction=${encodeURIComponent(direction)}`, env), { method: 'POST' })

// ═══════════════════════════════════════════════════════════════════
// HL ENGINES API
// ═══════════════════════════════════════════════════════════════════

// HunterLoop retired — HL engine CRUD routes removed from backend.
// Stubs return empty data to prevent runtime 404 errors.
export interface HLEngine {
  id: string
  name: string
  description: string
  rules: string[]
  sort_order: number
}

export interface HLEnginesPayload {
  engines: HLEngine[]
}

export const getHLEngines = (_env?: string): Promise<Envelope<HLEnginesPayload>> =>
  Promise.resolve({ status: 'live', data: { engines: [] } })

export const createHLEngine = (_data: { id: string; name: string; description?: string; rules?: string[]; sort_order?: number }, _env?: string): Promise<Envelope<any>> =>
  Promise.resolve({ status: 'live', data: { created: false, error: 'HunterLoop retired' } })

export const updateHLEngine = (_engineId: string, _data: { name?: string; description?: string; rules?: string[] }, _env?: string): Promise<Envelope<any>> =>
  Promise.resolve({ status: 'live', data: { saved: false, error: 'HunterLoop retired' } })

export const deleteHLEngine = (_engineId: string, _env?: string): Promise<Envelope<any>> =>
  Promise.resolve({ status: 'live', data: { deleted: false, error: 'HunterLoop retired' } })

// ═══════════════════════════════════════════════════════════════════
// SIGNAL COOLING API
// ═══════════════════════════════════════════════════════════════════

export interface SignalCooling {
  id?: number
  lane_id?: string
  scanner_name: string
  symbol?: string
  direction: string
  cooled_until: string
  started_at?: string
  trigger?: string
  /** legacy alias for trigger */
  reason?: string
}

export interface SignalCoolingPayload {
  environment: string
  cooling: SignalCooling[]
}

export const getSignalCooling = (env?: string) => api<Envelope<SignalCoolingPayload>>(withEnv('/api/config/signal-cooling', env))
export const clearExpiredCooling = (env?: string) => 
  api<Envelope<any>>(withEnv('/api/config/signal-cooling/clear-expired', env), { method: 'POST' })

// ═══════════════════════════════════════════════════════════════════
// SIGNAL POOL API
// ═══════════════════════════════════════════════════════════════════

export interface SignalPoolEntry {
  scanner_name: string
  ticker: string
  direction: string
  timeframe: string
  price: number | null
  summary: string
  signal_log_id: number | null
  custom_scanner: boolean
  timestamp: number | null
  age_seconds: number | null
  raw: Record<string, unknown>
}

export interface SignalPoolPayload {
  signals: SignalPoolEntry[]
  pool_available: boolean
  total: number
}

export const getSignalPool = () => api<Envelope<SignalPoolPayload>>('/api/config/signal-pool')

// ═══════════════════════════════════════════════════════════════════
// HUNTER PROFILES API
// ═══════════════════════════════════════════════════════════════════


export interface HunterProfile {
  name: string
  enabled: boolean
  definition: Record<string, any>
}

export interface HuntersPayload {
  environment: string
  hunters: HunterProfile[]
  full_profiles?: Record<string, Record<string, any>>
  yaml_text?: string
}

// HunterLoop retired — /api/config/hunters and /api/config/hunters/stats routes removed.
// Stubs return empty data to prevent runtime errors in any remaining callers.
export const getHunters = (_env?: string): Promise<Envelope<HuntersPayload>> =>
  Promise.resolve({ status: 'live', data: { hunters: [], full_profiles: {}, yaml_text: '', environment: 'paper' } })
export const saveHunters = (_payload: { yaml_text?: string; full_profiles?: Record<string, Record<string, any>> }, _env?: string): Promise<Envelope<any>> =>
  Promise.resolve({ status: 'live', data: { saved: true } })
export const getHunterStats = (_days = 30): Promise<Envelope<{ stats: Record<string, HunterStatEntry>; days: number }>> =>
  Promise.resolve({ status: 'live', data: { stats: {}, days: _days } })

export interface HunterStatEntry {
  total_hunts: number
  fires: number
  expires: number
  fire_rate_pct: number
  avg_score: number | null
  avg_fire_score: number | null
  avg_duration_sec: number | null
  avg_fire_duration_sec: number | null
  last_hunt: string | null
  top_expire_reasons: Array<{ reason: string; count: number }>
}

// ═══════════════════════════════════════════════════════════════════
// NOTIFICATIONS API
// ═══════════════════════════════════════════════════════════════════

export const testTelegram = (env?: string) => api<Envelope<any>>(withEnv('/api/config/test-telegram', env), { method: 'POST' })
export const testEmail = (env?: string) => api<Envelope<any>>(withEnv('/api/config/test-email', env), { method: 'POST' })

// ═══════════════════════════════════════════════════════════════════
// LIFECYCLE WATCHDOG API (Phase 9)
// ═══════════════════════════════════════════════════════════════════

export interface LifecycleWatchdogEvent {
  trade_id: string
  stage: string
  prior_stage: string | null
  title: string
  is_terminal: boolean
  is_active_position: boolean
  has_working_order: boolean
  stop_stage: number
  cooldown_active: boolean
  entry_price: number | null
  entry_time: string | null
  target_price: number | null
  realized_pnl: number | null
}

export interface LifecycleWatchdogSnapshot {
  status: string
  timestamp: string
  data: {
    watchdog: {
      seq: number
      active_trade: string | null
      event_count: number
      trade_ids: string[]
      events: LifecycleWatchdogEvent[]
    }
    orders: {
      open_orders: WorkingOrderRow[]
      positions: OrderPositionRow[]
    }
  }
}

export const getLifecycleWatchdog = () => api<LifecycleWatchdogSnapshot>('/api/lifecycle/watchdog')
export const getLifecycleWatchdogTrade = (tradeId: string) => api<Envelope<any>>(`/api/lifecycle/watchdog/trade/${encodeURIComponent(tradeId)}`)

// ── DB Hygiene ───────────────────────────────────────────────────
export interface DBHygieneStatus {
  purge_enabled: boolean
  purge_running: boolean
  purge_last_run: string
  purge_records_today: number
  purge_retention_hours: number
  compact_enabled: boolean
  compact_running: boolean
  compact_last_run: string
  compact_events_today: number
  compact_retention_hours: number
  lifecycle_db_size_bytes: number
  config_db_size_bytes: number
  alert_threshold_bytes: number
  last_vacuum_time: string
  running: boolean
  last_error: string
  total_trade_rows: number
  real_trade_rows: number
  snapshots_purged_today: number
}

export const getDBHygieneStatus = () => api<Envelope<DBHygieneStatus>>('/api/background-jobs/db-hygiene')
export const purgeTradeRecords = () => api<Envelope<{ purged: boolean; records_deleted: number }>>('/api/background-jobs/db-hygiene/purge', { method: 'POST' })
export const compactLifecycleEvents = () => api<Envelope<{ compacted: boolean; events_deleted: number }>>('/api/background-jobs/db-hygiene/compact', { method: 'POST' })
export const vacuumLifecycleDB = () => api<Envelope<{ vacuumed: boolean }>>('/api/background-jobs/db-hygiene/vacuum', { method: 'POST' })

// ── System Hygiene ───────────────────────────────────────────────
export interface SystemHygieneStatus {
  running: boolean
  last_full_cycle: string
  last_light_cycle: string
  db_size_mb: number
  wal_size_mb: number
  freed_mb_today: number
  rows_pruned_today: number
  backup_size_mb: number
  last_error: string
  alerts_sent_today: number
}

export const getSystemHygieneStatus = () => api<Envelope<SystemHygieneStatus>>('/api/background-jobs/system-hygiene')
export const runSystemHygieneFullCycle = () => api<Envelope<{ success: boolean; message: string; metrics: SystemHygieneStatus }>>('/api/background-jobs/system-hygiene/run-full-cycle', { method: 'POST' })
export const runSystemHygieneWalCheckpoint = () => api<Envelope<{ success: boolean; wal_size_mb: number; message: string }>>('/api/background-jobs/system-hygiene/wal-checkpoint', { method: 'POST' })

// ── House Keeping ────────────────────────────────────────────────
export interface PurgeLogsResult {
  purged: boolean
  files_cleared: string[]
  file_count: number
  errors: string[]
}

export interface DeleteTradesResult {
  success: boolean
  trade_ids: string
  environment: string
  output: string
  return_code: number
  total_deleted?: number
  errors?: string[]
  results?: Array<{ trade_id: string; status: string; error?: string; db_env?: string }>
}

export interface AdjustLossesResult {
  adjusted: number
  skipped: number
  environment: string
  target_pct: number
  message?: string
}

export const purgeLogFiles = () =>
  api<Envelope<PurgeLogsResult>>('/api/housekeeping/purge-logs', { method: 'POST' })

export const deleteTrades = (trade_ids: string, environment: string) =>
  api<Envelope<DeleteTradesResult>>('/api/housekeeping/delete-trades', {
    method: 'POST',
    body: JSON.stringify({ trade_ids, environment, force: true }),
  })

export const adjustLosses = (environment: string, loss_pct: number) =>
  api<Envelope<AdjustLossesResult>>('/api/housekeeping/adjust-losses', {
    method: 'POST',
    body: JSON.stringify({ environment, loss_pct }),
  })

// ── House Keeping: System Health ─────────────────────────────────
export interface SystemHealthLogFile {
  name: string
  size_mb: number
  modified: string
  age_days: number
}

export interface SystemHealthData {
  memory: { memory_mb?: number; memory_source?: 'phys_footprint' | 'rss'; memory_status?: 'healthy' | 'warning' | 'critical'; rss_mb: number; rss_bytes: number }
  threads: { total: number; by_prefix: Record<string, number> }
  gc: {
    enabled: boolean
    pending: { gen0: number; gen1: number; gen2: number }
    collections: Array<{ gen: number; collections: number; collected: number; uncollectable: number }>
  }
  disk: { logs_mb: number; runtime_db_mb: number; history_db_mb: number }
  log_files: SystemHealthLogFile[]
  uptime: string
  pid: number
}

export const getSystemHealth = () =>
  api<Envelope<SystemHealthData>>('/api/housekeeping/system-health')

export interface CleanupOldLogsResult {
  deleted: string[]
  count: number
  freed_mb: number
  errors: string[]
}

export const cleanupOldLogs = (max_age_days: number) =>
  api<Envelope<CleanupOldLogsResult>>('/api/housekeeping/cleanup-old-logs', {
    method: 'POST',
    body: JSON.stringify({ max_age_days }),
  })

export interface VacuumMarketDataResult {
  success: boolean
  elapsed_seconds: number
  size_before_mb: number
  size_after_mb: number
  freed_mb: number
  reason?: string
}

export const vacuumMarketData = () =>
  api<Envelope<VacuumMarketDataResult>>('/api/housekeeping/vacuum-market-data', { method: 'POST' })

export interface LogRotationResult {
  success: boolean
  message: string
  max_bytes: number
  backup_count: number
  max_total_mb?: number
}

export const setupLogRotation = () =>
  api<Envelope<LogRotationResult>>('/api/housekeeping/setup-log-rotation', { method: 'POST' })

// ── Clean Artifacts ──────────────────────────────────────────────
export interface CleanArtifactsResult {
  pycache_dirs: number
  ds_store_files: number
  pyc_files: number
  old_db_backups: number
  stale_tmp_files: number
  freed_mb: number
}

export const cleanArtifacts = () =>
  api<Envelope<CleanArtifactsResult>>('/api/housekeeping/clean-artifacts', { method: 'POST' })

// ── Vacuum Runtime DBs ───────────────────────────────────────────
export interface VacuumRuntimeResult {
  results: Array<{ db: string; success: boolean; elapsed_s?: number; freed_mb?: number; error?: string }>
  total_freed_mb: number
}

export const vacuumRuntimeDbs = () =>
  api<Envelope<VacuumRuntimeResult>>('/api/housekeeping/vacuum-runtime-dbs', { method: 'POST' })

// ── Force GC ─────────────────────────────────────────────────────
export interface GcCollectResult {
  collected_objects: number
  rss_before_mb: number
  rss_after_mb: number
  freed_mb: number
}

export const gcCollect = () =>
  api<Envelope<GcCollectResult>>('/api/housekeeping/gc-collect', { method: 'POST' })

// ── All Workers Status ───────────────────────────────────────────
export interface WorkerStatus {
  name: string
  icon: string
  category: 'core' | 'engine' | 'job'
  running: boolean
  toggleable: boolean
  disabled_by_config?: boolean
  detail?: string
  config_section?: string
}

export const getAllWorkersStatus = () => api<Envelope<{ workers: WorkerStatus[]; total: number }>>('/api/background-jobs/all')

// ── Broker Trade Reconciler ──────────────────────────────────────
export interface BrokerReconcilerStatus {
  running: boolean
  environment: string
  interval_seconds: number
  pending_unprotected: number
  pending_sell_submitted: number
  pending_orphaned: number
  description: string
}

export interface BrokerReconcilerRunResult {
  success: boolean
  environment: string
  actions_taken: number
  message: string
}

export const getBrokerReconcilerStatus = () =>
  api<Envelope<BrokerReconcilerStatus>>('/api/background-jobs/broker-reconciler')

export const runBrokerReconciler = () =>
  api<Envelope<BrokerReconcilerRunResult>>('/api/background-jobs/broker-reconciler/run', { method: 'POST' })

// ── RAPID_SCALPER DirectionEngine Elite Gates ────────────────────
export interface RapidScalperGates {
  gate_vix_min: number
  gate_rth_only: boolean
  gate_morning_only: boolean
  gate_require_3m_strong: boolean
  gate_require_5m_strong: boolean
  gate_require_all_frames_strong: boolean
  gate_2m_strong_threshold: number
}

export const getRapidScalperGates = () =>
  api<Envelope<RapidScalperGates>>('/api/rapid-scalper/gates')

export const saveRapidScalperGates = (gates: RapidScalperGates) =>
  api<Envelope<RapidScalperGates>>('/api/rapid-scalper/gates', {
    method: 'POST',
    body: JSON.stringify(gates),
  })

// ═══════════════════════════════════════════════════════════════════
// HISTORICAL DATA API
// ═══════════════════════════════════════════════════════════════════

export interface HistoricalTimeframe {
  stem: string
  rows: number
  start: string
  end: string
  size_kb: number
}

export interface HistoricalSymbolCoverage {
  symbol: string
  available: boolean
  start_date?: string
  end_date?: string
  total_rows?: number
  timeframes?: HistoricalTimeframe[]
  db_size_mb?: number
}

export interface HistoricalCoverageData {
  symbols: HistoricalSymbolCoverage[]
  total_size_mb: number
  db_size_mb: number
  history_dir: string
  available_symbols: string[]
}

export const getHistoricalCoverage = () =>
  api<{ data: HistoricalCoverageData }>('/api/historical-data/coverage')

export const getHistoricalDownloadStatus = () =>
  api<{ running: boolean; phase: string; symbol: string; elapsed_sec: number }>(
    '/api/historical-data/download/status',
  )

export const cancelHistoricalDownload = () =>
  api<{ cancelled: boolean; message: string }>(
    '/api/historical-data/download/cancel',
    { method: 'POST' },
  )

export const deleteHistoricalSymbol = (symbol: string) =>
  api<{ data: { deleted: boolean; symbol: string } }>(
    `/api/historical-data/symbol/${encodeURIComponent(symbol)}`,
    { method: 'DELETE' },
  )

export const vacuumMarketDataDb = () =>
  api<{ data: { vacuumed: boolean; freed_mb: number; size_before_mb: number; size_after_mb: number } }>(
    '/api/historical-data/vacuum',
    { method: 'POST' },
  )
