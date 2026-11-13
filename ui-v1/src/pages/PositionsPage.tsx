import React, { startTransition, useEffect, useMemo, useRef, useState } from 'react'

import { cancelAllOrders, cancelOrder, closeAllPositions, emergencySell, getOrdersStatus, limitSell } from '../services/api'
import { modifyOrder } from '../services/manualOrdersApi'
import { cancelOrderAction, emergencySellAction, limitSellAction, modifyOrderAction } from '../services/orderActionService'
import { wsManager } from '../live/wsManager'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { DataSourceChip } from '../components/DataSourceBadge'
import { TradeRefBadge } from '../components/TradeRefBadge'
import { SystemControlBar } from '../components/layout/SystemControlBar'
import { VixBadge } from '../components/manual-orders/VixBadge'
import { TrendDecisionBadge } from '../components/manual-orders/TrendDecisionBadge'
import { OptionChartModal } from '../components/manual-orders/OptionChartModal'
import type { OptionChartTarget } from '../components/manual-orders/OptionChartModal'
import type { OrderEventRow, OrderPositionRow, OrdersFullSnapshot, TradeActionResult, WorkingOrderRow } from '../types/api'
import type { ConnectionState } from '../types/ws'
import { buildTradeAlertsHref } from '../utils/navigation'
import { getMultiplier } from '../utils/instruments'
import { brokerBadge } from '../utils/brokerBadge'

type ToastTone = 'ok' | 'err'
type ActionKind = 'emergency' | 'limit' | 'cancel-order' | 'close-all' | 'cancel-all'

interface ToastState {
  tone: ToastTone
  message: string
}

interface NormalizedPosition {
  // Identity
  positionId: string
  tradeId: string
  sessionTradeNum: number | null
  brokerPositionKey: string
  broker: string
  
  // Contract
  underlying: string
  contract: string
  assetType: string
  optionRight: string | null
  strike: number | null
  expiry: string | null
  multiplier: number
  
  // Position state
  quantity: number  // Always positive (absolute)
  quantityAbs: number  // Alias for compatibility
  side: 'LONG'  // ALWAYS LONG in long-only system - never SHORT
  
  // Prices
  entryPrice: number
  markPrice: number
  currentPrice: number  // Alias for markPrice
  bid: number
  ask: number
  mid: number | null
  
  // P/L - from canonical calculation
  pnlPercent: number | null
  pnlTotal: number
  
  // Exit capabilities
  exitAction: 'SELL' | 'NONE'
  closeAction: 'SELL'  // Alias for compatibility
  canLimitExit: boolean
  canMarketExit: boolean
  
  // Target/Stop - TARGET IS COMPUTED FROM ENTRY + CONFIGURED %
  targetPrice: number | null  // Computed: entry * (1 + target_percent)
  targetPercent: number | null  // Configured profit % (e.g., 0.25 for 25%)
  stopPrice: number | null
  targetEnabled: boolean
  stopEnabled: boolean
  stopStage: number
  
  // Working exit order (SEPARATE from strategy target)
  exitOrderPrice: number | null  // Actual limit price of working SELL order
  exitOrderDeviationReason: string | null  // Why exit order differs from target (LOSS_PROTECTION, MANUAL_OVERRIDE, MISSING_EXIT_ORDER)
  
  // Working orders
  hasWorkingExitOrder: boolean
  workingExitOrderIds: string[]
  
  // Fill tracking
  totalFilled: number
  profitLocked: number
  buyOrderQty: number
  
  // Metadata
  status: 'OPEN' | 'CLOSING' | 'CLOSED' | 'POLICY_VIOLATION'
  dataSource: string
  asOf: string
  
  // Invariants
  invariantsPassed: boolean
  invariantErrors: string[]
  policyViolation: string | null
  rawBrokerQuantity: number
  targetMissingReason: string | null
  
  // Legacy compatibility
  direction: 'LONG'  // Always LONG
  conId: string
  optionDesc: string
  quoteAgeSec: number | null
  entryTime: string | null
  elapsedSeconds: number | null
  stage: string | null
  managementPolicy: string  // 'system_managed' | 'user_managed' | 'unresolved' | 'protection_only'
}

interface NormalizedOrder {
  orderId: string
  tradeId: string
  sessionTradeNum: number | null
  conId: string
  symbol: string
  action: string
  orderType: string
  qty: number
  filledQty: number
  limitPrice: number
  bid: number
  ask: number
  quoteAge: number | null
  status: string
  crossedDuration: number | null
  errorMessage: string
  broker: string
  // For SELL orders: entry price and computed target
  entryPrice: number
  targetPrice: number  // Computed target = entry * (1 + %)
  targetPercent: number  // The configured profit % (e.g., 0.06 for 6%)
  configTargetPrice: number  // Original config target (never changes)
  configTargetPct: number  // Original config profit %
  // Eye-icon fields — strike/right for opening the option chart
  strike: number | null
  optionRight: 'C' | 'P' | null
}

type DialogState =
  | { kind: 'emergency'; position: NormalizedPosition }
  | { kind: 'cancel-order'; order: NormalizedOrder }
  | { kind: 'close-all'; count: number }
  | { kind: 'cancel-all'; count: number }
  | null

/**
 * Format contract display — delegates to shared utility.
 * Kept inline for backward compat; new pages should import from @/utils/formatContract.
 */
function formatContract(row: { local_symbol?: string | null; symbol?: string | null; right?: string | null; strike?: number | string | null; contract_symbol?: string | null }): string {
  // PRIORITY: Clean human-readable format "ES P7400" when we have all parts.
  // This is the standard display across all pages (matches Trade Log).
  const sym = row.symbol || ''
  const right = row.right ? (String(row.right).charAt(0).toUpperCase()) : ''
  const strike = row.strike ? String(Math.round(Number(row.strike))) : ''
  if (sym && right && strike) {
    return `${sym} ${right}${strike}`
  }
  // Fallback: use local_symbol or contract_symbol (IBKR native format)
  if (row.local_symbol && row.local_symbol !== row.symbol) {
    return trimStrike(row.local_symbol)
  }
  if (row.contract_symbol && row.contract_symbol.length > (sym.length || 0) + 2) {
    return trimStrike(row.contract_symbol)
  }
  return trimStrike(sym || '?')
}

function parseNumber(value: unknown): number {
  if (value == null) return 0
  if (typeof value === 'number') return Number.isFinite(value) ? value : 0
  const text = String(value).trim()
  if (!text || text === '—') return 0
  const cleaned = text.replace(/[^0-9.+-]/g, '')
  if (!cleaned || cleaned === '-' || cleaned === '.' || cleaned === '-.') return 0
  const parsed = Number(cleaned)
  return Number.isFinite(parsed) ? parsed : 0
}

function formatMoney(value: number | null | undefined, includeSign = false): string {
  if (value == null || Number.isNaN(value)) return '—'
  const sign = includeSign ? (value >= 0 ? '+' : '-') : ''
  const absolute = Math.abs(value)
  return `${sign}$${absolute.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
}

function formatMoneyRounded(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value) || value <= 0) return '—'
  return `$${Math.round(value).toLocaleString('en-US')}`
}

function formatPrice(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value) || value <= 0) return '—'
  return `$${value.toFixed(2)}`
}

function formatPercent(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value)) return '—'
  return `${value >= 0 ? '+' : ''}${value.toFixed(1)}%`
}

function formatDisplayTime(value?: string | null): string {
  if (!value) return '—'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return '—'
  return value.includes('T') ? value.replace('T', ' ').slice(0, 19) : value
}

function formatElapsedTime(seconds: number | null): string {
  if (seconds == null || seconds < 0) return '—'
  const hours = Math.floor(seconds / 3600)
  const minutes = Math.floor((seconds % 3600) / 60)
  const secs = Math.floor(seconds % 60)
  if (hours > 0) return `${hours}h ${minutes}m`
  if (minutes > 0) return `${minutes}m ${secs}s`
  return `${secs}s`
}

function stopStageTone(stage: number): string {
  if (stage === 0) return 'muted'
  if (stage === 1) return 'warning'
  return 'negative'
}

function stopStageLabel(stage: number): string {
  if (stage === 0) return '—'
  if (stage === 1) return 'S1'
  if (stage === 2) return 'S2'
  return `S${stage}`
}

function ageSeconds(value?: string | null, nowMs = Date.now()): number | null {
  if (!value) return null
  const timestamp = new Date(value).getTime()
  if (Number.isNaN(timestamp)) return null
  return Math.max(0, (nowMs - timestamp) / 1000)
}

function liveBadge(snapshot: OrdersFullSnapshot | null, nowMs: number) {
  if (!snapshot?.timestamp || snapshot.status === 'offline') {
    return { className: 'offline', label: 'OFFLINE' }
  }
  const age = ageSeconds(snapshot.timestamp, nowMs)
  // REQ-4.1: threshold raised from 3s to 5s — 3s was too aggressive for
  // a system with 250ms push intervals and normal network jitter.
  if (age != null && age > 5) {
    return { className: 'stale', label: `STALE ${Math.round(age)}s` }
  }
  return { className: 'live', label: 'LIVE' }
}

function envLabel(environment?: string | null): string {
  if (!environment) return 'PAPER'
  const normalized = environment.toUpperCase()
  if (normalized.startsWith('LIVE')) return 'LIVE'
  if (normalized.startsWith('PAPER')) return 'PAPER'
  return normalized
}

function renderTradeChip(tradeId: string, sessionTradeNum?: number | null, environment?: string | null, orderId?: string) {
  if (!tradeId && !orderId) return <span className="positions-dash">—</span>
  return (
    <TradeRefBadge tradeId={tradeId || orderId || undefined} sessionTradeNum={sessionTradeNum} environment={environment} compact />
  )
}

function trimStrike(symbol: string): string {
  // IBKR local_symbol format: "SPXW  260424P07150000"
  // Strip trailing zeros from the 8-digit padded strike, collapse double spaces
  return symbol
    .replace(/(\d{3,})0{3,}(?=\s|$)/, '$1')  // 07150000 → 07150, then...
    .replace(/(?<=[CP])0+(\d)/, '$1')          // P07150 → P7150
    .replace(/\s{2,}/g, ' ')                   // collapse double spaces
    .trim()
}

function cleanIbkrSymbol(symbol: string): string {
  // Remove IBKR 8-digit padded strike: "SPXW 260424P07150000 P7150" → "SPXW 260424P7150"
  // Step 1: strip duplicate suffix like " P7150" or " C7150" ONLY when there's already
  // a right+strike embedded earlier in the string (prevents stripping "ES P7400" → "ES")
  const hasEmbeddedStrike = /[CP]\d{4,}/.test(symbol.replace(/\s+[CP]\d+$/, ''))
  const stripped = hasEmbeddedStrike ? symbol.replace(/\s+[CP]\d+$/, '') : symbol
  // Step 2: convert 8-digit padded strike to real strike
  // Match: C or P followed by 8 digits (IBKR format), convert to actual strike
  return stripped
    .replace(/([CP])(\d{8})/, (_m, right, digits) => {
      const strike = Math.round(Number(digits) / 1000)
      return `${right}${strike}`
    })
    .replace(/\s{2,}/g, ' ')
    .trim()
}

function normalizePosition(row: OrderPositionRow, index: number, nowMs: number): NormalizedPosition {
  // ═══════════════════════════════════════════════════════════════════════════
  // LONG-ONLY SYSTEM ENFORCEMENT:
  // - side is ALWAYS 'LONG' - never 'SHORT'
  // - negative broker quantity = POLICY_VIOLATION, not a valid SHORT
  // - direction is ALWAYS 'LONG'
  // ═══════════════════════════════════════════════════════════════════════════
  
  // Raw broker quantity (can be negative for anomalies)
  const rawBrokerQuantity = parseNumber(row.raw_broker_quantity ?? row.quantity)
  
  // Detect policy violation: negative quantity in a long-only system
  const isPolicyViolation = rawBrokerQuantity < 0
  const policyViolation = isPolicyViolation 
    ? (row.policy_violation || `NEGATIVE_QUANTITY: broker reports qty=${rawBrokerQuantity}`)
    : null
  
  // Status: POLICY_VIOLATION if negative qty, otherwise from backend
  const status = isPolicyViolation 
    ? 'POLICY_VIOLATION' 
    : ((row.status ?? 'OPEN') as 'OPEN' | 'CLOSING' | 'CLOSED' | 'POLICY_VIOLATION')
  
  // Exit action: NONE for policy violations (block exits), SELL for normal
  const exitAction = isPolicyViolation ? 'NONE' : ((row.exit_action || row.close_action || 'SELL').toUpperCase() as 'SELL' | 'NONE')
  const closeAction = 'SELL'
  
  // Quantity is always positive (absolute value)
  const quantity = Math.abs(rawBrokerQuantity)
  const quantityAbs = parseNumber(row.quantity_abs) || quantity || 1
  const contract = formatContract({ local_symbol: row.local_symbol ?? undefined, symbol: (row.symbol || row.underlying) ?? undefined, right: (row.option_right || row.right) ?? undefined, strike: row.strike ?? undefined, contract_symbol: (row.contract_symbol || row.contract) ?? undefined })
  
  // P/L from backend (already correctly calculated)
  let pnlPercent: number | null = null
  const rawPercent = row.unrealized_pnl_percent ?? row.pnl_pct
  if (typeof rawPercent === 'number') {
    pnlPercent = Number.isFinite(rawPercent) ? rawPercent : null
  } else if (rawPercent != null) {
    const parsed = parseNumber(rawPercent)
    pnlPercent = Number.isFinite(parsed) ? parsed : null
  }
  const pnlTotal = parseNumber(row.unrealized_pnl_dollars ?? row.pnl_total ?? row.pnl_dollar)

  // Lifecycle fields
  const stopStage = parseNumber(row.stop_stage) || 0
  const entryTime = row.entry_time ?? row.entry_ts ?? null
  let elapsedSeconds: number | null = null
  if (entryTime) {
    const entryTs = new Date(entryTime).getTime()
    if (!Number.isNaN(entryTs)) {
      elapsedSeconds = Math.max(0, (nowMs - entryTs) / 1000)
    }
  }
  const stage = row.stage ?? row.current_stage ?? null

  // Prices
  const entryPrice = parseNumber(row.entry_price ?? row.entry_per_contract ?? row.entry)
  const markPrice = parseNumber(row.mark_price ?? row.current_price ?? row.current)
  const bid = parseNumber(row.bid)
  const ask = parseNumber(row.ask)
  const mid = row.mid != null ? parseNumber(row.mid) : (bid && ask ? (bid + ask) / 2 : null)

  // Exit capabilities - disabled for policy violations
  const canLimitExit = isPolicyViolation ? false : (row.can_limit_exit ?? true)
  const canMarketExit = isPolicyViolation ? false : (row.can_market_exit ?? true)

  // Invariants
  const invariantsPassed = row.invariants_passed ?? true
  const invariantErrors = row.invariant_errors ?? []
  
  // ═══════════════════════════════════════════════════════════════════════════
  // TARGET MODEL:
  // - targetPrice = entry * (1 + targetPercent) - COMPUTED INTENT
  // - exitOrderPrice = actual working SELL limit - EXECUTION STATE
  // - exitOrderDeviationReason = why they differ
  // ═══════════════════════════════════════════════════════════════════════════
  const targetPrice = parseNumber(row.target_price ?? row.target) || null
  const targetPercent = row.target_percent ?? row.profit_pct ?? null
  const rawExitOrderPrice = parseNumber(row.exit_order_price)
  // MKT orders have lmtPrice=0 or Number.MAX_VALUE from IBKR — normalize to null
  const exitOrderPrice = (rawExitOrderPrice > 0 && rawExitOrderPrice < 100_000) ? rawExitOrderPrice : null
  const exitOrderDeviationReason = row.exit_order_deviation_reason ?? null

  return {
    // Identity
    positionId: String(row.position_id ?? `pos_${row.con_id ?? index}`),
    tradeId: String(row.trade_id ?? ''),
    sessionTradeNum: typeof row.session_trade_num === 'number' ? row.session_trade_num : null,
    brokerPositionKey: String(row.broker_position_key ?? row.con_id ?? ''),
    broker: String((row as any).broker || 'ibkr'),
    
    // Contract
    underlying: String(row.underlying ?? row.symbol ?? ''),
    contract,
    assetType: String(row.asset_type ?? 'OPTION'),
    optionRight: row.option_right ?? row.right ?? null,
    strike: row.strike ?? null,
    expiry: row.expiry ?? null,
    multiplier: parseNumber(row.multiplier) || 100,
    
    // Position state - ALWAYS LONG in long-only system
    quantity,
    quantityAbs,
    side: 'LONG',  // NEVER SHORT
    
    // Prices
    entryPrice,
    markPrice,
    currentPrice: markPrice,
    bid,
    ask,
    mid,
    
    // P/L
    pnlPercent,
    pnlTotal,
    
    // Exit capabilities
    exitAction,
    closeAction,
    canLimitExit,
    canMarketExit,
    
    // Target/Stop - TARGET IS COMPUTED FROM ENTRY + CONFIGURED %
    targetPrice,
    targetPercent,
    stopPrice: parseNumber(row.stop_price) || null,
    targetEnabled: row.target_enabled ?? false,
    stopEnabled: row.stop_enabled ?? false,
    stopStage,
    
    // Working exit order (SEPARATE from strategy target)
    exitOrderPrice,
    exitOrderDeviationReason,
    
    // Working orders
    hasWorkingExitOrder: row.has_working_exit_order ?? (exitOrderPrice != null && exitOrderPrice > 0),
    workingExitOrderIds: row.working_exit_order_ids ?? [],
    
    // Fill tracking
    totalFilled: parseNumber((row as any).total_filled) || 0,
    profitLocked: parseNumber((row as any).profit_locked) || 0,
    buyOrderQty: parseNumber((row as any).buy_order_qty) || 0,
    
    // Metadata
    status,
    dataSource: String(row.data_source ?? 'runtime_store'),
    asOf: String(row.as_of ?? new Date().toISOString()),
    
    // Invariants
    invariantsPassed,
    invariantErrors,
    policyViolation,
    rawBrokerQuantity,
    targetMissingReason: row.target_missing_reason ?? null,

    // Legacy compatibility - ALWAYS LONG
    direction: 'LONG',
    conId: String(row.con_id ?? row.broker_position_key ?? ''),
    optionDesc: String(row.option_desc || contract),
    quoteAgeSec: row.quote_age_sec ?? row.age_sec ?? null,
    entryTime,
    elapsedSeconds,
    stage,
    managementPolicy: String((row as any).management_policy || 'system_managed'),
  }
}

function normalizeOrder(row: WorkingOrderRow, index: number): NormalizedOrder {
  const entryPrice = parseNumber(row.entry_price)
  const rawLimitPrice = parseNumber(row.lmt_price)
  // MKT orders have lmtPrice=0 or Number.MAX_VALUE from IBKR — normalize to 0
  const limitPrice = (rawLimitPrice <= 0 || rawLimitPrice > 100_000) ? 0 : rawLimitPrice
  const isMktOrder = (row.order_type === 'MKT' || limitPrice === 0)
  
  // ═══════════════════════════════════════════════════════════════════════════
  // TARGET MODEL:
  // - target_price = entry * (1 + profit_pct) - COMPUTED from backend
  // - lmt_price = actual SELL order limit - EXECUTION STATE
  // - For SELL orders, prefer entry × (1 + %) as the config target.
  //   Fall back to backend target_price, then limit as last resort.
  // ═══════════════════════════════════════════════════════════════════════════
  const rawTargetPercent = parseNumber(row.target_percent) || 0
  const _action = row.action || (row as any).side || ''
  const computedTarget = (_action === 'SELL' && entryPrice > 0 && rawTargetPercent > 0)
    ? Math.round(entryPrice * (1 + rawTargetPercent) * 100) / 100
    : 0
  const targetPrice = _action === 'SELL'
    ? computedTarget || parseNumber(row.target_price) || (isMktOrder ? 0 : limitPrice)
    : 0
  // Use backend target_percent if available; otherwise derive from entry → limit
  // Skip derivation for MKT orders (limitPrice is meaningless)
  const targetPercent = rawTargetPercent > 0
    ? rawTargetPercent
    : (_action === 'SELL' && entryPrice > 0 && limitPrice > 0 && !isMktOrder)
      ? (limitPrice - entryPrice) / entryPrice
      : 0
  
  return {
    orderId: String(row.order_id ?? ''),
    tradeId: String(row.trade_id ?? ''),
    sessionTradeNum: typeof row.session_trade_num === 'number' ? row.session_trade_num : null,
    conId: String(row.con_id ?? ''),
    symbol: cleanIbkrSymbol(formatContract({ local_symbol: (row as any).local_symbol, symbol: row.symbol, right: (row as any).right, strike: (row as any).strike, contract_symbol: (row as any).contract_symbol })),
    action: String(row.action || (row as any).side || '—'),
    orderType: isMktOrder ? 'MKT' : String(row.order_type || 'LMT'),
    qty: parseNumber(row.qty) || 1,
    filledQty: parseNumber((row as any).filled_qty) || 0,
    limitPrice,
    bid: parseNumber(row.bid),
    ask: parseNumber(row.ask),
    quoteAge: row.quote_age ?? null,
    status: String(row.status || 'Pending'),
    crossedDuration: row.crossed_duration ?? null,
    errorMessage: String(row.error_msg || ''),
    broker: String((row as any).broker || 'ibkr'),
    entryPrice,
    targetPrice,
    targetPercent,
    configTargetPrice: parseNumber(row.config_target_price),
    configTargetPct: parseNumber(row.config_target_pct),
    strike: row.strike != null ? Number(row.strike) || null : null,
    optionRight: (() => {
      const r = String((row as any).right ?? '').toUpperCase().charAt(0)
      return r === 'C' ? 'C' : r === 'P' ? 'P' : null
    })(),
  }
}

function isOrdersSnapshot(value: unknown): value is OrdersFullSnapshot {
  if (!value || typeof value !== 'object') return false
  return 'data' in value
}

function HeroMetric({ value, label, tone = 'neutral' }: { value: string; label: string; tone?: 'neutral' | 'gold' | 'positive' | 'negative' | 'muted' }) {
  return (
    <div className="positions-hero-card">
      <div className={`positions-hero-value ${tone}`}>{value}</div>
      <div className="positions-hero-label">{label}</div>
    </div>
  )
}

function statusTone(status: string): string {
  if (status.includes('Crossed >3s') || status.includes('Invalid') || status.includes('Error')) return 'negative'
  if (status.includes('Crossed') || status.includes('Cancelling')) return 'warning'
  if (status.includes('Resting')) return 'muted'
  return 'gold'
}

function quoteAgeTone(age: number | null): string {
  if (age == null) return 'muted'
  if (age < 2) return 'positive'
  if (age < 5) return 'warning'
  return 'negative'
}


export function PositionsPage() {
  const [snapshot, setSnapshot] = useState<OrdersFullSnapshot | null>(null)
  const [nowMs, setNowMs] = useState(() => Date.now())
  const [toast, setToast] = useState<ToastState | null>(null)
  const [dialog, setDialog] = useState<DialogState>(null)
  const [limitPosition, setLimitPosition] = useState<NormalizedPosition | null>(null)
  const [limitPrice, setLimitPrice] = useState('')
  const [pendingAction, setPendingAction] = useState<ActionKind | null>(null)
  // Wave 8 (T8.2): Track positions that are being closed (visual "CLOSING" state)
  // Positions disappear only when broker confirms qty=0 in next WS push
  const [closingPositions, setClosingPositions] = useState<Set<string>>(new Set())
  const [socketState, setSocketState] = useState<ConnectionState>('connecting')
  const [modifyDialog, setModifyDialog] = useState<{ order: NormalizedOrder; price: string; quantity: string; targetPct: string } | null>(null)
  const [modifyPending, setModifyPending] = useState(false)
  const [chartTarget, setChartTarget] = useState<OptionChartTarget | null>(null)
  const prevEventSeqRef = useRef(0)
  // ── RAF batching: coalesce rapid WS messages into one state update per frame ──
  const pendingSnapshotRef = useRef<OrdersFullSnapshot | null>(null)
  const rafIdRef = useRef<number | null>(null)
  // ── Scalper suppression: after optimistic sell/close-all, suppress WS
  // updates from restoring positions that are being closed.  Keyed by con_id.
  // Expires after 3s (enough for any market fill).
  const suppressRef = useRef<Set<string>>(new Set())
  const suppressTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  // REQ-3.5: Track how long the WS has been disconnected so we can show
  // "Reconnecting" (yellow) for up to 5s before switching to "Disconnected" (red).
  const disconnectSinceRef = useRef<number | null>(null)

  // Flush pending snapshot on the next animation frame (coalesces rapid WS ticks)
  const scheduleSnapshotFlush = (snap: OrdersFullSnapshot) => {
    pendingSnapshotRef.current = snap
    if (rafIdRef.current === null) {
      rafIdRef.current = requestAnimationFrame(() => {
        rafIdRef.current = null
        const pending = pendingSnapshotRef.current
        if (pending) {
          pendingSnapshotRef.current = null
          startTransition(() => setSnapshot(pending))
        }
      })
    }
  }

  useEffect(() => {
    let cancelled = false
    const load = async () => {
      try {
        const data = await getOrdersStatus()
        if (!cancelled) {
          startTransition(() => setSnapshot(data))
        }
      } catch {
        // WebSocket can still recover the page.
      }
    }

    void load()
    const dispose = wsManager.open('positions-orders', {
      path: '/ws/orders',
      onStateChange: (state) => {
        if (state === 'connected') {
          disconnectSinceRef.current = null
        } else if (state === 'disconnected' || state === 'error') {
          if (disconnectSinceRef.current === null) {
            disconnectSinceRef.current = Date.now()
          }
        }
        setSocketState(state)
      },
      onMessage: (message) => {
        if (isOrdersSnapshot(message)) {
          // Filter out positions AND ALL orders for contracts being actively closed
          const suppressed = suppressRef.current
          if (suppressed.size > 0 && message.data) {
            const data = message.data as any
            // ELITE-GRADE: Smart suppression clearing — when broker confirms
            // a position is truly gone (not in the push), clear its suppression
            // early. This handles the normal case where fill completes in <30s.
            if (Array.isArray(data.positions)) {
              const brokerConIds = new Set(data.positions.map((p: any) => String(p.con_id)))
              for (const suppressedConId of [...suppressed]) {
                if (!brokerConIds.has(suppressedConId)) {
                  // Broker confirms this position is gone — clear suppression
                  suppressed.delete(suppressedConId)
                }
              }
              // If all suppressions cleared, cancel the timer
              if (suppressed.size === 0 && suppressTimerRef.current) {
                clearTimeout(suppressTimerRef.current)
                suppressTimerRef.current = null
              }
            }

            const filteredPositions = Array.isArray(data.positions)
              ? data.positions.filter((p: any) => !suppressed.has(String(p.con_id)))
              : data.positions
            const filteredOrders = Array.isArray(data.open_orders)
              ? data.open_orders.filter((o: any) => {
                  // Suppress ANY order for positions being closed (catches
                  // old profit-targets AND new emergency-sell MKT orders)
                  if (o.con_id != null && suppressed.has(String(o.con_id))) return false
                  return true
                })
              : data.open_orders
            const filtered = {
              ...message,
              data: { ...data, positions: filteredPositions, open_orders: filteredOrders },
            }
            scheduleSnapshotFlush(filtered as OrdersFullSnapshot)
          } else {
            scheduleSnapshotFlush(message)
          }
        }
      },
    })

    return () => {
      cancelled = true
      dispose()
      if (rafIdRef.current !== null) {
        cancelAnimationFrame(rafIdRef.current)
        rafIdRef.current = null
      }
    }
  }, [])

  useEffect(() => {
    if (socketState !== 'connected') return
    // REQ-8.2: Reset the event sequence counter on every new WS connection so
    // it doesn't accumulate across reconnects and cause false "sequence divergence".
    prevEventSeqRef.current = 0
    void refreshSnapshot()
  }, [socketState])

  useEffect(() => {
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [])

  // ── Staleness recovery: poll REST every 2s when WebSocket data is stale ──
  // Intentionally excludes `nowMs` from deps — age is computed inline from
  // Date.now() so we don't re-create the interval on every 1-second clock tick.
  // Including nowMs caused a new setInterval to be created every second while
  // stale, generating timer churn with no functional benefit.
  useEffect(() => {
    const ts = snapshot?.timestamp
    if (!ts) return
    const age = (Date.now() - new Date(ts).getTime()) / 1000
    if (age < 5) return // Data is fresh, no need to poll
    // Data is stale — poll REST to recover
    const poll = window.setInterval(async () => {
      try {
        const data = await getOrdersStatus()
        // Apply suppression filter (same as WS handler)
        const suppressed = suppressRef.current
        if (suppressed.size > 0 && data?.data) {
          const d = data.data as any
          const fp = Array.isArray(d.positions)
            ? d.positions.filter((p: any) => !suppressed.has(String(p.con_id)))
            : d.positions
          const fo = Array.isArray(d.open_orders)
            ? d.open_orders.filter((o: any) => !(o.con_id != null && suppressed.has(String(o.con_id))))
            : d.open_orders
          startTransition(() => setSnapshot({ ...data, data: { ...d, positions: fp, open_orders: fo } } as any))
        } else {
          startTransition(() => setSnapshot(data))
        }
      } catch { /* WebSocket may recover */ }
    }, 2000)
    return () => window.clearInterval(poll)
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [snapshot?.timestamp])

  // Auto-refresh when fill events happen (event_sequence changes indicate fills/cancels)
  useEffect(() => {
    const eventSeq = snapshot?.data.event_sequence ?? 0
    if (prevEventSeqRef.current > 0 && eventSeq > prevEventSeqRef.current) {
      // Event sequence jumped — a fill or cancel happened. Refresh after a short delay
      // to let the backend process the fill and place the sell order.
      const t1 = window.setTimeout(() => { void refreshSnapshot() }, 300)
      const t2 = window.setTimeout(() => { void refreshSnapshot() }, 1200)
      prevEventSeqRef.current = eventSeq
      return () => { window.clearTimeout(t1); window.clearTimeout(t2) }
    }
    prevEventSeqRef.current = eventSeq
  }, [snapshot?.data.event_sequence])

  useEffect(() => {
    if (!toast) return undefined
    const timer = window.setTimeout(() => setToast(null), 3200)
    return () => window.clearTimeout(timer)

  }, [toast])

  const positions = useMemo(() => (snapshot?.data.positions || [])
    .filter((row: any) => {
      // Exclude spread positions — they belong in the Spread Manager page
      if (row.is_spread === true) return false
      const tid = row.trade_id || row.order_ref || ''
      if (tid.startsWith('SPR_') || tid.startsWith('CLS_SPR_') ||
          tid.startsWith('IC_') || tid.startsWith('CLS_IC_') ||
          tid.startsWith('STR_') || tid.startsWith('CLS_STR_') ||
          tid.startsWith('SNG_') || tid.startsWith('CLS_SNG_')) return false
      return true
    })
    .map((row, index) => normalizePosition(row, index, nowMs)).sort((a, b) => {
    if (a.tradeId && b.tradeId) return Number(b.tradeId) - Number(a.tradeId)
    return a.contract.localeCompare(b.contract)
  }), [snapshot?.data.positions, nowMs])
  const orders = useMemo(() => (snapshot?.data.open_orders || [])
    .filter((o: any) => {
      // Exclude spread orders — they belong in the Spread Manager page
      if (o.is_spread === true) return false
      const tid = o.trade_id || o.order_ref || ''
      if (tid.startsWith('SPR_') || tid.startsWith('CLS_SPR_') ||
          tid.startsWith('IC_') || tid.startsWith('CLS_IC_') ||
          tid.startsWith('STR_') || tid.startsWith('CLS_STR_') ||
          tid.startsWith('SNG_') || tid.startsWith('CLS_SNG_')) return false
      return true
    })
    .map(normalizeOrder).filter(o => {
    const s = o.status.toLowerCase()
    // Exclude filled/cancelled/inactive orders
    if (s === 'filled' || s === 'cancelled' || s === 'inactive') return false
    // Exclude ghost orders with no action or no option contract (stale parent orders)
    if (!o.action || o.action === '—') return false
    if (o.action !== 'BUY' && o.action !== 'SELL') return false
    return true
  }).sort((a, b) => {
    if (a.action !== b.action) return a.action === 'BUY' ? -1 : 1
    return Number(b.orderId) - Number(a.orderId)
  }), [snapshot?.data.open_orders])

  const system = snapshot?.data.system || {
    running: false,
    pid: null,
    broker_connected: false,
    shutdown: false,
    environment: 'paper',
    dry_run: false,
    controls: { start: false, stop: false, restart: false },
  }
  const freshness = liveBadge(snapshot, nowMs)
  const heartbeat = `ws ${socketState} · seq ${snapshot?.data.stream_sequence ?? 0}/${snapshot?.data.event_sequence ?? 0} · updated ${formatDisplayTime(snapshot?.timestamp)}`
  // REQ-3.5: Show "Reconnecting" (yellow) for up to 5s after disconnect;
  // only flip to "Disconnected" (red) once the gap exceeds 5 seconds.
  const disconnectAge = (socketState === 'disconnected' || socketState === 'error')
    ? (disconnectSinceRef.current != null ? (nowMs - disconnectSinceRef.current) / 1000 : 0)
    : 0
  const isReconnecting = (socketState === 'disconnected' || socketState === 'error') && disconnectAge < 5
  const operatorStateLabel = socketState === 'connected'
    ? 'Connected'
    : socketState === 'connecting' || isReconnecting
      ? 'Reconnecting'
      : socketState === 'error'
        ? 'Error'
        : 'Disconnected'
  const operatorStateClass = socketState === 'connected'
    ? 'ready'
    : socketState === 'connecting' || isReconnecting
      ? 'loading'
      : 'failed'

  const isLiveReal = system.environment?.toLowerCase().startsWith('live') && !system.dry_run

  const netPnl = positions.reduce((sum, position) => sum + position.pnlTotal, 0)
  const capitalStart = positions.reduce((sum, position) => sum + (position.entryPrice > 0 ? position.entryPrice * position.quantityAbs * position.multiplier : 0), 0)
  const capitalNow = positions.reduce((sum, position) => {
    const mark = position.currentPrice > 0 ? position.currentPrice : (position.bid > 0 && position.ask > 0 ? (position.bid + position.ask) / 2 : 0)
    return sum + (mark > 0 ? mark * position.quantityAbs * position.multiplier : 0)
  }, 0)

  const showToast = (message: string, tone: ToastTone) => setToast({ message, tone })

  const refreshSnapshot = async () => {
    try {
      const raw = await getOrdersStatus()
      // Apply active suppression (same logic as WS handler) so a REST refresh
      // during the suppression window doesn't re-add ghost positions/orders.
      const suppressed = suppressRef.current
      if (suppressed.size > 0 && raw?.data) {
        const data = raw.data as any
        const filteredPositions = Array.isArray(data.positions)
          ? data.positions.filter((p: any) => !suppressed.has(String(p.con_id)))
          : data.positions
        const filteredOrders = Array.isArray(data.open_orders)
          ? data.open_orders.filter((o: any) => {
              if (o.con_id != null && suppressed.has(String(o.con_id))) return false
              return true
            })
          : data.open_orders
        setSnapshot({ ...raw, data: { ...data, positions: filteredPositions, open_orders: filteredOrders } } as any)
      } else {
        setSnapshot(raw)
      }
    } catch {
      // Let websocket update if direct refresh fails.
    }
  }

  // ── Modify Order functions ──
  const openModifyDialog = (order: NormalizedOrder) => {
    const price = order.limitPrice || 0
    const qty = order.qty || 1
    let targetPctInit = ''
    if (order.action === 'SELL' && order.entryPrice > 0 && price > 0) {
      const pct = ((price - order.entryPrice) / order.entryPrice) * 100
      if (pct > 0 && pct < 500) targetPctInit = pct.toFixed(1)
    } else if (order.targetPercent > 0) {
      targetPctInit = String(order.targetPercent > 1 ? order.targetPercent : order.targetPercent * 100)
    }
    setModifyDialog({ order, price: price > 0 ? price.toFixed(2) : '', quantity: qty.toString(), targetPct: targetPctInit })
  }

  const doModifyOrder = async () => {
    if (!modifyDialog) return
    const price = parseFloat(modifyDialog.price)
    const qty = parseInt(modifyDialog.quantity) || 1
    const tgtPctRaw = modifyDialog.targetPct.trim()
    const tgtPctNum = tgtPctRaw === '' ? undefined : parseFloat(tgtPctRaw)
    if (tgtPctNum != null && (isNaN(tgtPctNum) || tgtPctNum < 0 || tgtPctNum > 500)) {
      showToast('Target % must be between 0 and 500', 'err'); return
    }
    if (!price || price <= 0) { showToast('Enter a valid price', 'err'); return }
    setModifyPending(true)
    try {
      const order = modifyDialog.order
      const orderIds: string[] = (order as any)._groupOrderIds ?? [order.orderId]
      const errors: string[] = []
      for (const oid of orderIds) {
        // Route to broker-specific modify endpoint
        const broker = order.broker || 'ibkr'
        let result: any
        if (broker !== 'ibkr') {
          // Non-IBKR: use modifyOrderAction which calls /modify-broker-order
          const currentQty = order.qty || 1
          const qtyChanged = qty !== currentQty
          result = await modifyOrderAction(
            { broker, order_id: oid },
            price,
            qtyChanged ? qty : undefined,
            tgtPctNum,
          )
        } else {
          // IBKR: use existing modify path
          result = await modifyOrder(oid, price, true, qty, tgtPctNum)
        }
        if (result.status === 'error') errors.push(result.message || `Order ${oid} failed`)
      }
      if (errors.length > 0) {
        showToast(errors.join('; '), 'err')
      } else {
        const tgtNote = tgtPctNum != null ? ` · target ${tgtPctNum}%` : ''
        showToast(
          orderIds.length > 1
            ? `${orderIds.length} orders modified to $${price.toFixed(2)} × ${qty}${tgtNote}`
            : `Order modified to $${price.toFixed(2)} × ${qty}${tgtNote}`,
          'ok',
        )
        setModifyDialog(null)
        await refreshSnapshot()
      }
    } catch (e: any) {
      showToast(e?.message || 'Modify failed', 'err')
    } finally { setModifyPending(false) }
  }

  const runAction = async (kind: ActionKind, fn: () => Promise<TradeActionResult>, conIdToRemove?: string | number | null) => {
    setPendingAction(kind)
    // Wave 8 (T8.2): Do NOT optimistically remove positions.
    // Show them with "CLOSING" state. They disappear only when the broker
    // confirms zero quantity in the next WS push (RuntimeStore projection).
    // This eliminates "position disappeared before close" incidents.
    let closingConIds: string[] = []
    if (kind === 'emergency' && conIdToRemove != null) {
      closingConIds = [String(conIdToRemove)]
    } else if (kind === 'close-all') {
      closingConIds = positions.map(p => String(p.conId))
    }
    // Mark positions as "closing" visually (tracked in state)
    if (closingConIds.length > 0) {
      setClosingPositions(prev => new Set([...prev, ...closingConIds]))
    }
    try {
      const result = await fn()
      showToast(result.message || 'Action submitted', 'ok')
      await refreshSnapshot()
    } catch (error) {
      const message = error instanceof Error ? error.message : 'Request failed'
      if (message.includes('409') || message.toLowerCase().includes('already in progress')) {
        showToast('Close already in progress — position being sold', 'ok')
      } else {
        // Real failure — clear closing state and refresh from broker truth
        if (closingConIds.length > 0) {
          setClosingPositions(prev => {
            const next = new Set(prev)
            closingConIds.forEach(id => next.delete(id))
            return next
          })
        }
        await refreshSnapshot()
        showToast(message, 'err')
      }
    } finally {
      setPendingAction(null)
      setDialog(null)
      setLimitPosition(null)
      setLimitPrice('')
    }
  }

  const confirmDialog = async () => {
    if (!dialog) return
    if (dialog.kind === 'emergency') {
      const pos = dialog.position
      if (pos.broker && pos.broker !== 'ibkr') {
        // Non-IBKR: use broker-aware emergency sell
        await runAction('emergency', () => emergencySellAction({
          broker: pos.broker, con_id: pos.positionId as any, symbol: pos.underlying, underlying: pos.underlying,
          strike: pos.strike ?? undefined, right: pos.optionRight || undefined, option_right: pos.optionRight || undefined,
          quantity: pos.quantity, expiry: pos.expiry || '',
        }), pos.positionId || null)
      } else {
        await runAction('emergency', () => emergencySell({ trade_id: pos.tradeId || null, con_id: pos.conId || null, confirm: true }), pos.conId || null)
      }
      return
    }
    if (dialog.kind === 'cancel-order') {
      // If this is a consolidated group row, cancel all individual order IDs
      const groupIds: string[] = (dialog.order as any)._groupOrderIds ?? [dialog.order.orderId]
      const idSet = new Set(groupIds.map(String))
      const orderBroker = dialog.order.broker || 'ibkr'
      // Snapshot the rows we're about to remove so we can restore on failure.
      const removedOrders = (snapshot?.data.open_orders || []).filter(
        (o: any) => idSet.has(String(o.order_id)),
      )
      setPendingAction('cancel-order')
      // Optimistically clear the order row(s) immediately for instant feedback.
      startTransition(() => setSnapshot(prev => prev ? {
        ...prev,
        data: {
          ...prev.data,
          open_orders: (prev.data as any).open_orders?.filter(
            (o: any) => !idSet.has(String(o.order_id)),
          ) ?? [],
        },
      } : prev))
      try {
        for (const id of groupIds) {
          if (orderBroker !== 'ibkr') {
            // Non-IBKR: use broker-aware cancel
            await cancelOrderAction({ broker: orderBroker, order_id: id })
          } else {
            await cancelOrder({ order_id: id, con_id: dialog.order.conId ? Number(dialog.order.conId) : undefined, confirm: true })
          }
        }
        showToast(`${groupIds.length} order(s) cancelled`, 'ok')
        await refreshSnapshot()
      } catch (error) {
        const message = error instanceof Error ? error.message : 'Request failed'
        // 404 / "not found" — order already gone, keep it removed.
        if (message.includes('404') || message.toLowerCase().includes('not found')) {
          showToast(`${groupIds.length} order(s) already gone`, 'ok')
        } else if (removedOrders.length > 0) {
          // Genuine failure — resync truth from broker so the row reappears.
          await refreshSnapshot()
          showToast(message, 'err')
        } else {
          showToast(message, 'err')
        }
      } finally {
        setPendingAction(null)
        setDialog(null)
      }
      return
    }
    if (dialog.kind === 'close-all') {
      // Flatten all: IBKR via existing endpoint, non-IBKR via broker-aware service
      await runAction('close-all', async () => {
        const allPositions = (snapshot?.data.positions || []) as any[]
        const ibkrPositions = allPositions.filter((p: any) => !p.broker || p.broker === 'ibkr')
        const nonIbkrPositions = allPositions.filter((p: any) => p.broker && p.broker !== 'ibkr')
        // IBKR flatten
        if (ibkrPositions.length > 0) {
          await closeAllPositions({ confirm: true })
        }
        // Non-IBKR flatten: emergency sell each
        if (nonIbkrPositions.length > 0) {
          await Promise.allSettled(nonIbkrPositions.map((p: any) => emergencySellAction({
            broker: p.broker, con_id: p.con_id, symbol: p.symbol || p.underlying,
            underlying: p.symbol || p.underlying, strike: p.strike,
            right: p.right || p.option_right, option_right: p.right || p.option_right,
            quantity: p.quantity, expiry: p.expiry || '',
          })))
        }
        return { status: 'ok' } as any
      })
      return
    }
    // Cancel all orders: IBKR via existing endpoint, non-IBKR via broker-aware service
    await runAction('cancel-all', async () => {
      const allOrders = (snapshot?.data.open_orders || []) as any[]
      const ibkrOrders = allOrders.filter((o: any) => !o.broker || o.broker === 'ibkr')
      const nonIbkrOrders = allOrders.filter((o: any) => o.broker && o.broker !== 'ibkr')
      if (ibkrOrders.length > 0) {
        await cancelAllOrders({ confirm: true })
      }
      if (nonIbkrOrders.length > 0) {
        await Promise.allSettled(nonIbkrOrders.map((o: any) => cancelOrderAction({ broker: o.broker, order_id: o.order_id })))
      }
      return { status: 'ok' } as any
    })
  }

  const submitLimitSell = async () => {
    if (!limitPosition) return
    const price = Number(limitPrice)
    if (!Number.isFinite(price) || price <= 0) {
      showToast('Enter a valid limit price', 'err')
      return
    }
    if (limitPosition.broker && limitPosition.broker !== 'ibkr') {
      // Non-IBKR: use broker-aware limit sell
      await runAction('limit', () => limitSellAction({
        broker: limitPosition.broker, con_id: limitPosition.positionId as any,
        symbol: limitPosition.underlying, underlying: limitPosition.underlying,
        strike: limitPosition.strike ?? undefined, right: limitPosition.optionRight || undefined,
        option_right: limitPosition.optionRight || undefined, quantity: limitPosition.quantity,
        expiry: limitPosition.expiry || '',
      }, price))
    } else {
      await runAction('limit', () => limitSell({ trade_id: limitPosition.tradeId || null, con_id: limitPosition.conId || null, price, confirm: true }))
    }
  }

  return (
    <div className="positions-page">
      <SystemControlBar system={system} onRefresh={() => refreshSnapshot()} />
      {/* Option Chart popup — opened by clicking 👁 next to any contract */}
      <OptionChartModal target={chartTarget} onClose={() => setChartTarget(null)} />
      <AppPageHeader
        title="Positions Dashboard"
        environment={envLabel(system.environment)}
        subtitle={`Updated ${formatDisplayTime(snapshot?.timestamp)} · seq ${snapshot?.data.stream_sequence ?? 0}/${snapshot?.data.event_sequence ?? 0}`}
      >
        <PageHeaderChip tone={socketState === 'connected' ? 'live' : socketState === 'connecting' ? 'warn' : 'offline'}>
          Socket {operatorStateLabel}
        </PageHeaderChip>
        <DataSourceChip info={{ mode: (snapshot as any)?.mode, source: (snapshot as any)?.source, degraded_reason: (snapshot as any)?.degraded_reason }} />
        <PageHeaderChip tone={system.broker_connected ? 'live' : 'offline'}>
          {system.broker_connected ? 'Broker Connected' : 'Broker Offline'}
        </PageHeaderChip>
        <PageHeaderChip tone={freshness.className === 'live' ? 'live' : freshness.className === 'stale' ? 'warn' : 'offline'}>
          Orders {freshness.label}
        </PageHeaderChip>
        {system.dry_run ? <PageHeaderChip tone="warn">DRY RUN</PageHeaderChip> : null}
        {isLiveReal ? <PageHeaderChip tone="offline">🔴 LIVE</PageHeaderChip> : null}
        <VixBadge />
        <TrendDecisionBadge />
      </AppPageHeader>

      {isLiveReal ? (
        <div style={{ margin: '0 0 8px', padding: '6px 14px', background: '#2a0a0a', border: '1px solid #dc2626', borderRadius: 8, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 8 }}>
          <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#ef4444', display: 'inline-block', animation: 'pulse 2s infinite' }}></span>
          <span style={{ color: '#fca5a5', fontSize: 10, fontWeight: 700, letterSpacing: 0.8 }}>LIVE MODE — REAL ORDERS</span>
          <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#ef4444', display: 'inline-block', animation: 'pulse 2s infinite' }}></span>
        </div>
      ) : null}

      <div className="positions-live-strip">
        <span className="positions-live-item">
          <span className="label">Socket</span>
          <span className={`value ${operatorStateClass}`}>{operatorStateLabel}</span>
        </span>
        <span className="positions-live-item">
          <span className="label">Broker</span>
          <span className={`value ${system.broker_connected ? 'ready' : 'failed'}`}>{system.broker_connected ? 'Connected' : 'Offline'}</span>
        </span>
        <span className="positions-live-item">
          <span className="label">Orders Feed</span>
          <span className={`value ${freshness.className === 'live' ? 'ready' : freshness.className === 'stale' ? 'stale' : 'failed'}`}>{freshness.label}</span>
        </span>
        <span className="positions-live-item">
          <span className="label">Update Seq</span>
          <span className="value neutral">{snapshot?.data.stream_sequence ?? 0}</span>
        </span>
        <span className="positions-live-item">
          <span className="label">Events</span>
          <span className="value neutral">{snapshot?.data.event_sequence ?? 0}</span>
        </span>
      </div>
      <div className="positions-heartbeat">{heartbeat}</div>

      <div className="positions-hero" style={{ alignItems: 'stretch', flexWrap: 'nowrap' }}>
        <HeroMetric value={formatMoney(netPnl, true)} label="Net P/L" tone={netPnl >= 0 ? 'positive' : 'negative'} />
        <HeroMetric value={String(positions.length)} label="Positions" />
        <HeroMetric value={String(orders.length)} label="Working Orders" tone="gold" />
        <HeroMetric value={capitalStart > 0 ? `${formatMoneyRounded(capitalStart)} → ${formatMoneyRounded(capitalNow)}` : '—'} label="Capital" tone="muted" />

        {/* ── Max Profit Card ── */}
        <div className="positions-hero-card" style={{ minWidth: 100 }}>
          <div className={`positions-hero-value ${positions.length ? 'positive' : 'muted'}`} style={{ fontSize: 20 }}>
            {(() => {
              if (!positions.length) return '—'
              const maxProfit = positions.reduce((s, p) => {
                const exit = p.exitOrderPrice ?? p.targetPrice ?? 0
                if (exit > 0 && p.entryPrice > 0) return s + (exit - p.entryPrice) * p.quantityAbs * p.multiplier
                return s
              }, 0)
              return maxProfit > 0 ? `+$${maxProfit.toFixed(0)}` : '—'
            })()}
          </div>
          <div className="positions-hero-label">If Targets Fill</div>
        </div>

        {/* ── Session Timer Card ── */}
        {(() => {
          const now = new Date()
          const marketClose = new Date(now); marketClose.setHours(16, 0, 0, 0)
          const marketOpen = new Date(now); marketOpen.setHours(9, 30, 0, 0)
          const isOpen = now >= marketOpen && now < marketClose
          const msToClose = marketClose.getTime() - now.getTime()
          const minsLeft = Math.max(0, Math.floor(msToClose / 60000))
          const hh = Math.floor(minsLeft / 60)
          const mm = minsLeft % 60
          const urgencyColor = minsLeft <= 15 ? '#f87171' : minsLeft <= 30 ? '#fbbf24' : minsLeft <= 60 ? '#c9a84c' : '#4ade80'
          return (
            <div className="positions-hero-card" style={{ minWidth: 100, borderColor: `${urgencyColor}30` }}>
              <div className="positions-hero-value" style={{ fontSize: 18, color: isOpen ? urgencyColor : '#475569' }}>
                {isOpen ? `${hh}h ${mm}m` : 'Closed'}
              </div>
              <div className="positions-hero-label">Time Left</div>
            </div>
          )
        })()}

        {/* ── Action Buttons — pinned right edge ── */}
        <div style={{
          display: 'flex', flexDirection: 'column', gap: 8,
          marginLeft: 'auto', justifyContent: 'center', alignItems: 'stretch',
          minWidth: 130, flexShrink: 0,
        }}>
          <button
            type="button"
            className="btn-emergency large"
            style={{ width: '100%', padding: '12px 20px', fontSize: 12, borderRadius: 8, letterSpacing: '1.5px' }}
            onClick={() => {
              if (!positions.length) {
                showToast('No positions to close', 'err')
                return
              }
              void runAction('close-all', () => closeAllPositions({ confirm: true }))
            }}
            disabled={pendingAction != null}
          >
            CLOSE ALL
          </button>
          <button
            type="button"
            disabled={pendingAction != null || !orders.length}
            onClick={() => orders.length > 0 && setDialog({ kind: 'cancel-all', count: orders.length })}
            style={{
              width: '100%', padding: '9px 20px', borderRadius: 8,
              border: '1px solid rgba(251,191,36,0.4)',
              background: 'linear-gradient(135deg, rgba(251,191,36,0.12) 0%, rgba(251,191,36,0.06) 100%)',
              color: '#fbbf24', fontSize: 10, fontWeight: 700,
              cursor: (pendingAction || !orders.length) ? 'not-allowed' : 'pointer',
              textTransform: 'uppercase', letterSpacing: '1px',
              fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
              opacity: (pendingAction || !orders.length) ? 0.4 : 1,
              transition: 'all 0.2s',
            }}
          >
            ✕ CANCEL ALL
          </button>
        </div>
      </div>

      {/* ═══ WORKING ORDERS + OPEN POSITIONS ═══ */}
      <div style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 16,
        maxWidth: '100%',
        margin: '0 auto 20px',
        padding: '0 4px',
      }}>

        {/* ═══ WORKING ORDERS ═══ */}
        <div style={{
          display: 'flex', flexDirection: 'column',
          background: 'linear-gradient(180deg, #0d1525 0%, #0b1120 100%)',
          border: '1px solid #1e293b', borderRadius: 12,
          overflow: 'visible', minHeight: 0,
        }}>
          <div style={{
            padding: '10px 16px', borderBottom: '1px solid #1e293b',
            display: 'flex', alignItems: 'center', justifyContent: 'space-between',
            background: 'rgba(0,0,0,0.2)', flexShrink: 0,
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span style={{ fontSize: 11, fontWeight: 800, color: '#fbbf24', letterSpacing: '1.2px', textTransform: 'uppercase' }}>Working Orders</span>
              <span style={{
                background: orders.filter(o => o.status !== 'ValidationError').length > 0 ? 'rgba(251,191,36,0.15)' : 'rgba(255,255,255,0.05)',
                border: `1px solid ${orders.filter(o => o.status !== 'ValidationError').length > 0 ? 'rgba(251,191,36,0.3)' : '#1e293b'}`,
                color: orders.filter(o => o.status !== 'ValidationError').length > 0 ? '#fbbf24' : '#475569',
                borderRadius: 10, padding: '1px 8px', fontSize: 10, fontWeight: 700,
              }}>{orders.filter(o => o.status !== 'ValidationError').length}</span>
            </div>
            {orders.length > 0 && (
              <button type="button" disabled={pendingAction != null}
                onClick={() => setDialog({ kind: 'cancel-all', count: orders.length })}
                style={{
                  padding: '3px 10px', borderRadius: 4,
                  border: '1px solid rgba(248,113,113,0.35)',
                  background: 'rgba(248,113,113,0.10)',
                  color: '#f87171', fontSize: 9, fontWeight: 700,
                  cursor: pendingAction ? 'not-allowed' : 'pointer',
                  textTransform: 'uppercase', letterSpacing: '0.3px',
                  fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
                  opacity: pendingAction ? 0.5 : 1,
                }}>✕ Cancel All</button>
            )}
          </div>
          <div style={{ overflowY: 'auto', overflowX: 'auto', flex: 1, minHeight: 0 }}>
            <table style={{ width: '100%', borderCollapse: 'collapse', minWidth: 900 }}>
              <thead>
                <tr>
                  {['Trade#','Contract','Action','Type','Qty','Entry','Limit','Target','Bid','Ask','Status','Brk','Actions'].map(h => (
                    <th key={h} style={{
                      padding: '8px 8px', fontSize: 10, color: '#64748b', fontWeight: 700,
                      textTransform: 'uppercase', letterSpacing: '1px', textAlign: 'left',
                      borderBottom: '1px solid #1e293b', background: 'rgba(0,0,0,0.15)',
                      fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace", whiteSpace: 'nowrap',
                      ...(h === 'Actions' ? { minWidth: 150, width: 150 } : {}),
                      ...(h === 'Brk' ? { width: 36 } : {}),
                      ...(h === 'Type' ? { width: 40 } : {}),
                      ...(h === 'Qty' ? { width: 50 } : {}),
                    }}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {!orders.length ? (
                  <tr><td colSpan={13} style={{ padding: '16px 8px', color: '#334155', textAlign: 'center', fontSize: 11, fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace" }}>No working orders</td></tr>
                ) : (() => {
                  // Filter out ValidationError ghost orders — they'll never fill
                  // and just confuse users. Auto-cancel cleanup handles them on backend.
                  const validOrders = orders.filter(o => o.status !== 'ValidationError')
                  const sellGroups = new Map<string, typeof orders>()
                  const nonSellOrders: typeof orders = []
                  for (const order of validOrders) {
                    if (order.action === 'SELL') {
                      const key = `${order.tradeId || ''}:${order.conId || order.symbol}`
                      if (!sellGroups.has(key)) sellGroups.set(key, [])
                      sellGroups.get(key)!.push(order)
                    } else {
                      nonSellOrders.push(order)
                    }
                  }
                  const consolidatedOrders: typeof orders = [...nonSellOrders]
                  for (const [, group] of sellGroups) {
                    if (group.length === 1) {
                      consolidatedOrders.push(group[0])
                    } else {
                      const totalQty = group.reduce((s, o) => s + o.qty, 0)
                      const merged = { ...group[0], qty: totalQty }
                      ;(merged as any)._groupOrderIds = group.map(o => o.orderId)
                      ;(merged as any)._groupCount = group.length
                      consolidatedOrders.push(merged)
                    }
                  }
                  const _td: React.CSSProperties = { padding: '8px 8px', fontSize: 12, fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace", color: '#e2e8f0', borderBottom: '1px solid rgba(255,255,255,0.04)', whiteSpace: 'nowrap' }
                  return consolidatedOrders.map((order) => {
                    const isBuy = order.action === 'BUY'
                    const isGroup = ((order as any)._groupCount ?? 1) > 1
                    const remainingQty = order.filledQty > 0 ? order.qty - order.filledQty : order.qty
                    const isPartial = order.filledQty > 0 && remainingQty > 0
                    return (
                      <tr key={order.orderId || `${order.symbol}-${order.limitPrice}`} style={{ borderLeft: `3px solid ${isBuy ? 'rgba(74,222,128,0.5)' : 'rgba(248,113,113,0.5)'}` }}>
                        <td style={_td}>{renderTradeChip(order.tradeId, order.sessionTradeNum, undefined, order.orderId)}</td>
                        <td style={{ ..._td, color: '#7dd3fc', fontWeight: 600 }}>
                          <span style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                            {order.symbol}
                            {order.strike != null && Number(order.strike) > 0 && order.optionRight && (
                              <button
                                type="button"
                                onClick={() => setChartTarget({
                                  symbol: (() => {
                                    // Extract root underlying from the formatted "ES P7400" string
                                    const parts = order.symbol.split(' ')
                                    return parts[0] || order.symbol
                                  })(),
                                  strike: Number(order.strike),
                                  right: order.optionRight!,
                                  bid: order.bid || null,
                                  ask: order.ask || null,
                                })}
                                title={`Open option chart for ${order.symbol}`}
                                style={{ background: 'none', border: 'none', cursor: 'pointer', color: '#38bdf8', padding: '0 2px', fontSize: 11, opacity: 0.8, lineHeight: 1, flexShrink: 0 }}
                              >👁</button>
                            )}
                          </span>
                        </td>
                        <td style={{ ..._td, color: isBuy ? '#4ade80' : '#f87171', fontWeight: 800 }}>
                          {order.action}
                          {isGroup && <span style={{ color: '#64748b', fontSize: 9 }}> ({(order as any)._groupCount})</span>}
                        </td>
                        <td style={{ ..._td, color: '#94a3b8' }}>{order.orderType}</td>
                        <td style={{ ..._td, color: isPartial ? '#fbbf24' : '#e2e8f0', fontWeight: isPartial ? 700 : 400 }}>
                          {isPartial ? (
                            <span title={`${order.filledQty} filled of ${order.qty} — ${remainingQty} working`}>
                              x{remainingQty}<span style={{ color: '#64748b', fontSize: 9, marginLeft: 3 }}>({order.filledQty}/{order.qty})</span>
                            </span>
                          ) : <>x{order.qty}</>}
                        </td>
                        <td style={{ ..._td, color: '#94a3b8' }}>{order.entryPrice ? formatPrice(order.entryPrice) : '—'}</td>
                        <td style={{ ..._td, color: '#fbbf24', fontWeight: 700 }}>{order.limitPrice > 0 ? formatPrice(order.limitPrice) : order.orderType === 'MKT' ? 'MKT' : '—'}</td>
                        <td style={{ ..._td, color: '#c9a84c' }}>
                          {order.action === 'SELL' && order.entryPrice > 0 && order.limitPrice > 0
                            ? (() => {
                                const pct = ((order.limitPrice - order.entryPrice) / order.entryPrice * 100)
                                const c = pct >= 0 ? '#4ade80' : '#f87171'
                                return <span style={{ color: c, fontWeight: 700 }}>{pct >= 0 ? '+' : ''}{pct.toFixed(1)}%</span>
                              })()
                            : order.targetPrice && order.targetPrice > 0
                              ? (() => {
                                  const pct = order.entryPrice > 0 ? ((order.targetPrice - order.entryPrice) / order.entryPrice * 100).toFixed(0) : null
                                  return <><span style={{ fontSize: 10 }}>{formatPrice(order.targetPrice)}</span>{pct != null && <span style={{ color: '#64748b', fontSize: 9 }}> ({pct}%)</span>}</>
                                })()
                              : <span style={{ color: '#334155' }}>—</span>}
                        </td>
                        <td style={{ ..._td, color: '#86efac' }}>{formatPrice(order.bid)}</td>
                        <td style={{ ..._td, color: '#fca5a5' }}>{formatPrice(order.ask)}</td>
                        <td style={{ ..._td, color: order.crossedDuration != null && order.crossedDuration > 3 ? '#f87171' : order.crossedDuration != null && order.crossedDuration > 0 ? '#fbbf24' : '#64748b' }}>
                          {order.status}
                          {order.crossedDuration != null && order.crossedDuration > 0 && (
                            <span style={{ fontSize: 9, marginLeft: 3, color: order.crossedDuration > 3 ? '#f87171' : '#fbbf24' }}>
                              ({order.crossedDuration.toFixed(1)}s)
                            </span>
                          )}
                          {order.errorMessage && (
                            <div style={{ fontSize: 9, color: '#f87171', marginTop: 1, maxWidth: 120, overflow: 'hidden', textOverflow: 'ellipsis' }} title={order.errorMessage}>
                              {order.errorMessage}
                            </div>
                          )}
                        </td>
                        <td style={{ ..._td, color: '#c9a84c', fontWeight: 700, fontSize: 9, letterSpacing: '0.3px' }}>
                          {brokerBadge(order.broker)}
                        </td>
                        <td style={{ ..._td, textAlign: 'center' }}>
                          <div style={{ display: 'flex', gap: 6, justifyContent: 'center' }}>
                            <button type="button" disabled={pendingAction != null || isGroup}
                              onClick={() => openModifyDialog(order)}
                              title={isGroup ? 'Use Cancel for grouped orders' : 'Modify order price/qty'}
                              style={{
                                padding: '4px 8px', borderRadius: 5,
                                border: '1px solid rgba(201,168,76,0.35)',
                                background: 'rgba(201,168,76,0.10)',
                                color: (pendingAction || isGroup) ? '#475569' : '#c9a84c',
                                fontSize: 10, fontWeight: 700,
                                fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
                                cursor: (pendingAction || isGroup) ? 'not-allowed' : 'pointer',
                                textTransform: 'uppercase', letterSpacing: '0.3px',
                              }}>Modify</button>
                            <button type="button" disabled={pendingAction != null}
                              onClick={() => setDialog({ kind: 'cancel-order', order })}
                              style={{
                                padding: '4px 8px', borderRadius: 5,
                                border: '1px solid rgba(248,113,113,0.35)',
                                background: 'rgba(248,113,113,0.10)',
                                color: pendingAction ? '#475569' : '#f87171',
                                fontSize: 10, fontWeight: 700,
                                fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
                                cursor: pendingAction ? 'not-allowed' : 'pointer',
                                textTransform: 'uppercase', letterSpacing: '0.3px',
                              }}>{isGroup ? `✕ Cancel (${(order as any)._groupCount})` : 'Cancel'}</button>
                          </div>
                        </td>
                      </tr>
                    )
                  })
                })()}
              </tbody>
            </table>
          </div>
        </div>

        {/* ═══ OPEN POSITIONS ═══ */}
        <div style={{
          display: 'flex', flexDirection: 'column',
          background: 'linear-gradient(180deg, #0d1525 0%, #0b1120 100%)',
          border: '1px solid #1e293b', borderRadius: 12,
          overflow: 'visible', minHeight: 0,
        }}>
          <div style={{
            padding: '10px 16px', borderBottom: '1px solid #1e293b',
            display: 'flex', alignItems: 'center', justifyContent: 'space-between',
            background: 'rgba(0,0,0,0.2)', flexShrink: 0,
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span style={{ fontSize: 11, fontWeight: 800, color: '#4ade80', letterSpacing: '1.2px', textTransform: 'uppercase' }}>Open Positions</span>
              <span style={{
                background: positions.length > 0 ? 'rgba(74,222,128,0.15)' : 'rgba(255,255,255,0.05)',
                border: `1px solid ${positions.length > 0 ? 'rgba(74,222,128,0.3)' : '#1e293b'}`,
                color: positions.length > 0 ? '#4ade80' : '#475569',
                borderRadius: 10, padding: '1px 8px', fontSize: 10, fontWeight: 700,
              }}>{positions.length}</span>
              {/* Net P/L summary in header */}
              {positions.length > 0 && (() => {
                const totalPnl = positions.reduce((s, p) => s + p.pnlTotal, 0)
                const c = totalPnl >= 0 ? '#4ade80' : '#f87171'
                return <span style={{ fontSize: 11, fontWeight: 800, color: c, marginLeft: 8 }}>{totalPnl >= 0 ? '+' : ''}{formatMoney(totalPnl, true)}</span>
              })()}
            </div>
            {positions.length > 0 && (
              <button type="button" disabled={pendingAction != null}
                onClick={() => {
                  if (!positions.length) { showToast('No positions to close', 'err'); return }
                  void runAction('close-all', () => closeAllPositions({ confirm: true }))
                }}
                style={{
                  padding: '3px 10px', borderRadius: 4,
                  border: '1px solid rgba(248,113,113,0.35)',
                  background: 'rgba(248,113,113,0.10)',
                  color: '#f87171', fontSize: 9, fontWeight: 700,
                  cursor: pendingAction ? 'not-allowed' : 'pointer',
                  textTransform: 'uppercase', letterSpacing: '0.3px',
                  fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
                  opacity: pendingAction ? 0.5 : 1,
                }}>⚡ Flatten All</button>
            )}
          </div>
          <div style={{ overflowY: 'auto', overflowX: 'auto', flex: 1, minHeight: 0 }}>
            <table style={{ width: '100%', borderCollapse: 'collapse', minWidth: 1000 }}>
              <thead>
                <tr>
                  {['Trade#','Contract','Side','Qty','Entry','Limit','Δ Target','Bid','Ask','P/L %','P/L $','Brk','Actions'].map(h => (
                    <th key={h} style={{
                      padding: '8px 8px', fontSize: 10, color: '#64748b', fontWeight: 700,
                      textTransform: 'uppercase', letterSpacing: '1px', textAlign: 'left',
                      borderBottom: '1px solid #1e293b', background: 'rgba(0,0,0,0.15)',
                      fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace", whiteSpace: 'nowrap',
                      ...(h === 'Actions' ? { minWidth: 150, width: 150 } : {}),
                      ...(h === 'Brk' ? { width: 36 } : {}),
                      ...(h === 'Side' ? { width: 50 } : {}),
                      ...(h === 'Qty' ? { width: 50 } : {}),
                    }}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {!positions.length ? (
                  <tr><td colSpan={13} style={{ padding: '16px 8px', color: '#334155', textAlign: 'center', fontSize: 11, fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace" }}>No open positions</td></tr>
                ) : positions.map((position) => {
                  const _td: React.CSSProperties = { padding: '8px 8px', fontSize: 12, fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace", color: '#e2e8f0', borderBottom: '1px solid rgba(255,255,255,0.04)', whiteSpace: 'nowrap' }
                  const pnlColor = position.pnlTotal >= 0 ? '#4ade80' : '#f87171'
                  const pctColor = position.pnlPercent != null ? (position.pnlPercent >= 0 ? '#4ade80' : '#f87171') : '#94a3b8'
                  const workingLimit = position.exitOrderPrice ?? (position.hasWorkingExitOrder ? 0 : null)
                  const hasInvariantError = !position.invariantsPassed

                  // P/L progress toward target
                  const pnlPct = position.pnlPercent ?? 0
                  const targetPct = position.targetPercent != null ? position.targetPercent * 100 : 0
                  const progressPct = targetPct > 0 ? Math.min(100, Math.max(0, (pnlPct / targetPct) * 100)) : 0
                  // Deviation reason badge
                  const deviationReason = position.exitOrderDeviationReason
                  return (
                    <tr key={`${position.conId || position.contract}-${position.tradeId || position.quantity}`} style={{ borderLeft: `3px solid ${hasInvariantError ? 'rgba(251,191,36,0.7)' : pnlColor === '#4ade80' ? 'rgba(74,222,128,0.5)' : 'rgba(248,113,113,0.5)'}` }}>
                      <td style={_td}>{renderTradeChip(position.tradeId, position.sessionTradeNum)}</td>
                      <td style={{ ..._td, color: '#7dd3fc', fontWeight: 600 }}>
                        <span style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                          {position.contract}
                          {position.status === 'CLOSING' && <span style={{ marginLeft: 4, fontSize: 8, color: '#fbbf24', background: 'rgba(251,191,36,0.12)', border: '1px solid rgba(251,191,36,0.3)', borderRadius: 3, padding: '0 4px', fontWeight: 700 }}>CLOSING</span>}
                          {position.strike != null && position.strike > 0 && position.optionRight && String(position.optionRight).toUpperCase().charAt(0) !== '' && (
                            <button
                              type="button"
                              onClick={() => setChartTarget({
                                symbol: position.underlying,
                                strike: position.strike!,
                                right: (String(position.optionRight).toUpperCase().charAt(0) === 'C' ? 'C' : 'P') as 'C' | 'P',
                                bid: position.bid || null,
                                ask: position.ask || null,
                              })}
                              title={`Open option chart for ${position.contract}`}
                              style={{ background: 'none', border: 'none', cursor: 'pointer', color: '#38bdf8', padding: '0 2px', fontSize: 11, opacity: 0.8, lineHeight: 1, flexShrink: 0 }}
                            >👁</button>
                          )}
                        </span>
                      </td>
                      <td style={{ ..._td, color: position.status === 'POLICY_VIOLATION' ? '#f87171' : '#4ade80', fontWeight: 700 }}>
                        {position.status === 'POLICY_VIOLATION' ? '⚠️ LONG' : position.side}
                      </td>
                      <td style={{ ..._td, color: '#4ade80', fontWeight: 700 }}>
                        ×{position.quantityAbs}
                        {(() => {
                          const { profitLocked, totalFilled, buyOrderQty } = position
                          const sellOrders = orders.filter(o =>
                            o.action === 'SELL' &&
                            (o.conId === position.conId || (o.tradeId && o.tradeId === position.tradeId))
                          )
                          const sellQty = sellOrders.reduce((sum, o) => sum + o.qty, 0)
                          const hasBuy = buyOrderQty > 0
                          const isUserManaged = position.managementPolicy === 'user_managed' || position.managementPolicy === 'unresolved'
                          const badges: React.ReactElement[] = []
                          if (profitLocked > 0) {
                            badges.push(<span key="locked" style={{ color: '#4ade80', fontSize: 11 }} title={`${profitLocked} contracts sold at profit`}> 🔒{profitLocked}</span>)
                          }
                          if (sellQty > 0 && sellQty >= position.quantityAbs) {
                            badges.push(<span key="shield" style={{ color: '#4ade80', fontSize: 11 }} title={`All ${position.quantityAbs} covered by sell orders`}> 🛡{sellQty}</span>)
                          } else if (sellQty > 0) {
                            badges.push(<span key="sell" style={{ color: '#f59e0b', fontSize: 9, fontWeight: 600 }} title={`${sellQty} covered, ${position.quantityAbs - sellQty} unprotected`}> ⚡{sellQty}/{position.quantityAbs}</span>)
                          } else if (!hasBuy && position.quantityAbs > 0 && !isUserManaged) {
                            // Only warn about missing protection for SYSTEM_MANAGED trades.
                            // USER_MANAGED / UNRESOLVED positions don't get auto-protection
                            // by design — showing ⚠️ for them is a false alarm.
                            badges.push(<span key="warn" style={{ color: '#f59e0b', fontSize: 9, fontWeight: 600 }} title="No sell order — system will place protection"> ⚠️</span>)
                          } else if (!hasBuy && position.quantityAbs > 0 && isUserManaged) {
                            badges.push(<span key="manual" style={{ color: '#94a3b8', fontSize: 9 }} title="Manual trade — you manage the exit"> 👤</span>)
                          }
                          if (hasBuy) {
                            badges.push(<span key="buy" style={{ color: '#7dd3fc', fontSize: 9, fontWeight: 600 }} title={`Filling: ${totalFilled || position.quantityAbs} of ${buyOrderQty} ordered`}> 📦{totalFilled || position.quantityAbs}/{buyOrderQty}</span>)
                          }
                          return badges.length > 0 ? <>{badges}</> : null
                        })()}
                      </td>
                      <td style={{ ..._td, color: '#94a3b8' }}>{formatPrice(position.entryPrice)}</td>
                      <td style={{ ..._td, color: '#fbbf24', fontWeight: 700 }}>
                        {workingLimit && workingLimit > 0 ? formatPrice(workingLimit) : position.hasWorkingExitOrder ? 'MKT' : '—'}
                        {deviationReason && deviationReason !== 'MISSING_EXIT_ORDER' && (
                          <span style={{ marginLeft: 3, fontSize: 8, color: deviationReason === 'LOSS_PROTECTION' ? '#f87171' : '#fbbf24' }}
                            title={deviationReason === 'LOSS_PROTECTION' ? 'Exit order moved down by loss protection' : deviationReason === 'MANUAL_OVERRIDE' ? 'Manually modified' : deviationReason}>
                            {deviationReason === 'LOSS_PROTECTION' ? '🛑' : '✏️'}
                          </span>
                        )}
                      </td>
                      <td style={{ ..._td, color: '#c9a84c' }}>
                        {workingLimit && workingLimit > 0 && position.entryPrice > 0
                          ? (() => {
                              const pct = ((workingLimit - position.entryPrice) / position.entryPrice * 100)
                              const c = pct >= 0 ? '#4ade80' : '#f87171'
                              return <span style={{ color: c, fontWeight: 700 }}>{pct >= 0 ? '+' : ''}{pct.toFixed(1)}%</span>
                            })()
                          : position.targetPrice && position.entryPrice > 0
                            ? (() => {
                                const pct = ((position.targetPrice - position.entryPrice) / position.entryPrice * 100)
                                return <span style={{ color: '#4ade80', fontWeight: 700 }}>+{pct.toFixed(1)}%</span>
                              })()
                            : <span style={{ color: '#334155' }}>—</span>}
                      </td>
                      <td style={{ ..._td, color: '#86efac' }}>{formatPrice(position.bid)}</td>
                      <td style={{ ..._td, color: '#fca5a5' }}>{formatPrice(position.ask)}</td>
                      <td style={{ ..._td, color: pctColor, fontWeight: 700 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                          <span>{position.pnlPercent != null ? `${position.pnlPercent >= 0 ? '+' : ''}${position.pnlPercent.toFixed(1)}%` : '—'}</span>
                          {targetPct > 0 && (
                            <div style={{ width: 36, height: 4, background: 'rgba(255,255,255,0.06)', borderRadius: 2, overflow: 'hidden' }} title={`${pnlPct.toFixed(1)}% of ${targetPct.toFixed(0)}% target`}>
                              <div style={{ width: `${progressPct}%`, height: '100%', background: pnlPct >= 0 ? '#4ade80' : '#f87171', borderRadius: 2, transition: 'width 0.3s' }} />
                            </div>
                          )}
                        </div>
                      </td>
                      <td style={{ ..._td, color: pnlColor, fontWeight: 700 }}>
                        {formatMoney(position.pnlTotal, true)}
                      </td>
                      <td style={{ ..._td, color: '#c9a84c', fontWeight: 700, fontSize: 9, letterSpacing: '0.3px' }}>
                        {brokerBadge(position.broker)}
                      </td>

                      <td style={{ ..._td, textAlign: 'center' }}>
                        <div style={{ display: 'flex', gap: 6, justifyContent: 'center' }}>
                          <button type="button"
                            disabled={pendingAction != null || !position.canLimitExit}
                            onClick={() => {
                              setLimitPosition(position)
                              // Default to the existing working sell limit (user's current target)
                              // so they can adjust UP from their target — not DOWN from market.
                              // Falls back to market price only if no sell order exists.
                              const existingLimit = position.exitOrderPrice || position.targetPrice || 0
                              const defaultPrice = existingLimit > 0
                                ? existingLimit
                                : (position.markPrice || position.currentPrice || position.ask || position.bid || position.entryPrice)
                              setLimitPrice(defaultPrice.toFixed(2))
                            }}
                            title={position.status === 'POLICY_VIOLATION' ? (position.policyViolation || 'Policy violation') : (!position.canLimitExit ? 'Limit exit not available' : 'Place limit sell')}
                            style={{
                              padding: '4px 8px', borderRadius: 5,
                              border: '1px solid rgba(125,211,252,0.35)',
                              background: 'rgba(125,211,252,0.10)',
                              color: (pendingAction || !position.canLimitExit) ? '#475569' : '#7dd3fc',
                              fontSize: 10, fontWeight: 700,
                              fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
                              cursor: (pendingAction || !position.canLimitExit) ? 'not-allowed' : 'pointer',
                              textTransform: 'uppercase', letterSpacing: '0.3px',
                            }}>{position.status === 'POLICY_VIOLATION' ? 'LOCKED' : 'LIMIT'}</button>
                          <button type="button"
                            disabled={pendingAction != null || !position.canMarketExit}
                            onClick={() => void runAction('emergency', () => {
                              if (position.broker && position.broker !== 'ibkr') {
                                return emergencySellAction({
                                  broker: position.broker, con_id: position.positionId as any,
                                  symbol: position.underlying, underlying: position.underlying,
                                  strike: position.strike ?? undefined, right: position.optionRight || undefined,
                                  option_right: position.optionRight || undefined, quantity: position.quantity,
                                  expiry: position.expiry || '',
                                })
                              }
                              return emergencySell({ trade_id: position.tradeId || null, con_id: position.conId || null, confirm: true })
                            }, position.conId || null)}
                            style={{
                              padding: '4px 8px', borderRadius: 5,
                              border: '1px solid rgba(248,113,113,0.35)',
                              background: 'rgba(248,113,113,0.10)',
                              color: (pendingAction || !position.canMarketExit) ? '#475569' : '#f87171',
                              fontSize: 10, fontWeight: 700,
                              fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
                              cursor: (pendingAction || !position.canMarketExit) ? 'not-allowed' : 'pointer',
                              textTransform: 'uppercase', letterSpacing: '0.3px',
                            }}>{position.status === 'POLICY_VIOLATION' ? 'REVIEW' : 'SELL'}</button>
                        </div>
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>
        </div>

      </div>

      {/* ═══ SESSION INTELLIGENCE PANEL ═══ */}
      <div style={{
        display: 'grid',
        gridTemplateColumns: 'repeat(3, 1fr)',
        gap: 14,
        maxWidth: 1400,
        margin: '0 auto 20px',
      }}>

        {/* ── Position Scoreboard — the real P/L picture ── */}
        <div style={{
          background: 'linear-gradient(180deg, #0d1525 0%, #0b1120 100%)',
          border: '1px solid rgba(125,211,252,0.15)', borderRadius: 12, padding: '14px 18px',
          boxShadow: '0 0 20px rgba(125,211,252,0.03)',
        }}>
          <div style={{ fontSize: 10, fontWeight: 800, color: '#7dd3fc', letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 12 }}>Position Scoreboard</div>
          {(() => {
            const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
            if (!positions.length) {
              return <div style={{ color: '#334155', fontSize: 10, textAlign: 'center', padding: '24px 0' }}>No open positions</div>
            }
            const totalExposure = positions.reduce((s, p) => s + (p.entryPrice * p.quantityAbs * p.multiplier), 0)
            const unrealizedPnl = positions.reduce((s, p) => s + p.pnlTotal, 0)
            // Max profit if all sell limits fill
            const maxProfitIfFilled = positions.reduce((s, p) => {
              const exitPrice = p.exitOrderPrice ?? p.targetPrice ?? 0
              if (exitPrice > 0 && p.entryPrice > 0) {
                return s + (exitPrice - p.entryPrice) * p.quantityAbs * p.multiplier
              }
              return s
            }, 0)
            // Worst case — if all positions go to zero (premium loss)
            const maxRisk = positions.reduce((s, p) => s + (p.entryPrice * p.quantityAbs * p.multiplier), 0)
            // Protection coverage
            const protectedPositions = positions.filter(p => {
              const sellOrders = orders.filter(o => o.action === 'SELL' && (o.conId === p.conId || (o.tradeId && o.tradeId === p.tradeId)))
              return sellOrders.reduce((sum, o) => sum + o.qty, 0) >= p.quantityAbs
            }).length
            const coveragePct = Math.round((protectedPositions / positions.length) * 100)
            // Reward/Risk ratio
            const rrRatio = maxRisk > 0 ? maxProfitIfFilled / maxRisk : 0
            return (
              <>
                {/* Big P/L display */}
                <div style={{ textAlign: 'center', marginBottom: 14, padding: '10px 0', background: unrealizedPnl >= 0 ? 'rgba(74,222,128,0.04)' : 'rgba(248,113,113,0.04)', border: `1px solid ${unrealizedPnl >= 0 ? 'rgba(74,222,128,0.15)' : 'rgba(248,113,113,0.15)'}`, borderRadius: 8 }}>
                  <div style={{ fontSize: 8, color: '#64748b', textTransform: 'uppercase', letterSpacing: '1px', marginBottom: 2 }}>Unrealized P/L</div>
                  <div style={{ fontSize: 22, fontWeight: 900, color: unrealizedPnl >= 0 ? '#4ade80' : '#f87171', fontFamily: MONO }}>
                    {unrealizedPnl >= 0 ? '+' : ''}{formatMoney(unrealizedPnl, true)}
                  </div>
                  <div style={{ fontSize: 9, color: '#475569', marginTop: 2 }}>on ${totalExposure.toLocaleString('en-US', { maximumFractionDigits: 0 })} exposure</div>
                </div>
                {/* Max Profit vs Max Risk */}
                <div style={{ display: 'flex', gap: 6, marginBottom: 10 }}>
                  <div style={{ flex: 1, background: 'rgba(74,222,128,0.05)', border: '1px solid rgba(74,222,128,0.12)', borderRadius: 6, padding: '8px 6px', textAlign: 'center' }}>
                    <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase', letterSpacing: '0.5px' }}>If Targets Fill</div>
                    <div style={{ fontSize: 13, fontWeight: 800, color: '#4ade80', fontFamily: MONO, marginTop: 2 }}>+${maxProfitIfFilled.toFixed(0)}</div>
                  </div>
                  <div style={{ flex: 1, background: 'rgba(248,113,113,0.05)', border: '1px solid rgba(248,113,113,0.12)', borderRadius: 6, padding: '8px 6px', textAlign: 'center' }}>
                    <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase', letterSpacing: '0.5px' }}>Max Risk</div>
                    <div style={{ fontSize: 13, fontWeight: 800, color: '#f87171', fontFamily: MONO, marginTop: 2 }}>-${maxRisk.toFixed(0)}</div>
                  </div>
                  <div style={{ flex: 1, background: 'rgba(201,168,76,0.05)', border: '1px solid rgba(201,168,76,0.12)', borderRadius: 6, padding: '8px 6px', textAlign: 'center' }}>
                    <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase', letterSpacing: '0.5px' }}>R:R Ratio</div>
                    <div style={{ fontSize: 13, fontWeight: 800, color: rrRatio >= 0.05 ? '#c9a84c' : '#f87171', fontFamily: MONO, marginTop: 2 }}>{rrRatio > 0 ? rrRatio.toFixed(2) : '—'}</div>
                  </div>
                </div>
                {/* Protection bar */}
                <div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
                    <span style={{ fontSize: 8, color: '#64748b' }}>Sell Coverage</span>
                    <span style={{ fontSize: 9, fontWeight: 700, color: coveragePct >= 100 ? '#4ade80' : coveragePct >= 50 ? '#fbbf24' : '#f87171' }}>{protectedPositions}/{positions.length} ({coveragePct}%)</span>
                  </div>
                  <div style={{ height: 5, background: 'rgba(255,255,255,0.06)', borderRadius: 3, overflow: 'hidden' }}>
                    <div style={{ width: `${coveragePct}%`, height: '100%', background: coveragePct >= 100 ? '#4ade80' : coveragePct >= 50 ? '#fbbf24' : '#f87171', borderRadius: 3, transition: 'width 0.5s' }} />
                  </div>
                </div>
              </>
            )
          })()}
        </div>

        {/* ── Target Distance — how close to filling ── */}
        <div style={{
          background: 'linear-gradient(180deg, #0d1525 0%, #0b1120 100%)',
          border: '1px solid rgba(201,168,76,0.15)', borderRadius: 12, padding: '14px 18px',
          boxShadow: '0 0 20px rgba(201,168,76,0.03)',
        }}>
          <div style={{ fontSize: 10, fontWeight: 800, color: '#c9a84c', letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 12 }}>Target Distance</div>
          {(() => {
            const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
            if (!positions.length) {
              return <div style={{ color: '#334155', fontSize: 10, textAlign: 'center', padding: '24px 0' }}>No positions to track</div>
            }
            return positions.map((p, i) => {
              const exitPrice = p.exitOrderPrice ?? p.targetPrice ?? 0
              const currentMark = p.markPrice || p.currentPrice || p.bid || 0
              if (exitPrice <= 0 || currentMark <= 0 || p.entryPrice <= 0) {
                return (
                  <div key={i} style={{ padding: '6px 0', borderBottom: '1px solid rgba(255,255,255,0.03)', display: 'flex', alignItems: 'center', gap: 8 }}>
                    <span style={{ fontSize: 10, color: '#7dd3fc', fontWeight: 600, minWidth: 90 }}>{p.contract.split(' ').slice(-1)[0] || p.contract}</span>
                    <span style={{ fontSize: 9, color: '#475569' }}>No target set</span>
                  </div>
                )
              }
              // How far is current price from target? (as % of the distance from entry to target)
              const totalDistance = exitPrice - p.entryPrice
              const currentProgress = currentMark - p.entryPrice
              const progressPct = totalDistance > 0 ? Math.min(100, Math.max(-50, (currentProgress / totalDistance) * 100)) : 0
              const distanceToTarget = exitPrice - currentMark
              const distancePct = p.entryPrice > 0 ? (distanceToTarget / p.entryPrice * 100) : 0
              const isClose = distancePct < 1 && distancePct >= 0
              const profitIfFills = (exitPrice - p.entryPrice) * p.quantityAbs * p.multiplier
              return (
                <div key={i} style={{ padding: '8px 0', borderBottom: '1px solid rgba(255,255,255,0.03)' }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
                    <span style={{ fontSize: 10, color: '#7dd3fc', fontWeight: 600 }}>{p.contract.split(' ').slice(-1)[0] || p.contract}</span>
                    <span style={{ fontSize: 10, fontWeight: 700, color: isClose ? '#fbbf24' : distancePct <= 0 ? '#4ade80' : '#94a3b8', fontFamily: MONO }}>
                      {distancePct <= 0 ? '🎯 AT TARGET' : isClose ? `🔥 $${distanceToTarget.toFixed(2)} away` : `$${distanceToTarget.toFixed(2)} to go`}
                    </span>
                  </div>
                  {/* Progress bar: entry → target */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <span style={{ fontSize: 7, color: '#475569', minWidth: 32 }}>${p.entryPrice.toFixed(2)}</span>
                    <div style={{ flex: 1, height: 6, background: 'rgba(255,255,255,0.06)', borderRadius: 3, overflow: 'hidden', position: 'relative' }}>
                      <div style={{
                        width: `${Math.max(0, Math.min(100, progressPct))}%`, height: '100%',
                        background: progressPct >= 90 ? '#4ade80' : progressPct >= 50 ? '#fbbf24' : progressPct >= 0 ? '#7dd3fc' : '#f87171',
                        borderRadius: 3, transition: 'width 0.3s',
                      }} />
                    </div>
                    <span style={{ fontSize: 7, color: '#4ade80', minWidth: 32, textAlign: 'right' }}>${exitPrice.toFixed(2)}</span>
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', marginTop: 3 }}>
                    <span style={{ fontSize: 8, color: '#475569' }}>Now: ${currentMark.toFixed(2)}</span>
                    <span style={{ fontSize: 8, color: '#4ade80', fontWeight: 700 }}>+${profitIfFills.toFixed(0)} if fills</span>
                  </div>
                </div>
              )
            })
          })()}
        </div>

        {/* ── Time & Urgency ── */}
        <div style={{
          background: 'linear-gradient(180deg, #0d1525 0%, #0b1120 100%)',
          border: '1px solid rgba(74,222,128,0.15)', borderRadius: 12, padding: '14px 18px',
          boxShadow: '0 0 20px rgba(74,222,128,0.03)',
        }}>
          <div style={{ fontSize: 10, fontWeight: 800, color: '#4ade80', letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 12 }}>Session Pulse</div>
          {(() => {
            const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
            const now = new Date()
            const marketClose = new Date(now); marketClose.setHours(16, 0, 0, 0)
            const marketOpen = new Date(now); marketOpen.setHours(9, 30, 0, 0)
            const msToClose = marketClose.getTime() - now.getTime()
            const minutesToClose = Math.max(0, Math.floor(msToClose / 60000))
            const hoursToClose = Math.floor(minutesToClose / 60)
            const minsRemaining = minutesToClose % 60
            const isMarketHours = now >= marketOpen && now < marketClose
            const urgency = minutesToClose <= 15 ? 'critical' : minutesToClose <= 30 ? 'high' : minutesToClose <= 60 ? 'medium' : 'low'
            const urgencyColor = urgency === 'critical' ? '#f87171' : urgency === 'high' ? '#fbbf24' : urgency === 'medium' ? '#c9a84c' : '#4ade80'

            const fills = snapshot?.data.recent_fills || []
            const events = snapshot?.data.recent_events || []
            const totalQty = positions.reduce((s, p) => s + p.quantityAbs, 0)
            const avgHold = positions.length > 0
              ? positions.reduce((s, p) => s + (p.elapsedSeconds || 0), 0) / positions.length : 0

            return (
              <>
                {/* Market clock */}
                <div style={{ textAlign: 'center', marginBottom: 14, padding: '10px 0', background: `${urgencyColor}06`, border: `1px solid ${urgencyColor}20`, borderRadius: 8 }}>
                  <div style={{ fontSize: 8, color: '#64748b', textTransform: 'uppercase', letterSpacing: '1px', marginBottom: 3 }}>
                    {isMarketHours ? '0DTE Time Remaining' : 'Market Closed'}
                  </div>
                  {isMarketHours ? (
                    <div style={{ fontSize: 22, fontWeight: 900, color: urgencyColor, fontFamily: MONO }}>
                      {hoursToClose}h {minsRemaining}m
                    </div>
                  ) : (
                    <div style={{ fontSize: 16, fontWeight: 700, color: '#475569', fontFamily: MONO }}>—:—</div>
                  )}
                  {isMarketHours && urgency === 'critical' && (
                    <div style={{ fontSize: 8, color: '#f87171', fontWeight: 700, marginTop: 3, animation: 'pulse 1.5s infinite' }}>⚠ CLOSE POSITIONS — EXPIRY IMMINENT</div>
                  )}
                </div>

                {/* Quick stats */}
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6, marginBottom: 10 }}>
                  <div style={{ background: 'rgba(255,255,255,0.02)', borderRadius: 6, padding: '8px', textAlign: 'center' }}>
                    <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase' }}>Contracts</div>
                    <div style={{ fontSize: 14, fontWeight: 800, color: '#e2e8f0', fontFamily: MONO }}>×{totalQty}</div>
                  </div>
                  <div style={{ background: 'rgba(255,255,255,0.02)', borderRadius: 6, padding: '8px', textAlign: 'center' }}>
                    <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase' }}>Avg Hold</div>
                    <div style={{ fontSize: 14, fontWeight: 800, color: '#7dd3fc', fontFamily: MONO }}>
                      {avgHold >= 60 ? `${Math.floor(avgHold / 60)}m` : `${Math.floor(avgHold)}s`}
                    </div>
                  </div>
                  <div style={{ background: 'rgba(255,255,255,0.02)', borderRadius: 6, padding: '8px', textAlign: 'center' }}>
                    <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase' }}>Fills</div>
                    <div style={{ fontSize: 14, fontWeight: 800, color: '#4ade80', fontFamily: MONO }}>{fills.length}</div>
                  </div>
                  <div style={{ background: 'rgba(255,255,255,0.02)', borderRadius: 6, padding: '8px', textAlign: 'center' }}>
                    <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase' }}>Events</div>
                    <div style={{ fontSize: 14, fontWeight: 800, color: '#c9a84c', fontFamily: MONO }}>{events.length}</div>
                  </div>
                </div>

                {/* Recent fills mini-feed */}
                <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 6 }}>Recent Fills</div>
                {fills.length === 0 ? (
                  <div style={{ color: '#334155', fontSize: 9, textAlign: 'center', padding: '8px 0' }}>No fills yet</div>
                ) : fills.slice(-5).reverse().map((f, i) => (
                  <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '3px 0', borderBottom: '1px solid rgba(255,255,255,0.02)' }}>
                    <span style={{ width: 4, height: 4, borderRadius: '50%', background: (f.side === 'BUY' || f.side === 'BOT') ? '#4ade80' : '#f87171', flexShrink: 0 }} />
                    <span style={{ fontSize: 9, color: (f.side === 'BUY' || f.side === 'BOT') ? '#4ade80' : '#f87171', fontWeight: 700, minWidth: 24 }}>{f.side}</span>
                    <span style={{ fontSize: 9, color: '#94a3b8', flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{f.symbol} x{f.qty}</span>
                    <span style={{ fontSize: 9, color: '#e2e8f0', fontWeight: 700, fontFamily: MONO }}>${Number(f.price || 0).toFixed(2)}</span>
                  </div>
                ))}
              </>
            )
          })()}
        </div>
      </div>

      <div className="positions-footer">
        <span>Intellect Finance Lab — 0DTE Options Engine — direct runtime order stream</span>
        <span>{socketState === 'connected' ? 'FastAPI WS + RuntimeStore' : 'Reconnecting'}</span>
      </div>

      {toast ? <div className={`positions-toast ${toast.tone === 'ok' ? 'ok' : 'err'}`}>{toast.message}</div> : null}

      {dialog ? (
        <div className="positions-overlay">
          <div className={`positions-dialog ${dialog.kind === 'cancel-order' || dialog.kind === 'cancel-all' ? 'warning' : 'danger'}`}
            tabIndex={-1}
            ref={(el) => el?.focus()}
            onKeyDown={(e) => {
              if (e.key === 'Enter') { e.preventDefault(); void confirmDialog() }
              if (e.key === 'Escape') { e.preventDefault(); setDialog(null) }
            }}
          >
            <h3>
              {dialog.kind === 'emergency' ? 'Market Sell to Close' : null}
              {dialog.kind === 'cancel-order' ? 'Cancel Order' : null}
              {dialog.kind === 'close-all' ? 'Close All Positions' : null}
              {dialog.kind === 'cancel-all' ? 'Cancel All Orders' : null}
            </h3>
            <p>
              {dialog.kind === 'emergency' ? `Market ${dialog.position.exitAction.toLowerCase()} ${dialog.position.contract} x${dialog.position.quantityAbs} immediately?` : null}
              {dialog.kind === 'cancel-order' ? (() => {
                const groupCount: number = (dialog.order as any)._groupCount ?? 1
                if (groupCount > 1) {
                  return `Cancel all ${groupCount} SELL orders for ${dialog.order.symbol} (total x${dialog.order.qty})?`
                }
                return `Cancel ${dialog.order.action} ${dialog.order.symbol} x${dialog.order.qty} @ ${formatPrice(dialog.order.limitPrice)}?`
              })() : null}
              {dialog.kind === 'close-all' ? `Market close all ${dialog.count} open position(s) immediately. This cannot be undone.` : null}
              {dialog.kind === 'cancel-all' ? `Cancel all ${dialog.count} pending order(s)?` : null}
            </p>
            {isLiveReal ? (
              <div style={{ margin: '8px 0', padding: '5px 10px', background: '#2a0a0a', border: '1px solid #7f1d1d', borderRadius: 6, textAlign: 'center' }}>
                <span style={{ color: '#fca5a5', fontSize: 10, fontWeight: 700 }}>⚠ LIVE ACCOUNT — REAL MONEY</span>
              </div>
            ) : null}
            <div className="positions-dialog-actions">
              <button type="button" className="btn-dialog cancel" onClick={() => setDialog(null)} disabled={pendingAction != null}>Cancel</button>
              <button type="button" className="btn-dialog confirm" onClick={() => void confirmDialog()} disabled={pendingAction != null}>
                {pendingAction != null ? 'Working...' : dialog.kind === 'emergency'
                  ? 'CLOSE NOW'
                  : dialog.kind === 'cancel-order'
                    ? 'CANCEL ORDER'
                    : dialog.kind === 'close-all'
                      ? 'CLOSE ALL NOW'
                      : 'CANCEL ALL'}
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {limitPosition ? (() => {
        // Use live position data so bid/ask buttons reflect real-time prices
        const livePos = positions.find(p => p.conId === limitPosition.conId)
        const pos = livePos ?? limitPosition
        return (
        <div className="positions-overlay">
          <form className="positions-dialog info" onSubmit={(e) => { e.preventDefault(); void submitLimitSell() }} onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); setLimitPosition(null) } }}>
            <h3>Limit Sell Order</h3>
            <p>Place a limit sell order for {pos.contract} x{pos.quantityAbs}</p>
            {/* Bid / Mid / Ask Quick-Set */}
            {(pos.bid > 0 || pos.ask > 0) && (
              <div style={{ display: 'flex', gap: 4, marginBottom: 8 }}>
                {pos.bid > 0 && (
                  <button type="button" onClick={() => setLimitPrice(pos.bid.toFixed(2))}
                    style={{ flex: 1, padding: '6px 0', borderRadius: 6, border: '1px solid rgba(134,239,172,0.3)', background: 'rgba(134,239,172,0.06)', color: '#86efac', fontSize: 11, fontWeight: 700, cursor: 'pointer' }}>
                    BID {pos.bid.toFixed(2)}
                  </button>
                )}
                {pos.bid > 0 && pos.ask > 0 && (
                  <button type="button" onClick={() => setLimitPrice(((pos.bid + pos.ask) / 2).toFixed(2))}
                    style={{ flex: 1, padding: '6px 0', borderRadius: 6, border: '1px solid rgba(148,163,184,0.3)', background: 'rgba(148,163,184,0.06)', color: '#94a3b8', fontSize: 11, fontWeight: 700, cursor: 'pointer' }}>
                    MID {((pos.bid + pos.ask) / 2).toFixed(2)}
                  </button>
                )}
                {pos.ask > 0 && (
                  <button type="button" onClick={() => setLimitPrice(pos.ask.toFixed(2))}
                    style={{ flex: 1, padding: '6px 0', borderRadius: 6, border: '1px solid rgba(252,165,165,0.3)', background: 'rgba(252,165,165,0.06)', color: '#fca5a5', fontSize: 11, fontWeight: 700, cursor: 'pointer' }}>
                    ASK {pos.ask.toFixed(2)}
                  </button>
                )}
              </div>
            )}
            <label className="positions-input-label" htmlFor="positions-limit-input">Limit Price</label>
            <input
              id="positions-limit-input"
              className="positions-input"
              type="number"
              min="0.01"
              step="any"
              value={limitPrice}
              onChange={(event) => setLimitPrice(event.target.value)}
              autoFocus
            />
            <div className="positions-dialog-hint">
              Entry: {formatPrice(pos.entryPrice)} · Bid: {formatPrice(pos.bid)} · Ask: {formatPrice(pos.ask)}
            </div>
            <div className="positions-dialog-actions">
              <button type="button" className="btn-dialog cancel" onClick={() => setLimitPosition(null)} disabled={pendingAction != null}>Cancel</button>
              <button type="submit" className="btn-dialog info" disabled={pendingAction != null}>
                {pendingAction === 'limit' ? 'Placing...' : 'Place Order'}
              </button>
            </div>
          </form>
        </div>
        )
      })() : null}

      {/* ═══ MODIFY ORDER DIALOG ═══ */}
      {modifyDialog && (() => {
        // Use live order data (updates via WS) so bid/ask buttons reflect real-time prices
        const liveOrder = orders.find(ord => ord.orderId === modifyDialog.order.orderId)
        const o = liveOrder ?? modifyDialog.order
        const currentPrice = o.limitPrice || 0
        const currentQty = o.qty || 1
        const newPrice = parseFloat(modifyDialog.price) || 0
        const newQty = parseInt(modifyDialog.quantity) || 1
        const multiplier = getMultiplier(o.symbol || '')
        const totalCost = newPrice * newQty * multiplier
        const priceChanged = Math.abs(newPrice - currentPrice) > 0.001
        const qtyChanged = newQty !== currentQty
        const isBuy = o.action === 'BUY'
        const actionColor = isBuy ? '#4ade80' : '#f87171'
        const step = newPrice >= 20 ? 0.25 : newPrice >= 5 ? 0.10 : 0.05
        const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
        return (
          <div
            style={{
              position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.82)',
              display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 10000,
              backdropFilter: 'blur(4px)',
            }}
            onMouseDown={(e) => { if (e.target === e.currentTarget) setModifyDialog(null) }}
          >
            <form
              onSubmit={(e) => { e.preventDefault(); doModifyOrder() }}
              style={{
                width: 420,
                background: 'linear-gradient(180deg, #0d1a2e 0%, #080f1c 100%)',
                border: '1px solid rgba(201,168,76,0.35)',
                borderRadius: 14, overflow: 'hidden', fontFamily: MONO,
                boxShadow: '0 24px 60px rgba(0,0,0,0.6)',
              }}
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => e.stopPropagation()}
              onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); setModifyDialog(null) } }}
            >
              {/* Header */}
              <div style={{
                padding: '14px 20px 12px', borderBottom: '1px solid rgba(201,168,76,0.15)',
                background: 'rgba(201,168,76,0.04)',
                display: 'flex', alignItems: 'center', justifyContent: 'space-between',
              }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <span style={{ fontSize: 12, fontWeight: 900, color: '#c9a84c', letterSpacing: '1.5px', textTransform: 'uppercase' }}>✏ Modify Order</span>
                  {qtyChanged && (
                    <span style={{ fontSize: 9, fontWeight: 700, color: '#fbbf24', background: 'rgba(251,191,36,0.12)', border: '1px solid rgba(251,191,36,0.3)', borderRadius: 4, padding: '2px 6px' }}>
                      ⚡ CANCEL + REPLACE
                    </span>
                  )}
                </div>
                <button type="button" onClick={() => setModifyDialog(null)} style={{
                  background: 'rgba(255,255,255,0.05)', border: '1px solid rgba(255,255,255,0.1)',
                  borderRadius: 6, color: '#64748b', cursor: 'pointer',
                  width: 28, height: 28, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 16, fontWeight: 700,
                }}>✕</button>
              </div>

              <div style={{ padding: '16px 20px' }}>
                {/* Order Info Card */}
                <div style={{
                  background: `${actionColor}08`, border: `1px solid ${actionColor}22`,
                  borderRadius: 8, padding: '12px 14px', marginBottom: 14,
                  display: 'flex', alignItems: 'center', justifyContent: 'space-between',
                }}>
                  <div>
                    <div style={{ fontSize: 14, fontWeight: 800, color: actionColor }}>{o.action} {o.symbol}</div>
                    <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>Order #{o.orderId} · {o.orderType}</div>
                  </div>
                  <div style={{ textAlign: 'right' }}>
                    <div style={{ fontSize: 10, color: '#94a3b8' }}>Current</div>
                    <div style={{ fontSize: 18, fontWeight: 900, color: '#c9a84c', fontFamily: MONO }}>${currentPrice > 0 ? currentPrice.toFixed(2) : '—'}</div>
                    <div style={{ fontSize: 10, color: '#64748b' }}>×{currentQty} ct</div>
                  </div>
                </div>

                {/* Bid / Mid / Ask Quick-Set */}
                <div style={{ display: 'flex', gap: 6, marginBottom: 14 }}>
                  {o.bid > 0 && (
                    <button type="button" onClick={() => setModifyDialog({ ...modifyDialog, price: o.bid.toFixed(2) })}
                      style={{ flex: 1, padding: '8px 0', borderRadius: 6, border: '1px solid rgba(134,239,172,0.3)', background: 'rgba(134,239,172,0.06)', color: '#86efac', fontSize: 11, fontWeight: 700, cursor: 'pointer', fontFamily: MONO }}>
                      BID {o.bid.toFixed(2)}
                    </button>
                  )}
                  {o.bid > 0 && o.ask > 0 && (
                    <button type="button" onClick={() => setModifyDialog({ ...modifyDialog, price: ((o.bid + o.ask) / 2).toFixed(2) })}
                      style={{ flex: 1, padding: '8px 0', borderRadius: 6, border: '1px solid rgba(148,163,184,0.3)', background: 'rgba(148,163,184,0.06)', color: '#94a3b8', fontSize: 11, fontWeight: 700, cursor: 'pointer', fontFamily: MONO }}>
                      MID {((o.bid + o.ask) / 2).toFixed(2)}
                    </button>
                  )}
                  {o.ask > 0 && (
                    <button type="button" onClick={() => setModifyDialog({ ...modifyDialog, price: o.ask.toFixed(2) })}
                      style={{ flex: 1, padding: '8px 0', borderRadius: 6, border: '1px solid rgba(252,165,165,0.3)', background: 'rgba(252,165,165,0.06)', color: '#fca5a5', fontSize: 11, fontWeight: 700, cursor: 'pointer', fontFamily: MONO }}>
                      ASK {o.ask.toFixed(2)}
                    </button>
                  )}
                </div>

                {/* Price Input */}
                <div style={{ marginBottom: 14 }}>
                  <div style={{ fontSize: 9, color: '#c9a84c', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 6 }}>
                    Limit Price {priceChanged && <span style={{ color: '#fbbf24' }}>●</span>}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <button type="button"
                      onClick={() => setModifyDialog({ ...modifyDialog, price: Math.max(0.05, newPrice - step).toFixed(2) })}
                      style={{ width: 36, height: 44, borderRadius: 6, border: '1px solid rgba(201,168,76,0.3)', background: 'rgba(201,168,76,0.08)', color: '#c9a84c', fontSize: 20, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>−</button>
                    <input type="text" inputMode="decimal" value={modifyDialog.price}
                      onChange={(e) => setModifyDialog({ ...modifyDialog, price: e.target.value.replace(/[^0-9.]/g, '') })}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') { e.preventDefault(); doModifyOrder() }
                        if (e.key === 'Escape') { e.preventDefault(); setModifyDialog(null) }
                        if (e.key === 'ArrowUp') { e.preventDefault(); setModifyDialog({ ...modifyDialog, price: (newPrice + step).toFixed(2) }) }
                        if (e.key === 'ArrowDown') { e.preventDefault(); setModifyDialog({ ...modifyDialog, price: Math.max(0.05, newPrice - step).toFixed(2) }) }
                      }}
                      onFocus={(e) => e.target.select()} autoFocus
                      style={{ flex: 1, height: 44, textAlign: 'center', background: priceChanged ? 'rgba(201,168,76,0.1)' : 'rgba(201,168,76,0.05)', border: `1px solid ${priceChanged ? 'rgba(201,168,76,0.6)' : 'rgba(201,168,76,0.3)'}`, borderRadius: 6, color: '#e2c87a', fontSize: 20, fontFamily: MONO, fontWeight: 800, outline: 'none', boxSizing: 'border-box' }}
                    />
                    <button type="button"
                      onClick={() => setModifyDialog({ ...modifyDialog, price: (newPrice + step).toFixed(2) })}
                      style={{ width: 36, height: 44, borderRadius: 6, border: '1px solid rgba(201,168,76,0.3)', background: 'rgba(201,168,76,0.08)', color: '#c9a84c', fontSize: 20, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>+</button>
                  </div>
                  <div style={{ fontSize: 8, color: '#475569', marginTop: 4, textAlign: 'center' }}>↑↓ arrow keys · Enter confirm · Esc cancel</div>
                </div>

                {/* Quantity Input */}
                <div style={{ marginBottom: 14 }}>
                  <div style={{ fontSize: 9, color: '#7dd3fc', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 6 }}>
                    Quantity {qtyChanged && <span style={{ color: '#fbbf24', fontSize: 8 }}>● cancel+replace</span>}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <button type="button"
                      onClick={() => setModifyDialog({ ...modifyDialog, quantity: String(Math.max(1, newQty - 1)) })}
                      style={{ width: 36, height: 44, borderRadius: 6, border: '1px solid rgba(125,211,252,0.3)', background: 'rgba(125,211,252,0.08)', color: '#7dd3fc', fontSize: 20, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>−</button>
                    <input type="number" inputMode="numeric" min="1" value={modifyDialog.quantity}
                      onChange={(e) => setModifyDialog({ ...modifyDialog, quantity: String(Math.max(1, parseInt(e.target.value) || 1)) })}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') { e.preventDefault(); doModifyOrder() }
                        if (e.key === 'Escape') { e.preventDefault(); setModifyDialog(null) }
                      }}
                      onFocus={(e) => e.target.select()}
                      style={{ flex: 1, height: 44, textAlign: 'center', background: qtyChanged ? 'rgba(251,191,36,0.1)' : 'rgba(125,211,252,0.05)', border: `1px solid ${qtyChanged ? 'rgba(251,191,36,0.5)' : 'rgba(125,211,252,0.3)'}`, borderRadius: 6, color: qtyChanged ? '#fbbf24' : '#7dd3fc', fontSize: 20, fontFamily: MONO, fontWeight: 800, outline: 'none', boxSizing: 'border-box' }}
                    />
                    <button type="button"
                      onClick={() => setModifyDialog({ ...modifyDialog, quantity: String(newQty + 1) })}
                      style={{ width: 36, height: 44, borderRadius: 6, border: '1px solid rgba(125,211,252,0.3)', background: 'rgba(125,211,252,0.08)', color: '#7dd3fc', fontSize: 20, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>+</button>
                  </div>
                  {qtyChanged && <div style={{ fontSize: 8, color: '#fbbf24', marginTop: 4, textAlign: 'center', fontWeight: 700 }}>{currentQty} → {newQty} ct</div>}
                </div>

                {/* Target % */}
                {(() => {
                  const tgtRaw = modifyDialog.targetPct
                  const tgtNum = tgtRaw === '' ? null : parseFloat(tgtRaw)
                  const tgtValid = tgtNum != null && !isNaN(tgtNum) && tgtNum >= 0 && tgtNum <= 500
                  const tgtHigh = tgtValid && tgtNum >= 50
                  const projTarget = (o.action === 'BUY' && tgtValid && newPrice > 0) ? newPrice * (1 + tgtNum / 100) : 0
                  return (
                    <div style={{ marginBottom: 14 }}>
                      <div style={{ fontSize: 9, color: '#4ade80', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 6, display: 'flex', alignItems: 'center', gap: 8 }}>
                        <span>Target % {o.action === 'BUY' ? '(post-fill sell)' : '(re-anchor)'}</span>
                        <span style={{ color: '#475569', fontSize: 8, fontWeight: 600, fontStyle: 'italic' }}>blank = keep existing</span>
                      </div>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                        <input type="text" inputMode="decimal"
                          value={modifyDialog.targetPct}
                          placeholder="—"
                          onChange={(e) => setModifyDialog({ ...modifyDialog, targetPct: e.target.value.replace(/[^0-9.]/g, '') })}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') { e.preventDefault(); doModifyOrder() }
                            if (e.key === 'Escape') { e.preventDefault(); setModifyDialog(null) }
                          }}
                          onFocus={(e) => e.currentTarget.select()}
                          style={{
                            flex: 1, height: 44, textAlign: 'center',
                            background: tgtHigh ? 'rgba(251,191,36,0.10)' : tgtValid ? 'rgba(74,222,128,0.07)' : 'rgba(255,255,255,0.03)',
                            border: `1px solid ${tgtHigh ? 'rgba(251,191,36,0.55)' : tgtValid ? 'rgba(74,222,128,0.4)' : '#1e293b'}`,
                            borderRadius: 6, color: tgtHigh ? '#fbbf24' : tgtValid ? '#4ade80' : '#475569',
                            fontSize: 20, fontFamily: MONO, fontWeight: 800, outline: 'none', boxSizing: 'border-box',
                          }}
                        />
                        <span style={{ fontSize: 16, fontWeight: 800, color: tgtValid ? '#4ade80' : '#475569', minWidth: 18 }}>%</span>
                      </div>
                      {projTarget > 0 && <div style={{ fontSize: 9, color: '#4ade80', marginTop: 4, textAlign: 'center', fontWeight: 700 }}>→ projected target ${projTarget.toFixed(2)}</div>}
                      {tgtHigh && <div style={{ fontSize: 9, color: '#fbbf24', marginTop: 4, textAlign: 'center', fontWeight: 700 }}>⚠ {tgtNum}% is high — verify</div>}
                    </div>
                  )
                })()}

                {/* Cost Summary */}
                <div style={{ background: 'rgba(125,211,252,0.04)', border: '1px solid rgba(125,211,252,0.15)', borderRadius: 8, padding: '10px 14px', marginBottom: 16, display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <div>
                    <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Total Cost</div>
                    <div style={{ fontSize: 10, color: '#475569', marginTop: 2 }}>${newPrice.toFixed(2)} × {newQty} × {multiplier}</div>
                  </div>
                  <div style={{ fontSize: 20, fontWeight: 900, color: '#7dd3fc', fontFamily: MONO }}>${totalCost.toLocaleString('en-US', { maximumFractionDigits: 0 })}</div>
                </div>

                {/* Action Buttons */}
                <div style={{ display: 'flex', gap: 10 }}>
                  <button type="button" onClick={() => setModifyDialog(null)} style={{
                    flex: 1, padding: '12px 0', borderRadius: 8, border: '1px solid rgba(148,163,184,0.2)',
                    background: 'transparent', color: '#64748b', fontWeight: 600, fontSize: 12, cursor: 'pointer', fontFamily: MONO,
                  }}>Cancel</button>
                  <button type="submit" disabled={modifyPending || (!priceChanged && !qtyChanged)} style={{
                    flex: 2, padding: '12px 0', borderRadius: 8,
                    border: `1px solid ${modifyPending ? 'rgba(201,168,76,0.2)' : 'rgba(201,168,76,0.6)'}`,
                    background: modifyPending ? 'rgba(201,168,76,0.05)' : qtyChanged ? 'linear-gradient(180deg, rgba(251,191,36,0.2) 0%, rgba(201,168,76,0.25) 100%)' : 'linear-gradient(180deg, rgba(201,168,76,0.18) 0%, rgba(201,168,76,0.22) 100%)',
                    color: modifyPending ? '#64748b' : qtyChanged ? '#fbbf24' : '#c9a84c',
                    fontWeight: 800, fontSize: 12, cursor: modifyPending ? 'not-allowed' : 'pointer', fontFamily: MONO,
                    opacity: (!priceChanged && !qtyChanged) ? 0.4 : 1,
                    boxShadow: (!modifyPending && (priceChanged || qtyChanged)) ? '0 0 16px rgba(201,168,76,0.15)' : 'none',
                  }}>
                    {modifyPending ? '⏳ Modifying...' : qtyChanged ? `⚡ Cancel + Replace (${newQty}ct @ $${newPrice.toFixed(2)})` : `✓ Modify to $${newPrice.toFixed(2)}`}
                  </button>
                </div>
              </div>
            </form>
          </div>
        )
      })()}
    </div>
  )
}
