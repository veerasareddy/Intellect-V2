import { useState, useEffect, useRef, useImperativeHandle, forwardRef, useMemo } from 'react'
import { cancelOrder, emergencySell, limitSell, cancelAllOrders, modifyOrder } from '../../services/manualOrdersApi'
import { cancelOrderAction, emergencySellAction, limitSellAction, modifyOrderAction } from '../../services/orderActionService'
import { getOrdersStatus } from '../../services/api'
import { wsManager } from '../../live/wsManager'
import { TradeRefBadge } from '../TradeRefBadge'
import { getMultiplier } from '../../utils/instruments'
import { brokerBadge } from '../../utils/brokerBadge'
import {
  POSITION_RETENTION_MS,
  resolveEmptyIbkrFrame,
  positionRowChanged,
  staleQuoteLabel,
  type Retention,
} from './positionFreshness'

/** Order-ref prefixes used by multi-leg (spread) trades.
 *  Spreads live exclusively on the Spread Manager page — never here. */
const SPREAD_REF_PREFIXES = [
  'SPR_', 'CLS_SPR_',
  'IC_', 'CLS_IC_',
  'STR_', 'CLS_STR_',
  'SNG_', 'CLS_SNG_',
] as const

/** True when a position/order row belongs to a multi-leg spread trade. */
function isSpreadRow(row: any): boolean {
  if (row?.is_spread === true) return true
  const ref: string = row?.trade_id || row?.order_ref || ''
  return SPREAD_REF_PREFIXES.some((p) => ref.startsWith(p))
}

export interface ActiveOrdersPanelHandle {
  /** Inject an optimistic working order immediately — appears in <1 frame.
   *  WS will reconcile with broker truth within 250ms. */
  injectOptimisticOrder: (order: Partial<OpenOrder>) => void
}

interface ActiveOrdersPanelProps {
  disabled: boolean
  onPositionsUpdate?: (positions: Position[]) => void
  onOrdersUpdate?: (count: number) => void
  /** Full open orders array — used by DeltaStrikeGrid to overlay indicators on chain rows */
  onOrdersDataUpdate?: (orders: OpenOrder[]) => void
  /** When true, renders both tables side-by-side in a horizontal strip */
  horizontal?: boolean
  /** Optional callback to open the option chart for a position's strike */
  onEyeClick?: (target: { symbol: string; strike: number; right: 'C' | 'P'; bid?: number | null; ask?: number | null; delta?: number | null }) => void
}

interface Position {
  // Broker identity
  broker?: string  // "ibkr" | "tradier" | "tastytrade" — undefined = ibkr (backward compat)
  con_id: number
  trade_id?: string
  session_trade_num?: number
  // Contract description — normalized fields (from NormalizedPosition.to_dict)
  symbol?: string          // underlying (e.g. "ES")
  underlying?: string      // same
  contract_symbol?: string // full local symbol (e.g. "EW4K6 P7435")
  local_symbol?: string    // legacy alias for contract_symbol
  expiry?: string
  strike?: number
  right?: string
  option_right?: string    // normalized alias for right
  quantity: number
  multiplier?: number
  // Prices — normalized fields take precedence
  entry_price?: number       // normalized: cost basis per contract
  entry_per_contract?: number // legacy alias
  mark_price?: number        // normalized: current mark (bid for long-only)
  current_price?: number     // legacy alias
  bid?: number
  ask?: number
  mid?: number
  // P/L — normalized fields
  unrealized_pnl_dollars?: number   // normalized
  unrealized_pnl_percent?: number   // normalized, in percent (e.g. 8.1 = 8.1%)
  pnl_total?: number                // legacy alias for unrealized_pnl_dollars
  pnl_percent?: number              // legacy alias for unrealized_pnl_percent
  // Target — set by strategy intent
  target_price?: number      // strategy_target_price from normalizer
  target_percent?: number    // decimal (0.08 = 8%) from normalizer
  // Working exit order tracking
  exit_order_price?: number  // limit price of the working SELL order
  has_working_exit_order?: boolean
  // Coverage tracking — set by position_normalizer
  working_sell_qty?: number  // contracts covered by active SELL orders (remaining qty, not total order)
  uncovered_qty?: number     // max(0, quantity - working_sell_qty); > 0 means partially naked
  // Quote freshness from the server (app.core.quote_freshness). null = unknown.
  quote_age_sec?: number | null
  quote_stale?: boolean | null
  quote_source?: string | null
  // Status & diagnostics
  status?: string
  target_missing_reason?: string
  invariants_passed?: boolean
  source?: string
  // Instrument class and exit capability, straight from NormalizedPosition.
  // This panel used to ignore can_*_exit and enable both action buttons for
  // every row, so instruments the order path cannot route (IBKR CRYPTO such as
  // SOL.USD) offered a SELL button that could never succeed.
  asset_type?: string
  sec_type?: string
  can_limit_exit?: boolean
  can_market_exit?: boolean
  policy_violation?: string | null
  /** POLICY_VIOLATION | UNSUPPORTED_INSTRUMENT:<secType> | BROKER_DISCONNECTED | NO_QUANTITY */
  exit_blocked_reason?: string | null
}

export interface OpenOrder {
  broker?: string  // "ibkr" | "tradier" | "tastytrade" — undefined = ibkr (backward compat)
  order_id: number | string
  trade_id?: string
  session_trade_num?: number
  con_id?: number
  symbol: string
  underlying?: string      // root symbol (e.g. "ES") for multiplier lookup — preferred over symbol
  local_symbol?: string
  right?: string           // "P" or "C" — option direction
  strike?: number          // strike price
  action: string
  order_type?: string
  quantity: number
  limit_price?: number
  lmt_price?: number
  entry_price?: number
  target_price?: number
  target_percent?: number
  config_target_price?: number
  config_target_pct?: number
  status: string
  bid?: number
  ask?: number
  qty?: number
  /** Number of contracts already filled — backend sends this from
   *  position_tracker.refresh_orders_fast / _gather_active_orders.
   *  When non-zero, the order is partially filled and the remaining
   *  qty is (qty - filled_qty). */
  filled_qty?: number
  crossed_duration?: number
  _groupOrderIds?: (number | string)[]
  _groupCount?: number
}

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
const fmt = (v: number | undefined | null) => (v != null && v !== 0 ? `${v.toFixed(2)}` : '—')
const fmtPct = (v: number | undefined | null) => (v != null ? `${v.toFixed(1)}%` : '—')
const fmtRaw = (v: number | undefined | null) => (v != null && v !== 0 ? v.toFixed(2) : '—')

/**
 * Strip the trailing "000" that IBKR appends to SPX/SPXW/SPY/QQQ option local_symbols.
 * IBKR encodes strike as strike×1000, zero-padded to 8 digits:
 *   7360.00 → "07360000"  (8 digits total, last 3 are padding zeros)
 * We want "SPXW 260513P07360000" → "SPXW 260513P07360".
 *
 * Pattern: exactly 8 digits at end of string (P/C + 8 digits is IBKR equity option format).
 * NQ/ES futures options use shorter strike strings like "P19000" (5 digits) — not stripped.
 */
function fmtContract(localSymbol: string | undefined, fallback: string): string {
  const s = localSymbol || fallback
  // IBKR equity/index options: expiry(6) + right(1) + strike(8) = 15 chars after space.
  // The 8-digit strike block ends the string. Strip trailing 000 only when exactly 8 digits follow
  // the right (P/C) character — i.e. the last 8 chars are all digits and end in 000.
  return s.replace(/([PC])(\d{8})$/, (_, right, digits) =>
    digits.endsWith('000') ? right + digits.slice(0, -3) : right + digits
  )
}

const th: React.CSSProperties = {
  padding: '2px 5px',
  fontSize: 8,
  color: 'var(--text-muted)',
  fontWeight: 700,
  textTransform: 'uppercase',
  letterSpacing: '0.5px',
  textAlign: 'left',
  borderBottom: '1px solid var(--border-panel)',
  background: 'var(--bg-panel-alt)',
  fontFamily: MONO,
  whiteSpace: 'nowrap',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
}

const thR: React.CSSProperties = {
  ...th,
  textAlign: 'right',
}

const td: React.CSSProperties = {
  padding: '2px 5px',
  fontSize: 10,
  fontFamily: MONO,
  color: 'var(--text-primary)',
  borderBottom: '1px solid rgba(255,255,255,0.04)',
  whiteSpace: 'nowrap',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
}

// Bid/Ask cells use a stable min-width + transition to avoid visual blink on tick updates.
// The transition smooths the color/opacity change instead of hard-swapping DOM content.
const tdPrice: React.CSSProperties = {
  ...td,
  minWidth: 42,
  textAlign: 'right',
  transition: 'color 0.3s ease',
  fontVariantNumeric: 'tabular-nums',
  fontWeight: 600,
}

function Btn({ onClick, label, tone, enabled }: {
  onClick: () => void; label: string; tone: 'red' | 'blue' | 'gold' | 'green'; enabled: boolean
}) {
  const colors = {
    red: { border: 'rgba(248,113,113,0.35)', bg: 'rgba(248,113,113,0.10)', color: '#f87171' },
    blue: { border: 'rgba(125,211,252,0.35)', bg: 'rgba(125,211,252,0.10)', color: '#7dd3fc' },
    gold: { border: 'rgba(210,177,95,0.35)', bg: 'rgba(210,177,95,0.10)', color: '#d2b15f' },
    green: { border: 'rgba(74,222,128,0.35)', bg: 'rgba(74,222,128,0.10)', color: '#4ade80' },
  }[tone]
  return (
    <button type="button" disabled={!enabled} onClick={onClick} style={{
      padding: '2px 8px', borderRadius: 4,
      border: `1px solid ${enabled ? colors.border : 'var(--border-panel)'}`,
      background: enabled ? colors.bg : 'transparent',
      color: enabled ? colors.color : '#475569',
      fontSize: 9, fontWeight: 700, fontFamily: MONO,
      cursor: enabled ? 'pointer' : 'not-allowed',
      textTransform: 'uppercase', letterSpacing: '0.3px',
    }}>{label}</button>
  )
}

export const ActiveOrdersPanel = forwardRef<ActiveOrdersPanelHandle, ActiveOrdersPanelProps>(function ActiveOrdersPanel({ disabled, onPositionsUpdate, onOrdersUpdate, onOrdersDataUpdate, horizontal, onEyeClick }, ref) {
  const [positions, setPositions] = useState<Position[]>([])
  const [openOrders, setOpenOrders] = useState<OpenOrder[]>([])
  const [limitDialog, setLimitDialog] = useState<{ pos: Position; price: string } | null>(null)
  const [orderLimitDialog, setOrderLimitDialog] = useState<{ order: OpenOrder; price: string; quantity: string; targetPct: string } | null>(null)
  const [editingOrderId, setEditingOrderId] = useState<number | string | null>(null)
  const [editPrice, setEditPrice] = useState('')
  const [pending, setPending] = useState(false)
  const [toast, setToast] = useState<{
    message: string
    tone: 'ok' | 'err'
    /** Optional undo handler. When present, the toast renders an "UNDO" button. */
    undo?: () => void
    /** ms until auto-dismiss (default 3000). */
    duration?: number
  } | null>(null)
  const editInputRef = useRef<HTMLInputElement | null>(null)
  const mountedRef = useRef(true)
  // ── Position entry-time tracker for P/L velocity ($/min) ──────────────
  // Records wall-clock ms when each con_id first appears in the positions list.
  // Used to compute velocity = pnlDollars / minutesHeld.
  // Survives re-renders via useRef; reset on component unmount.
  const posEntryTimesRef = useRef<Map<number, number>>(new Map())
  // ── Flatten suppression: after optimistic removal, suppress WS position
  // updates briefly so the broker's stale snapshot doesn't overwrite the
  // cleared state before fills confirm.  The set holds con_ids that were
  // just flattened — WS updates containing those con_ids are suppressed
  // until the suppression expires (2s is enough for market fills).
  const flattenSuppressRef = useRef<Set<number>>(new Set())
  const flattenSuppressTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  // ── Order cancel suppression: same pattern for cancelled orders.
  const orderSuppressRef = useRef<Set<string>>(new Set())
  const orderSuppressTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  // ── Retention grace: prevent positions/orders from flickering to empty
  // during connectivity blips ONLY. When the WS pushes an empty set but
  // the event_sequence hasn't advanced (no fill happened), retain the
  // previous snapshot briefly. If a fill caused the drop, clear instantly.
  const posRetentionRef = useRef<Retention<Position> | null>(null)
  const posRetentionTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const ordRetentionRef = useRef<OpenOrder[] | null>(null)
  const ordRetentionTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  // Track the last-seen event_sequence to detect fill-driven state changes
  const lastEventSeqRef = useRef<number>(0)
  // Track whether we've received at least one WS message — the first message
  // after mount always has seq > 0 (since lastEventSeqRef starts at 0) but
  // that's NOT a "fill transition". Only seq advances AFTER the first message
  // indicate real broker state changes.
  const wsInitializedRef = useRef<boolean>(false)

  // ── Live clock for P/L velocity — ticks every 15s (fine for $/min display) ──
  const [nowMs, setNowMs] = useState(() => Date.now())
  useEffect(() => {
    const id = setInterval(() => setNowMs(Date.now()), 15_000)
    return () => clearInterval(id)
  }, [])

  // ── Optimistic injection API for scalper-grade instant feedback ──
  useImperativeHandle(ref, () => ({
    injectOptimisticOrder: (order: Partial<OpenOrder>) => {
      const optimistic: OpenOrder = {
        order_id: order.order_id ?? `opt-${Date.now()}`,
        symbol: order.symbol ?? '',
        action: order.action ?? 'BUY',
        quantity: order.quantity ?? order.qty ?? 1,
        status: order.status ?? 'Submitted',
        limit_price: order.limit_price ?? order.lmt_price,
        lmt_price: order.lmt_price ?? order.limit_price,
        trade_id: order.trade_id,
        con_id: order.con_id,
        local_symbol: order.local_symbol,
        underlying: order.underlying ?? order.symbol,
        right: order.right,
        strike: order.strike,
        order_type: order.order_type ?? 'LMT',
        bid: order.bid,
        ask: order.ask,
        ...order,
      } as OpenOrder
      setOpenOrders(prev => {
        // Avoid duplicate if WS already pushed it
        if (prev.some(o => o.order_id === optimistic.order_id)) return prev
        return [optimistic, ...prev]
      })
    },
  }), [])

  // Auto-dismiss toast (duration-aware)
  useEffect(() => {
    if (!toast) return
    const t = setTimeout(() => setToast(null), toast.duration ?? 3000)
    return () => clearTimeout(t)
  }, [toast])

  const showToast = (message: string, tone: 'ok' | 'err') => setToast({ message, tone })

  useEffect(() => {
    mountedRef.current = true

    // Pre-load positions/orders immediately via REST (same as PositionsPage)
    // so the panel isn't empty while waiting for the first WS message.
    const loadInitial = async () => {
      try {
        const snap = await getOrdersStatus()
        const data = (snap as any)?.data ?? snap ?? {}
        if (mountedRef.current && Array.isArray(data.positions)) {
          // Spread legs belong in Spread Manager only
          const nonSpreadPositions = data.positions.filter((p: any) => !isSpreadRow(p))
          setPositions(nonSpreadPositions)
          onPositionsUpdate?.(nonSpreadPositions)
        }
        if (mountedRef.current && Array.isArray(data.open_orders)) {
          // Spread/combo orders belong in Spread Manager only
          setOpenOrders(data.open_orders.filter((o: any) => !isSpreadRow(o)))
        }
        // If REST returned empty but system is live, retry once after 2s.
        // This catches the startup race where _orders_loop hasn't gathered
        // from IBKR yet but will have data within 1-3 seconds.
        const hasData = (data.open_orders?.length > 0) || (data.positions?.length > 0)
        const systemLive = data.system?.broker_connected !== false
        if (!hasData && systemLive && mountedRef.current) {
          setTimeout(async () => {
            if (!mountedRef.current) return
            try {
              const retry = await getOrdersStatus()
              const retryData = (retry as any)?.data ?? retry ?? {}
              if (mountedRef.current && Array.isArray(retryData.positions) && retryData.positions.length > 0) {
                const nonSpreadPositions = retryData.positions.filter((p: any) => !isSpreadRow(p))
                setPositions(nonSpreadPositions)
                onPositionsUpdate?.(nonSpreadPositions)
              }
              if (mountedRef.current && Array.isArray(retryData.open_orders) && retryData.open_orders.length > 0) {
                setOpenOrders(retryData.open_orders.filter((o: any) => !isSpreadRow(o)))
              }
            } catch { /* WS will deliver */ }
          }, 2000)
        }
      } catch { /* WS will deliver data */ }
    }
    void loadInitial()

    // Use wsManager (same as PositionsPage) for proper exponential-backoff
    // reconnect and shared connection state — replaces hand-rolled raw WebSocket.
    const dispose = wsManager.open('manual-orders', {
      path: '/ws/orders',
      onMessage: (message) => {
        const data = (message as any)?.data ?? message ?? {}

        // ── Fill-aware detection: if event_sequence advanced or recent_fills
        // grew, the broker confirmed a state change (fill/cancel). This means
        // positions/orders dropping to empty is REAL — not a connectivity blip.
        const incomingSeq = data.event_sequence ?? data.stream_sequence ?? 0
        const fillCount = Array.isArray(data.recent_fills) ? data.recent_fills.length : 0
        const seqAdvanced = incomingSeq > lastEventSeqRef.current
        const hasFreshFills = fillCount > 0
        // A "confirmed transition" means the broker explicitly told us state
        // changed — positions disappearing is expected, not a glitch.
        // CRITICAL: The very first WS message after mount always has seq > 0
        // (since lastEventSeqRef starts at 0). This is NOT a transition — it's
        // the initial sync. Only treat seq advances as transitions AFTER we've
        // established a baseline from the first message.
        const isConfirmedTransition = wsInitializedRef.current
          ? (seqAdvanced || hasFreshFills)
          : false
        if (incomingSeq > lastEventSeqRef.current) {
          lastEventSeqRef.current = incomingSeq
        }
        // Mark WS as initialized after processing the first message
        if (!wsInitializedRef.current) {
          wsInitializedRef.current = true
        }

        if (Array.isArray(data.positions)) {
          // Filter out positions that were just flattened — suppress until
          // broker confirms the fill (prevents optimistic removal from being
          // overwritten by a stale WS push).
          const suppressed = flattenSuppressRef.current
          const filtered = suppressed.size > 0
            ? data.positions.filter((p: any) => !suppressed.has(Number(p.con_id)))
            : data.positions

          const isFlattenActive = suppressed.size > 0

          setPositions(prev => {
            // WS now includes both IBKR and non-IBKR positions (Tastytrade/Tradier).
            // Non-IBKR positions from WS have a `broker` field set.
            // Only preserve non-IBKR positions from prev state if WS didn't include any
            // (backward compat: if WS cache is empty, REST poll provides non-IBKR data).
            const wsHasNonIbkr = filtered.some((p: any) => p.broker && p.broker !== 'ibkr')
            const nonIbkrPositions = wsHasNonIbkr
              ? []  // WS includes non-IBKR data — don't duplicate from prev
              : prev.filter(p => p.broker && p.broker !== 'ibkr')
            const prevIbkrPositions = prev.filter(p => !p.broker || p.broker === 'ibkr')

            if (!isFlattenActive && prevIbkrPositions.length > 0 && filtered.length === 0) {
              // IBKR positions dropped to empty — but WHY?
              if (isConfirmedTransition) {
                // Fill confirmed by broker — clear IBKR immediately,
                // but ALWAYS keep non-IBKR positions intact.
                if (posRetentionRef.current) {
                  posRetentionRef.current = null
                  if (posRetentionTimerRef.current) clearTimeout(posRetentionTimerRef.current)
                }
                return [...filtered, ...nonIbkrPositions]
              }
              // No sequence advance = possible connectivity blip — retain
              // briefly, measured from the FIRST empty frame. This used to
              // re-arm on every empty frame, so with the broker offline the
              // last rows and their frozen prices stayed up indefinitely.
              const decision = resolveEmptyIbkrFrame(prevIbkrPositions, posRetentionRef.current, Date.now())
              if (decision.retention && !posRetentionRef.current) {
                if (posRetentionTimerRef.current) clearTimeout(posRetentionTimerRef.current)
                // No further frame may come (socket quiet) — expire on our own.
                posRetentionTimerRef.current = setTimeout(() => {
                  if (!posRetentionRef.current) return
                  posRetentionRef.current = null
                  setPositions(curr => curr.filter(p => p.broker && p.broker !== 'ibkr'))
                }, POSITION_RETENTION_MS)
              }
              posRetentionRef.current = decision.retention
              if (decision.show) return [...decision.show, ...nonIbkrPositions]
              if (posRetentionTimerRef.current) clearTimeout(posRetentionTimerRef.current)
              return [...filtered, ...nonIbkrPositions]
            }
            // Normal update — clear any active retention
            if (posRetentionRef.current) {
              posRetentionRef.current = null
              if (posRetentionTimerRef.current) clearTimeout(posRetentionTimerRef.current)
            }
            // ── ANTI-FLICKER: Only update if data actually changed ──
            const nextPos = [...filtered, ...nonIbkrPositions]

            // ── BID/ASK PRESERVATION: Carry forward last known bid/ask for positions ──
            if (prev.length > 0) {
              for (let i = 0; i < nextPos.length; i++) {
                const existing = prev.find(p => String(p.con_id) === String(nextPos[i].con_id))
                if (existing) {
                  if ((!nextPos[i].bid || nextPos[i].bid === 0) && existing.bid && existing.bid > 0) {
                    nextPos[i] = { ...nextPos[i], bid: existing.bid }
                  }
                  if ((!nextPos[i].ask || nextPos[i].ask === 0) && existing.ask && existing.ask > 0) {
                    nextPos[i] = { ...nextPos[i], ask: existing.ask }
                  }
                }
              }
            }

            if (nextPos.length === prev.length) {
              let same = true
              for (let i = 0; i < nextPos.length; i++) {
                if (positionRowChanged(nextPos[i], prev[i])) {
                  same = false
                  break
                }
              }
              if (same) return prev
            }
            // Seed entry times for positions appearing for the first time
            const now = Date.now()
            for (const pos of nextPos) {
              if (!posEntryTimesRef.current.has(pos.con_id)) {
                posEntryTimesRef.current.set(pos.con_id, now)
              }
            }
            // Evict entry times for positions that have closed
            const nextConIds = new Set(nextPos.map(p => p.con_id))
            for (const cid of posEntryTimesRef.current.keys()) {
              if (!nextConIds.has(cid)) posEntryTimesRef.current.delete(cid)
            }
            return nextPos
          })
          // Always notify parent with the filtered value (not retained)
          // so badges still update correctly when retention is active
          if (filtered.length > 0 || isFlattenActive || isConfirmedTransition) {
            onPositionsUpdate?.(filtered)
          }
        }
        if (Array.isArray(data.open_orders)) {
          // ── REQ-8: Auto-hide terminal orders ──────────────────────────
          // Orders in terminal states (Cancelled, Filled, Inactive, ValidationError)
          // should not appear in Working Orders. Filter them at the receiving end
          // so the UI is always clean regardless of what the backend sends.
          const TERMINAL_STATUSES = new Set(['Cancelled', 'Filled', 'Inactive', 'ApiCancelled', 'ValidationError'])
          const liveOrders = data.open_orders.filter((o: any) => !TERMINAL_STATUSES.has(o.status))

          // ── Exclude spread/combo orders from Manual Orders page ────────
          // Spread orders (BAG/combo) belong in the Spread Manager page only.
          const nonSpreadOrders = liveOrders.filter((o: any) => !isSpreadRow(o))

          // Filter out orders that were just cancelled or belong to flattened
          // positions — suppress until broker confirms fill/cancel.
          const orderSuppressed = orderSuppressRef.current
          const posSuppressed = flattenSuppressRef.current
          let filteredOrders = nonSpreadOrders
          if (orderSuppressed.size > 0 || posSuppressed.size > 0) {
            filteredOrders = nonSpreadOrders.filter((o: any) => {
              // Suppress by order_id (explicitly cancelled orders)
              if (orderSuppressed.has(String(o.order_id))) return false
              // Suppress ANY order for flattened positions (by con_id) —
              // catches old profit-targets AND new emergency-sell MKT orders
              if (posSuppressed.size > 0 && o.con_id != null && posSuppressed.has(Number(o.con_id))) return false
              return true
            })
          }

          // ── Retention grace for working orders (fill-aware) ──
          const isCancelActive = orderSuppressed.size > 0 || posSuppressed.size > 0

          setOpenOrders(prev => {
            // WS now includes both IBKR and non-IBKR orders (Tastytrade/Tradier).
            // Only preserve non-IBKR orders from prev if WS didn't include any.
            const wsHasNonIbkr = filteredOrders.some((o: any) => o.broker && o.broker !== 'ibkr')
            const nonIbkrOrders = wsHasNonIbkr
              ? []  // WS includes non-IBKR data — don't duplicate from prev
              : prev.filter(o => o.broker && o.broker !== 'ibkr')

            // Retention logic only applies to IBKR orders going empty.
            // Non-IBKR orders are ALWAYS preserved regardless of transition state.
            const prevIbkrOrders = prev.filter(o => !o.broker || o.broker === 'ibkr')

            if (!isCancelActive && prevIbkrOrders.length > 0 && filteredOrders.length === 0) {
              if (isConfirmedTransition) {
                if (ordRetentionRef.current) {
                  ordRetentionRef.current = null
                  if (ordRetentionTimerRef.current) clearTimeout(ordRetentionTimerRef.current)
                }
                return [...filteredOrders, ...nonIbkrOrders]
              }
              if (!ordRetentionRef.current) {
                ordRetentionRef.current = prev
                if (ordRetentionTimerRef.current) clearTimeout(ordRetentionTimerRef.current)
                ordRetentionTimerRef.current = setTimeout(() => {
                  ordRetentionRef.current = null
                  setOpenOrders(curr => curr.length === 0 ? [] : curr)
                }, 2000)
              }
              return ordRetentionRef.current
            }
            if (ordRetentionRef.current) {
              ordRetentionRef.current = null
              if (ordRetentionTimerRef.current) clearTimeout(ordRetentionTimerRef.current)
            }

            // ── ANTI-FLICKER: Only update if data actually changed ──
            // Compare by order_id + mutable fields (bid, ask, status, lmt_price).
            // If nothing changed, return prev to avoid React re-render.
            const next = [...filteredOrders, ...nonIbkrOrders]

            // ── BID/ASK PRESERVATION: Carry forward the last known bid/ask ──
            // WS can deliver updates with bid=0/null (e.g., between ticks or for
            // non-IBKR orders that don't have streaming quotes). Preserve the
            // previous value to avoid bid/ask cells blinking to "—" and back.
            if (prev.length > 0) {
              for (let i = 0; i < next.length; i++) {
                const existing = prev.find(p => String(p.order_id) === String(next[i].order_id))
                if (existing) {
                  if ((!next[i].bid || next[i].bid === 0) && existing.bid && existing.bid > 0) {
                    next[i] = { ...next[i], bid: existing.bid }
                  }
                  if ((!next[i].ask || next[i].ask === 0) && existing.ask && existing.ask > 0) {
                    next[i] = { ...next[i], ask: existing.ask }
                  }
                }
              }
            }

            if (next.length === prev.length) {
              let same = true
              for (let i = 0; i < next.length; i++) {
                const n = next[i], p = prev[i]
                if (n.order_id !== p.order_id || n.bid !== p.bid || n.ask !== p.ask ||
                    n.status !== p.status || n.lmt_price !== p.lmt_price ||
                    n.limit_price !== p.limit_price || n.quantity !== p.quantity) {
                  same = false
                  break
                }
              }
              if (same) return prev  // No change — skip re-render
            }
            return next
          })
        }
      },
    })

    return () => {
      mountedRef.current = false
      dispose()
    }
  }, [onPositionsUpdate, onOrdersUpdate])

  // ── Non-IBKR broker polling: merge Tradier/TT positions + orders ──────
  // ── NON-IBKR BROKER POLLING (Tradier/Tastytrade) — ELITE GRADE ──────
  // CRITICAL: Once we have Tradier data, NEVER clear it on empty polls.
  // Only replace with fresh data when backend returns actual broker data.
  const nonIbkrLastGoodOrdersRef = useRef<OpenOrder[]>([])
  const nonIbkrLastGoodPositionsRef = useRef<Position[]>([])

  useEffect(() => {
    let active = true
    const poll = async () => {
      try {
        const [posResp, ordResp] = await Promise.all([
          fetch('/api/v2/manual/all-positions').then(r => r.ok ? r.json() : null),
          fetch('/api/v2/manual/all-orders').then(r => r.ok ? r.json() : null),
        ])
        if (!active) return

        if (posResp?.positions) {
          const nonIbkrPositions: Position[] = posResp.positions
            .filter((p: any) => p.broker && p.broker !== 'ibkr')
            .map((p: any) => ({
              broker: p.broker, con_id: p.con_id ? Number(p.con_id) : Date.now() + Math.random(),
              trade_id: p.trade_id || undefined, session_trade_num: p.session_trade_num || undefined,
              symbol: p.symbol, underlying: p.symbol, strike: p.strike, right: p.right, option_right: p.right,
              quantity: p.quantity, entry_price: p.avg_cost, mark_price: p.market_price || undefined,
              current_price: p.market_price || undefined, bid: p.bid || undefined, ask: p.ask || undefined,
              unrealized_pnl_dollars: p.unrealized_pnl, unrealized_pnl_percent: p.unrealized_pnl_pct, expiry: p.expiry || '',
              target_price: p.target_price || undefined,
            } as Position))
          const suppressed = flattenSuppressRef.current
          const filtered = suppressed.size > 0 ? nonIbkrPositions.filter(p => !suppressed.has(p.con_id)) : nonIbkrPositions
          if (filtered.length > 0) nonIbkrLastGoodPositionsRef.current = filtered
          else nonIbkrLastGoodPositionsRef.current = []
          setPositions(prev => {
            const ibkrPos = prev.filter(p => !p.broker || p.broker === 'ibkr')
            const next = [...ibkrPos, ...filtered]
            // Anti-flicker: skip if nothing changed
            if (next.length === prev.length) {
              let same = true
              for (let i = 0; i < next.length; i++) {
                const n = next[i], p = prev[i]
                if (n.con_id !== p.con_id || n.bid !== p.bid || n.ask !== p.ask ||
                    n.current_price !== p.current_price || n.quantity !== p.quantity ||
                    n.unrealized_pnl_dollars !== p.unrealized_pnl_dollars ||
                    (n.uncovered_qty ?? 0) !== (p.uncovered_qty ?? 0)) {
                  same = false
                  break
                }
              }
              if (same) return prev
            }
            return next
          })
        }

        if (ordResp?.orders) {
          const nonIbkrOrders: OpenOrder[] = ordResp.orders
            .filter((o: any) => o.broker && o.broker !== 'ibkr')
            .map((o: any) => ({
              broker: o.broker, order_id: o.order_id, trade_id: o.trade_id || undefined,
              session_trade_num: o.session_trade_num || undefined, con_id: o.con_id || o.order_id,
              symbol: o.symbol, underlying: o.symbol, action: o.side?.toUpperCase() || o.action || '',
              quantity: o.quantity, limit_price: o.price, lmt_price: o.price, entry_price: o.entry_price || undefined,
              status: o.status || 'Working', filled_qty: o.filled_qty, strike: o.strike, right: o.right,
              bid: o.bid || undefined, ask: o.ask || undefined,
            } as OpenOrder))
          const suppressed = orderSuppressRef.current
          const filtered = suppressed.size > 0 ? nonIbkrOrders.filter(o => !suppressed.has(String(o.order_id))) : nonIbkrOrders
          if (filtered.length > 0) nonIbkrLastGoodOrdersRef.current = filtered
          else nonIbkrLastGoodOrdersRef.current = []
          setOpenOrders(prev => {
            const ibkrOrders = prev.filter(o => !o.broker || o.broker === 'ibkr')
            // Merge poll data but preserve WS-pushed bid/ask when available
            // (WS has sub-second quotes, poll has 3-8s stale quotes)
            const merged = filtered.map(polled => {
              const existing = prev.find(o => String(o.order_id) === String(polled.order_id))
              if (existing && existing.bid && existing.bid > 0) {
                return { ...polled, bid: existing.bid, ask: existing.ask }
              }
              return polled
            })
            const next = [...ibkrOrders, ...merged]
            // Anti-flicker: skip update if nothing changed
            if (next.length === prev.length) {
              let same = true
              for (let i = 0; i < next.length; i++) {
                const n = next[i], p = prev[i]
                if (n.order_id !== p.order_id || n.bid !== p.bid || n.ask !== p.ask ||
                    n.status !== p.status || n.lmt_price !== p.lmt_price ||
                    n.limit_price !== p.limit_price || n.quantity !== p.quantity ||
                    (n.filled_qty ?? 0) !== (p.filled_qty ?? 0)) {
                  same = false
                  break
                }
              }
              if (same) return prev
            }
            return next
          })
        }
      } catch { /* Silent */ }
    }
    poll()
    const interval = setInterval(poll, 8_000)
    return () => { active = false; clearInterval(interval) }
  }, [])

  // Report consolidated order count to parent so any badge in the parent
  // matches what this panel actually displays (not the raw IBKR order count).
  useEffect(() => {
    // consolidatedOrders is computed below, but we can derive the count here
    // by running the same grouping logic on the raw openOrders state.
    const sellGroups = new Map<string, number>()
    let nonSellCount = 0
    for (const o of openOrders) {
      if (o.action === 'SELL') {
        const key = `${o.trade_id || ''}:${o.con_id ?? o.symbol}`
        sellGroups.set(key, (sellGroups.get(key) ?? 0) + 1)
      } else {
        nonSellCount++
      }
    }
    const consolidated = nonSellCount + sellGroups.size
    onOrdersUpdate?.(consolidated)
    onOrdersDataUpdate?.(openOrders)
  }, [openOrders, onOrdersUpdate, onOrdersDataUpdate])

  const doCancelAll = async () => {
    if (!window.confirm(`Cancel ALL ${openOrders.length} working orders?`)) return
    // Optimistic: clear all orders immediately
    const snapshot = [...openOrders]
    for (const o of snapshot) orderSuppressRef.current.add(String(o.order_id))
    if (orderSuppressTimerRef.current) clearTimeout(orderSuppressTimerRef.current)
    orderSuppressTimerRef.current = setTimeout(() => { orderSuppressRef.current.clear() }, 3000)
    setOpenOrders([])
    setPending(true)
    try {
      // Cancel IBKR orders via existing bulk endpoint
      const ibkrOrders = snapshot.filter(o => !o.broker || o.broker === 'ibkr')
      if (ibkrOrders.length > 0) {
        await cancelAllOrders(true)
      }
      // Cancel non-IBKR orders individually via broker-aware service
      const nonIbkrOrders = snapshot.filter(o => o.broker && o.broker !== 'ibkr')
      if (nonIbkrOrders.length > 0) {
        await Promise.allSettled(nonIbkrOrders.map(o => cancelOrderAction(o)))
      }
      showToast(`All ${snapshot.length} orders cancelled`, 'ok')
    } catch (e: any) {
      // Restore on failure
      orderSuppressRef.current.clear()
      setOpenOrders(snapshot)
      showToast(e?.message || `Cancel all failed`, 'err')
    } finally { setPending(false) }
  }

  const doEmergencySell = async (p: Position) => {
    const label = p.contract_symbol ?? p.local_symbol ?? `${p.symbol ?? p.underlying} ${p.strike ?? ''} ${p.option_right ?? p.right ?? ''}`
    // Optimistically remove position AND ALL orders for this contract
    setPositions(prev => prev.filter(x => x.con_id !== p.con_id))
    setOpenOrders(prev => prev.filter(o => !(Number(o.con_id) === p.con_id)))
    // Suppress WS re-adding this position AND any orders for this con_id
    // (catches both old profit-target AND new emergency-sell MKT order)
    // 5 min safety max — covers IBKR paper trading slow fills
    flattenSuppressRef.current.add(p.con_id)
    if (flattenSuppressTimerRef.current) clearTimeout(flattenSuppressTimerRef.current)
    flattenSuppressTimerRef.current = setTimeout(() => {
      flattenSuppressRef.current.clear()
      orderSuppressRef.current.clear()
    }, 300_000)
    // NOTE: no setPending(true) here — scalpers need to fire sell on multiple
    // positions without waiting for the first to return. Each sell is independent.
    try {
      await emergencySellAction(p)
      showToast(`Market sell submitted for ${fmtContract(label, '')}`, 'ok')
    } catch (e: any) {
      const msg: string = (e?.message || '') as string
      const lower = msg.toLowerCase()
      // 409 = close already in progress — position is already being sold, keep it removed.
      //
      // "not found" is NOT the same thing, and treating it as such was actively
      // misleading. The backend also answers 404 "Position not found" when it
      // located nothing it could act on for a position the broker genuinely still
      // holds — e.g. a fractional crypto quantity that the close path's integer
      // casts reduce to zero. The panel then reported "Position already closed"
      // and kept the row hidden, telling the user their open position was gone.
      //
      // Only "already in progress" and 409 mean "we are on it". Anything else,
      // including 404, restores the row and surfaces the real message.
      const isInFlight = msg.includes('409') || lower.includes('already in progress')
      if (!isInFlight) {
        // Genuine failure — restore the position so user knows it's still open
        flattenSuppressRef.current.delete(p.con_id)
        setPositions(prev => prev.some(x => x.con_id === p.con_id) ? prev : [...prev, p])
        showToast(msg || 'Sell failed', 'err')
      } else {
        showToast('Close already in progress', 'ok')
      }
    }
  }

  const doFlattenAll = async () => {
    if (!positions.length) { showToast('No positions to flatten', 'err'); return }
    // ── SCALPER FLATTEN: everything vanishes instantly ──
    // Clear the positions we can actually exit, plus ALL working orders.
    // The backend will cancel working orders and place emergency sells.
    // We suppress those until the dust settles.
    //
    // Positions the platform cannot route (IBKR CRYPTO / STK / CASH) are left
    // alone rather than fired at and failed: including them made Flatten All
    // report "1 failed" every time, on a position that was never ours to close.
    const skipped = positions.filter(p => p.can_market_exit === false)
    const posSnapshot = positions.filter(p => p.can_market_exit !== false)
    if (!posSnapshot.length) {
      showToast('No positions Intellect can exit — close the rest in your broker', 'err')
      return
    }
    const ordSnapshot = [...openOrders]
    const closedConIds = new Set(posSnapshot.map(p => p.con_id))
    setPositions(skipped)
    setOpenOrders([])
    // Suppress by con_id (positions + related orders) AND by order_id (ALL visible orders)
    for (const id of closedConIds) flattenSuppressRef.current.add(id)
    for (const o of ordSnapshot) orderSuppressRef.current.add(String(o.order_id))
    if (flattenSuppressTimerRef.current) clearTimeout(flattenSuppressTimerRef.current)
    flattenSuppressTimerRef.current = setTimeout(() => {
      flattenSuppressRef.current.clear()
      orderSuppressRef.current.clear()
    }, 300_000)
    setPending(true)
    try {
      // Fire ALL emergency sells in parallel — no sequential await between
      // positions.  This is the scalper path: every ms counts.  The backend
      // duplicate guard keys on trade_id, not con_id, so parallel calls for
      // different contracts never collide.
      const results = await Promise.allSettled(
        posSnapshot.map(p => emergencySellAction(p))
      )
      const failed = results.filter(r => r.status === 'rejected')
      // Same correction as doEmergencySell: only 409 / "already in progress"
      // means the close is under way. A 404 "Position not found" is a real
      // failure and must not be counted as a success.
      const realFailures = failed.filter(r => {
        const msg = ((r as PromiseRejectedResult).reason?.message ?? '') as string
        return !msg.includes('409') && !msg.toLowerCase().includes('already in progress')
      })
      const skipNote = skipped.length ? ` · ${skipped.length} not tradeable by Intellect` : ''
      if (realFailures.length === 0) {
        showToast(`Flatten all submitted for ${posSnapshot.length} positions${skipNote}`, 'ok')
      } else if (realFailures.length < posSnapshot.length) {
        showToast(`Flattened ${posSnapshot.length - realFailures.length}/${posSnapshot.length} — ${realFailures.length} failed${skipNote}`, 'err')
      } else {
        throw (realFailures[0] as PromiseRejectedResult).reason
      }
    } catch (e: any) {
      const msg: string = (e?.message || '') as string
      const isInFlight = msg.includes('409') || msg.toLowerCase().includes('already in progress')
      if (!isInFlight) {
        // Restore on real failure — WS will resync truth from broker
        flattenSuppressRef.current.clear()
        orderSuppressRef.current.clear()
        setPositions([...skipped, ...posSnapshot])
        setOpenOrders(ordSnapshot)
        showToast(msg || 'Flatten failed', 'err')
      } else {
        showToast('Close already in progress', 'ok')
      }
    } finally { setPending(false) }
  }

  const doLimitSell = async () => {
    if (!limitDialog) return
    const price = parseFloat(limitDialog.price)
    if (!price || price <= 0) { showToast('Enter a valid price', 'err'); return }
    setPending(true)
    try {
      await limitSellAction(limitDialog.pos, price)
      const label = limitDialog.pos.contract_symbol ?? limitDialog.pos.local_symbol ?? String(limitDialog.pos.symbol ?? '')
      showToast(`Limit sell @ ${price.toFixed(2)} placed for ${fmtContract(label, '')}`, 'ok')
      setLimitDialog(null)
    } catch (e: any) { showToast(e?.message || `Limit sell failed`, 'err') } finally { setPending(false) }
  }

  const openLimitDialog = (p: Position) => {
    // Check if there's already a working SELL order for this position.
    // If so, open the ORDER modify dialog (modify existing) instead of placing a new sell.
    const existingSell = openOrders.find(o =>
      o.action === 'SELL' &&
      (o.con_id === p.con_id || (o.symbol === p.symbol && o.strike === p.strike && o.right === (p.right || p.option_right)))
    )
    if (existingSell) {
      // Modify existing sell order instead of placing a new one
      openOrderLimitDialog(existingSell)
      return
    }
    // No existing sell — open the limit sell dialog to place a new one
    // For limit sells, bid is the executable fill price — suggest bid first.
    // mark_price (from NormalizedPosition) is already set to bid for LONG positions.
    const suggestedPrice = p.bid || p.mark_price || p.mid || p.current_price || p.ask || 0
    setLimitDialog({ pos: p, price: suggestedPrice > 0 ? suggestedPrice.toFixed(2) : '' })
  }

  const openOrderLimitDialog = (o: OpenOrder) => {
    const price = o.limit_price || o.lmt_price || o.bid || o.ask || 0
    const qty = o.qty || o.quantity || 1
    // Pre-fill target % from current order if it's a SELL with a known entry,
    // otherwise from config_target_pct.  Empty if neither is available — user
    // can leave it empty to keep the existing target_pct on the trade.
    let targetPctInit = ''
    const entryP = o.entry_price || 0
    if (o.action === 'SELL' && entryP > 0 && price > 0) {
      const pct = ((price - entryP) / entryP) * 100
      if (pct > 0 && pct < 500) targetPctInit = pct.toFixed(1)
    } else if (o.config_target_pct != null && o.config_target_pct > 0) {
      const v = o.config_target_pct
      targetPctInit = String(v > 1 ? v : v * 100)
    }
    setOrderLimitDialog({
      order: o,
      price: price > 0 ? price.toFixed(2) : '',
      quantity: qty.toString(),
      targetPct: targetPctInit,
    })
  }

  // Helper: when price changes on a SELL order with known entry, back-compute target %
  const syncTargetPctFromPrice = (priceStr: string, dialog: typeof orderLimitDialog) => {
    if (!dialog) return dialog
    const o = dialog.order
    const entryP = o.entry_price || 0
    if (o.action !== 'SELL' || entryP <= 0) return { ...dialog, price: priceStr }
    const p = parseFloat(priceStr)
    // Don't sync while user is mid-typing (ends with '.' or empty)
    if (!priceStr || priceStr.endsWith('.') || !p || p <= 0 || isNaN(p)) {
      return { ...dialog, price: priceStr }
    }
    const pct = ((p - entryP) / entryP) * 100
    // Allow -99% to 500% (covers loss-cutting and moonshot targets)
    if (pct >= -99 && pct <= 500) {
      return { ...dialog, price: priceStr, targetPct: pct.toFixed(1) }
    }
    return { ...dialog, price: priceStr, targetPct: '' }
  }

  const doModifyOrderFromDialog = async () => {
    if (!orderLimitDialog) return
    const price = parseFloat(orderLimitDialog.price)
    const qty = parseInt(orderLimitDialog.quantity) || 1
    const tgtPctRaw = orderLimitDialog.targetPct.trim()
    const tgtPctNum = tgtPctRaw === '' ? undefined : parseFloat(tgtPctRaw)
    const isSellOrder = orderLimitDialog.order.action === 'SELL'
    const minPct = isSellOrder && (orderLimitDialog.order.entry_price || 0) > 0 ? -99 : 0
    if (tgtPctNum != null && (isNaN(tgtPctNum) || tgtPctNum < minPct || tgtPctNum > 500)) {
      showToast(`Target % must be between ${minPct} and 500`, 'err'); return
    }
    if (!price || price <= 0) { showToast('Enter a valid price', 'err'); return }
    setPending(true)
    try {
      const order = orderLimitDialog.order
      // Only pass newQuantity when it actually changed — avoids unnecessary
      // cancel+replace on non-IBKR brokers (Tradier/Tastytrade) which is
      // expensive and risky (order cancelled then re-placed).
      const currentQty = order.qty || order.quantity || 1
      const qtyChanged = qty !== currentQty
      // For grouped orders, modify ALL constituent orders
      const orderIds: (number | string)[] = order._groupOrderIds ?? [order.order_id]
      const errors: string[] = []
      for (const oid of orderIds) {
        const result = await modifyOrderAction(
          { ...order, order_id: oid },
          price,
          qtyChanged ? qty : undefined,
          tgtPctNum,
        )
        if (result.status === 'error') {
          errors.push(result.message || `Order ${oid} failed`)
        } else {
          // ── Optimistic price/qty update — repaint in <1 frame ──────────
          // Previously only the Tastytrade replace case (new order_id) touched
          // local state, so an IBKR price-only modify sat on the OLD price
          // until the server round trip + WS push landed. Apply the new values
          // immediately for every broker; the WS reconciles against broker
          // truth on the next tick and wins if it disagrees.
          const idChanged =
            result.order_id && result.old_order_id &&
            String(result.order_id) !== String(result.old_order_id)
          const oldId = idChanged ? result.old_order_id : oid
          const newId = idChanged ? result.order_id : oid
          setOpenOrders(prev => prev.map(o =>
            String(o.order_id) === String(oldId)
              ? {
                  ...o,
                  order_id: newId,
                  ...(qtyChanged ? { quantity: qty, qty: qty } : {}),
                  limit_price: price,
                  lmt_price: price,
                }
              : o
          ))
        }
      }
      if (errors.length > 0) {
        showToast(errors.join('; '), 'err')
      } else {
        // For non-IBKR qty changes (cancel+replace), suppress the old order IDs
        // to prevent them from flickering back before the next poll picks up
        // the replacement order with its new ID.
        if (qtyChanged && order.broker && order.broker !== 'ibkr') {
          for (const oid of orderIds) orderSuppressRef.current.add(String(oid))
          // Use a per-order timeout instead of clearing ALL suppressions —
          // other operations may have their own active suppressions.
          setTimeout(() => {
            for (const oid of orderIds) orderSuppressRef.current.delete(String(oid))
          }, 5000)
        }
        const tgtNote = tgtPctNum != null ? ` · target ${tgtPctNum}%` : ''
        showToast(
          orderIds.length > 1
            ? `${orderIds.length} orders modified to $${price.toFixed(2)} × ${qty}${tgtNote}`
            : `Order modified to $${price.toFixed(2)} × ${qty}${tgtNote}`,
          'ok',
        )
        setOrderLimitDialog(null)
      }
    } catch (e: any) {
      showToast(e?.message || 'Modify failed', 'err')
    } finally { setPending(false) }
  }

  const startEditOrder = (o: OpenOrder) => {
    const price = o.limit_price || o.lmt_price || 0
    setEditingOrderId(o.order_id)
    setEditPrice(price > 0 ? price.toFixed(2) : '')
    setTimeout(() => editInputRef.current?.focus(), 50)
  }

  const cancelEdit = () => { setEditingOrderId(null); setEditPrice('') }

  const submitModify = async (orderId: number | string) => {
    const price = parseFloat(editPrice)
    if (!price || price <= 0) { showToast('Enter a valid price', 'err'); return }
    setPending(true)
    // ── Optimistic update: repaint immediately, don't wait for round-trip ──
    setOpenOrders(prev => prev.map(o =>
      String(o.order_id) === String(orderId)
        ? { ...o, limit_price: price, lmt_price: price }
        : o
    ))
    setEditingOrderId(null); setEditPrice('')
    try {
      // Find the order to get its broker field
      const order = openOrders.find(o => o.order_id === orderId)
      const result = await modifyOrderAction(
        { broker: order?.broker, order_id: orderId },
        price,
      )
      if (result.status === 'error') {
        // Revert optimistic update on failure
        if (order) {
          const origPrice = order.limit_price || order.lmt_price || 0
          setOpenOrders(prev => prev.map(o =>
            String(o.order_id) === String(orderId)
              ? { ...o, limit_price: origPrice, lmt_price: origPrice }
              : o
          ))
        }
        showToast(result.message || 'Modify rejected by broker', 'err')
      } else {
        // If cancel+replace returned a new ID, update local state
        if (result.order_id && result.old_order_id && String(result.order_id) !== String(orderId)) {
          setOpenOrders(prev => prev.map(o =>
            String(o.order_id) === String(orderId)
              ? { ...o, order_id: result.order_id, limit_price: price, lmt_price: price }
              : o
          ))
        }
        showToast(`Order #${result.order_id || orderId} → $${price.toFixed(2)}`, 'ok')
      }
    } catch (e: any) {
      // Revert optimistic on network error
      const order = openOrders.find(o => o.order_id === orderId)
      if (order) {
        const origPrice = order.limit_price || order.lmt_price || 0
        setOpenOrders(prev => prev.map(o =>
          String(o.order_id) === String(orderId)
            ? { ...o, limit_price: origPrice, lmt_price: origPrice }
            : o
        ))
      }
      showToast(e?.message || `Modify failed`, 'err')
    } finally { setPending(false) }
  }

  const enabled = !disabled && !pending

  // Consolidate SELL orders by trade_id+con_id into single display rows,
  // matching the same logic used on the Positions page. This ensures both
  // pages show the same number of working order rows for the same trade.
  const consolidatedOrders = useMemo(() => {
    const result: (OpenOrder & { _groupOrderIds?: (number | string)[]; _groupCount?: number })[] = []
    const sellGroups = new Map<string, OpenOrder[]>()
    const nonSellOrders: OpenOrder[] = []
    for (const o of openOrders) {
      if (o.action === 'SELL') {
        const key = `${o.trade_id || ''}:${o.con_id ?? o.symbol}`
        if (!sellGroups.has(key)) sellGroups.set(key, [])
        sellGroups.get(key)!.push(o)
      } else {
        nonSellOrders.push(o)
      }
    }
    for (const [, group] of sellGroups) {
      if (group.length === 1) {
        result.push(group[0])
      } else {
        const totalQty = group.reduce((s, o) => s + (o.qty || o.quantity || 0), 0)
        const merged = { ...group[0], qty: totalQty, quantity: totalQty }
        merged._groupOrderIds = group.map(o => o.order_id)
        merged._groupCount = group.length
        result.push(merged)
      }
    }
    result.push(...nonSellOrders)
    return result
  }, [openOrders])

  // Cancel a single order or all orders in a consolidated group.
  //
  // UX pattern: fire immediately for scalper-grade speed.  The order row is
  // optimistically removed so the UI reacts instantly, and the cancel request
  // is sent to the broker right away.  WebSocket remains the source of truth —
  // on a genuine broker rejection we restore the removed row(s) so the operator
  // never loses sight of a still-working order.
  const doCancelOrder = async (o: OpenOrder & { _groupOrderIds?: (number | string)[] }) => {
    const ids = o._groupOrderIds ?? [o.order_id]

    // Task 5: Guard — reject zero/null/opt-* order IDs before sending to broker.
    // A zero or synthetic ID means the order hasn't been confirmed by the broker
    // yet (e.g., optimistically injected order whose real ID hasn't arrived via WS).
    // Sending 0 to the backend produces "order_id required" from the cancel service
    // because 0 is falsy and many backends validate `if not order_id`.
    const validIds = ids.filter(id => {
      const s = String(id)
      // Reject: 0, "0", "null", "undefined", empty, or optimistic prefix "opt-"
      return id != null && s !== '0' && s !== 'null' && s !== 'undefined' && s !== '' && !s.startsWith('opt-')
    })
    if (validIds.length === 0) {
      showToast('Cannot cancel — order not yet confirmed by broker. Try again in a moment.', 'err')
      return
    }

    const idLabel = validIds.length > 1 ? `${validIds.length} orders` : `Order #${validIds[0]}`
    const idSet = new Set(validIds.map(String))

    // Snapshot the rows we're about to remove so we can restore on failure.
    const removed = openOrders.filter(x => idSet.has(String(x.order_id)))

    // Optimistically clear the row(s) immediately — instant feedback.
    setOpenOrders(prev => prev.filter(x => !idSet.has(String(x.order_id))))

    // Suppress WS from re-adding these orders until broker confirms cancel
    for (const id of idSet) orderSuppressRef.current.add(id)
    if (orderSuppressTimerRef.current) clearTimeout(orderSuppressTimerRef.current)
    orderSuppressTimerRef.current = setTimeout(() => { orderSuppressRef.current.clear() }, 3000)

    // NOTE: no setPending(true) — individual cancels shouldn't block other buttons.
    // Scalpers may cancel one order while simultaneously selling a position.
    try {
      for (const id of validIds) {
        // Find the order to get its broker field for routing
        const orderObj = removed.find(o => String(o.order_id) === String(id))
        await cancelOrderAction({ broker: orderObj?.broker, order_id: id })
      }
      showToast(`${idLabel} cancelled`, 'ok')
    } catch (e: any) {
      const msg: string = (e?.message || '') as string
      // 404 / "not found" means the order is already gone — treat as success.
      if (msg.includes('404') || msg.toLowerCase().includes('not found')) {
        showToast(`${idLabel} already gone`, 'ok')
      } else {
        // Genuine failure — clear suppression and restore the removed row(s)
        for (const id of idSet) orderSuppressRef.current.delete(id)
        setOpenOrders(prev => {
          const present = new Set(prev.map(x => String(x.order_id)))
          return [...prev, ...removed.filter(r => !present.has(String(r.order_id)))]
        })
        showToast(msg || 'Cancel failed', 'err')
      }
    }
  }

  // Panel sizing — grows to fit content, no fixed cap.
  // The outer page Row-4 has flexShrink:0 so this doesn't eat the chart area.
  // We show up to VISIBLE_ROWS before the table scrolls internally.
  const ROW_HEIGHT = 20
  const HEADER_HEIGHT = 22   // tighter header
  const PANEL_TITLE_HEIGHT = 28  // "Working Orders" / "Positions" label row
  const VISIBLE_ROWS = 3     // show 3 rows before internal scroll — compact but readable
  const TABLE_HEIGHT = HEADER_HEIGHT + VISIBLE_ROWS * ROW_HEIGHT  // ~82px per table
  const PANEL_HEIGHT = PANEL_TITLE_HEIGHT + TABLE_HEIGHT  // ~110px per panel

  const outerStyle: React.CSSProperties = horizontal
    ? {
        display: 'grid',
        gridTemplateColumns: '1fr 1fr',
        gap: 4,
        minHeight: PANEL_HEIGHT,  // guarantee the strip is always visible on any screen
        height: PANEL_HEIGHT,     // fixed height — prevents it from collapsing or growing
      }
    : {
        display: 'flex',
        flexDirection: 'column',
        gap: 4,
        height: '100%',
        minHeight: 0,
      }

  return (
    <div style={outerStyle}>

      {/* ═══ WORKING ORDERS ═══ */}
      <div style={{
        display: 'flex', flexDirection: 'column',
        background: 'linear-gradient(180deg, #0d1525 0%, #0b1120 100%)',
        border: '1px solid #1e293b', borderRadius: 10,
        overflow: 'hidden', flex: 1, minHeight: 0,
      }}>
        <div style={{
          padding: '3px 8px', borderBottom: '1px solid #1e293b',
          display: 'flex', alignItems: 'center', justifyContent: 'space-between',
          background: 'rgba(0,0,0,0.2)', flexShrink: 0,
        }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span style={{ fontSize: 9, fontWeight: 800, color: '#fbbf24', letterSpacing: '1.2px', textTransform: 'uppercase' }}>Working Orders</span>
            <span style={{
              background: consolidatedOrders.length > 0 ? 'rgba(251,191,36,0.15)' : 'rgba(255,255,255,0.05)',
              border: `1px solid ${consolidatedOrders.length > 0 ? 'rgba(251,191,36,0.3)' : '#1e293b'}`,
              color: consolidatedOrders.length > 0 ? '#fbbf24' : '#475569',
              borderRadius: 10, padding: '0px 6px', fontSize: 9, fontWeight: 700,
            }}>{consolidatedOrders.length}</span>
          </div>
          {consolidatedOrders.length > 0 && (
            <Btn onClick={doCancelAll} label="✕ Cancel All" tone="red" enabled={enabled} />
          )}
        </div>
        <div style={{ overflowY: 'auto', overflowX: 'auto', maxHeight: TABLE_HEIGHT, minHeight: 0 }}>
          <table style={{ width: '100%', borderCollapse: 'collapse', minWidth: 720, tableLayout: 'fixed' }}>
            <colgroup>
              <col style={{ width: '10%' }} />{/* Trade# */}
              <col style={{ width: '15%' }} />{/* Contract */}
              <col style={{ width: '8%' }} />{/* Action+Type */}
              <col style={{ width: '5%' }} />{/* Qty */}
              <col style={{ width: '6%' }} />{/* Entry */}
              <col style={{ width: '7%' }} />{/* Limit */}
              <col style={{ width: '6%' }} />{/* Bid */}
              <col style={{ width: '6%' }} />{/* Ask */}
              <col style={{ width: '8%' }} />{/* Status */}
              <col style={{ width: '4%' }} />{/* Brk */}
              <col style={{ width: '15%' }} />{/* Actions */}
            </colgroup>
            <thead>
              <tr>
                <th style={th}>Trade#</th>
                <th style={th}>Contract</th>
                <th style={th}>Action</th>
                {/* Type merged into Action cell — col removed */}
                <th style={th}>Qty</th>
                <th style={thR}>Entry</th>
                <th style={thR}>Limit</th>
                <th style={thR}>Bid</th>
                <th style={thR}>Ask</th>
                <th style={th}>Status</th>
                <th style={th}>Brk</th>
                <th style={{ ...th, textAlign: 'center' }}>Actions</th>
              </tr>
            </thead>
            <tbody>
              {consolidatedOrders.length === 0 && (
                <tr><td colSpan={11} style={{ ...td, color: '#334155', textAlign: 'center', padding: '8px 8px' }}>No working orders</td></tr>
              )}
              {consolidatedOrders.map((o) => {
                const entryPrice = o.entry_price || 0
                const limitPrice = o.limit_price || o.lmt_price || 0
                const orderQty = o.qty || o.quantity || 0
                const filledQty = o.filled_qty || 0
                const remainingQty = Math.max(0, orderQty - filledQty)
                const isPartial = filledQty > 0 && remainingQty > 0
                const isBuy = o.action === 'BUY'
                const matchedPos = o.action === 'SELL' && o.con_id ? positions.find(p => p.con_id === o.con_id) : null
                const isGroup = (o._groupCount ?? 1) > 1
                return (
                  <tr key={o.order_id} style={{ borderLeft: `3px solid ${isBuy ? 'rgba(74,222,128,0.5)' : 'rgba(248,113,113,0.5)'}` }}>
                    <td style={{ ...td, overflow: 'visible', whiteSpace: 'nowrap' }}
                        title={`Trade ${matchedPos?.trade_id || o.trade_id || o.order_id} · #${matchedPos?.session_trade_num || o.session_trade_num || ''}`}>
                      <TradeRefBadge 
                        tradeId={matchedPos?.trade_id || o.trade_id || (o.order_id ? String(o.order_id) : undefined)}
                        sessionTradeNum={matchedPos?.session_trade_num || o.session_trade_num || undefined}
                        tiny
                      />
                    </td>
                    <td style={{ ...td, color: (o as any).is_spread ? '#c084fc' : '#7dd3fc', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }} title={(o as any).is_spread ? `${((o as any).spread_type || 'spread').replace(/_/g,' ').toUpperCase()} | ${o.local_symbol || ''} | Credit: $${(o as any).entry_price?.toFixed(2) || '?'} | Limit: $${o.lmt_price?.toFixed(2) || '?'} | ${o.symbol || o.underlying || ''}` : undefined}>
                      <span style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                        {fmtContract(o.right && o.strike ? undefined : o.local_symbol, o.right && o.strike ? `${o.symbol || o.underlying || '?'} ${String(o.right).charAt(0).toUpperCase()}${Math.round(Number(o.strike))}` : o.symbol)}
                        {onEyeClick && o.strike && o.right && (
                          <button
                            onClick={() => {
                              const r = String(o.right ?? '').toUpperCase().charAt(0)
                              onEyeClick({
                                symbol: o.symbol ?? o.underlying ?? '',
                                strike: Number(o.strike),
                                right: (r === 'C' ? 'C' : 'P') as 'C' | 'P',
                                bid: o.bid ?? null,
                                ask: o.ask ?? null,
                                delta: null,
                              })
                            }}
                            title={`Open option chart for ${o.symbol} ${String(o.right ?? '').toUpperCase().charAt(0) === 'C' ? 'CALL' : 'PUT'} ${o.strike}`}
                            style={{
                              background: 'none', border: 'none', cursor: 'pointer',
                              color: '#38bdf8', padding: '0 2px', fontSize: 11,
                              opacity: 0.8, lineHeight: 1, flexShrink: 0,
                            }}
                          >👁</button>
                        )}
                      </span>
                    </td>
                    <td style={{ ...td, color: isBuy ? '#4ade80' : '#f87171', fontWeight: 800 }}>
                      {o.action}
                      <span style={{ color: '#475569', fontSize: 8, fontWeight: 500, marginLeft: 3 }}>
                        {(o.order_type || 'LMT').toUpperCase()}
                      </span>
                      {isGroup && (
                        <span style={{ color: '#64748b', fontSize: 9 }} title={`${o._groupCount} sell orders consolidated`}> ({o._groupCount})</span>
                      )}
                    </td>
                    {/* Type column removed — merged into Action above */}
                    <td style={{ ...td, color: isPartial ? '#fbbf24' : '#e2e8f0', fontWeight: isPartial ? 700 : 400 }}>
                      {isPartial ? (
                        <span title={`${filledQty} filled of ${orderQty} — ${remainingQty} working`}>
                          x{remainingQty}
                          <span style={{ color: '#64748b', fontSize: 9, fontWeight: 600, marginLeft: 3 }}>
                            ({filledQty}/{orderQty})
                          </span>
                        </span>
                      ) : (
                        <>x{orderQty}</>
                      )}
                    </td>
                    <td style={{ ...td, color: '#94a3b8', textAlign: 'right' }}
                        title={(o.order_type || '').toUpperCase() === 'MKT' && entryPrice <= 0
                          ? 'Market order — fill price shown after execution'
                          : undefined}>
                      {entryPrice > 0
                        ? fmt(entryPrice)
                        : (o.order_type || '').toUpperCase() === 'MKT'
                          ? <span style={{ color: '#475569', fontSize: 9 }}>MKT</span>
                          : '—'}
                    </td>
                    <td style={{ ...td, color: '#fbbf24', fontWeight: 700, textAlign: 'right' }}>
                      {editingOrderId === o.order_id ? (
                        <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                          <input
                            ref={editInputRef}
                            type="number" min="0.01" step="0.05"
                            value={editPrice}
                            onChange={(e) => setEditPrice(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') submitModify(o.order_id)
                              if (e.key === 'Escape') cancelEdit()
                            }}
                            style={{
                              width: 58, padding: '2px 4px',
                              background: 'rgba(201,168,76,0.08)',
                              border: '1px solid rgba(201,168,76,0.4)',
                              borderRadius: 3, color: '#c9a84c',
                              fontSize: 10, fontFamily: MONO, outline: 'none', textAlign: 'right',
                            }}
                          />
                          <Btn onClick={() => submitModify(o.order_id)} label="OK" tone="gold" enabled={!pending} />
                          <button type="button" onClick={cancelEdit} style={{
                            padding: '1px 4px', borderRadius: 3, border: '1px solid #1e293b',
                            background: 'transparent', color: '#64748b', fontSize: 9, cursor: 'pointer', fontFamily: MONO,
                          }}>X</button>
                        </div>
                      ) : (
                        <span
                          onClick={() => enabled && startEditOrder(o)}
                          style={{ cursor: enabled ? 'pointer' : 'default', borderBottom: enabled ? '1px dashed rgba(201,168,76,0.4)' : 'none' }}
                          title={isGroup ? `Modify ${o._groupCount} orders` : 'Click to modify'}
                        >
                          {limitPrice > 0
                            ? fmtRaw(limitPrice)
                            : (o.order_type || '').toUpperCase() === 'MKT'
                              ? <span style={{ color: '#475569', fontSize: 9 }}>MKT</span>
                              : '—'}
                        </span>
                      )}
                    </td>
                    <td style={{ ...tdPrice, color: '#86efac' }}>{fmtRaw(o.bid)}</td>
                    <td style={{ ...tdPrice, color: '#fca5a5' }}>{fmtRaw(o.ask)}</td>
                    <td style={{ ...td, color: '#64748b' }}>{o.status ? o.status.charAt(0).toUpperCase() + o.status.slice(1) : '—'}</td>
                    <td style={{ ...td, color: '#c9a84c', fontWeight: 700, fontSize: 9, letterSpacing: '0.3px' }}>{brokerBadge(o.broker)}</td>
                    <td style={{ ...td, textAlign: 'center', overflow: 'visible' }}>
                      <div style={{ display: 'flex', gap: 3, justifyContent: 'center' }}>
                        <Btn onClick={() => openOrderLimitDialog(o)} label="Modify" tone="gold" enabled={enabled} />
                        <Btn onClick={() => doCancelOrder(o)} label={isGroup ? `✕ Cancel (${o._groupCount})` : 'Cancel'} tone="red" enabled={enabled} />
                      </div>
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      </div>

      {/* ═══ OPEN POSITIONS ═══ */}
      <div style={{
        display: 'flex', flexDirection: 'column',
        background: 'linear-gradient(180deg, #0d1525 0%, #0b1120 100%)',
        border: '1px solid #1e293b', borderRadius: 10,
        overflow: 'hidden', flex: 1, minHeight: 0,
      }}>
        <div style={{
          padding: '3px 8px', borderBottom: '1px solid #1e293b',
          display: 'flex', alignItems: 'center', justifyContent: 'space-between',
          background: 'rgba(0,0,0,0.2)', flexShrink: 0,
        }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span style={{ fontSize: 9, fontWeight: 800, color: '#4ade80', letterSpacing: '1.2px', textTransform: 'uppercase' }}>Positions</span>
            <span style={{
              background: positions.length > 0 ? 'rgba(74,222,128,0.15)' : 'rgba(255,255,255,0.05)',
              border: `1px solid ${positions.length > 0 ? 'rgba(74,222,128,0.3)' : '#1e293b'}`,
              color: positions.length > 0 ? '#4ade80' : '#475569',
              borderRadius: 10, padding: '0px 6px', fontSize: 9, fontWeight: 700,
            }}>{positions.length}</span>
          </div>
          {positions.length > 0 && (
            <Btn onClick={doFlattenAll} label="⚡ Flatten All" tone="red" enabled={enabled} />
          )}
        </div>
        <div style={{ overflowY: 'auto', overflowX: 'auto', maxHeight: TABLE_HEIGHT, minHeight: 0 }}>
          <table style={{ width: '100%', borderCollapse: 'collapse', minWidth: 680, tableLayout: 'fixed' }}>
            <colgroup>
              <col style={{ width: '10%' }} />{/* Trade# */}
              <col style={{ width: '14%' }} />{/* Contract */}
              <col style={{ width: '4%' }} />{/* Qty */}
              <col style={{ width: '6%' }} />{/* Entry */}
              <col style={{ width: '6%' }} />{/* Limit */}
              <col style={{ width: '7%' }} />{/* Δ Target */}
              <col style={{ width: '6%' }} />{/* Bid */}
              <col style={{ width: '6%' }} />{/* Ask */}
              <col style={{ width: '6%' }} />{/* P/L% */}
              <col style={{ width: '9%' }} />{/* P/L$ */}
              <col style={{ width: '16%' }} />{/* Actions — wider so buttons fit */}
            </colgroup>
            <thead>
              <tr>
                <th style={th}>Trade#</th>
                <th style={th}>Contract</th>
                <th style={thR}>Qty</th>
                <th style={thR}>Entry</th>
                <th style={thR} title="Working SELL limit currently active at the broker">Limit</th>
                <th style={thR} title="Distance from entry to working sell limit">Δ Tgt</th>
                <th style={thR}>Bid</th>
                <th style={thR}>Ask</th>
                <th style={thR}>P/L%</th>
                <th style={thR}>P/L$</th>
                <th style={{ ...th, textAlign: 'center' }}>Actions</th>
              </tr>
            </thead>
            <tbody>
              {positions.length === 0 && (
                <tr><td colSpan={11} style={{ ...td, color: '#334155', textAlign: 'center', padding: '8px 8px' }}>No open positions</td></tr>
              )}
              {positions.map((p) => {
                // Prefer normalized fields, fall back to legacy aliases
                const entryPrice = p.entry_price ?? p.entry_per_contract ?? 0
                const markPrice = p.mark_price ?? p.current_price ?? 0
                const pnlDollars = p.unrealized_pnl_dollars ?? p.pnl_total ?? null
                // unrealized_pnl_percent from normalizer is already in percent units (e.g. 8.1)
                const pnlPct = p.unrealized_pnl_percent ?? p.pnl_percent
                  ?? (entryPrice > 0 && markPrice > 0
                      ? ((markPrice - entryPrice) / entryPrice * 100)
                      : null)
                const contractLabel = (p.option_right || p.right) && p.strike
                  ? `${p.symbol ?? p.underlying ?? '?'} ${String(p.option_right || p.right).charAt(0).toUpperCase()}${Math.round(Number(p.strike))}`
                  : (p.contract_symbol ?? p.local_symbol ?? `${p.symbol ?? p.underlying ?? ''}`)
                // exit_order_price is the authoritative working sell limit from normalizer
                const workingLimitPrice = p.exit_order_price
                  ?? (consolidatedOrders.find(o => o.action === 'SELL' && o.con_id === p.con_id)
                      ? (consolidatedOrders.find(o => o.action === 'SELL' && o.con_id === p.con_id)!.limit_price
                        ?? consolidatedOrders.find(o => o.action === 'SELL' && o.con_id === p.con_id)!.lmt_price
                        ?? 0)
                      : 0)
                const pnlColor = pnlDollars != null ? (pnlDollars >= 0 ? '#4ade80' : '#f87171') : '#94a3b8'
                const pctColor = pnlPct != null ? (pnlPct >= 0 ? '#4ade80' : '#f87171') : '#94a3b8'
                const hasInvariantError = p.invariants_passed === false
                // Honour the backend's exit capability. This panel used to enable
                // both buttons purely on `!disabled && !pending`, ignoring
                // can_limit_exit / can_market_exit that the normalizer has always
                // emitted (PositionsPage already respects them). So an IBKR CRYPTO
                // row such as SOL.USD, which the options-shaped order path cannot
                // route, showed a live-looking SELL button that could not work.
                const blockedReason = p.exit_blocked_reason ?? (p.policy_violation ? 'POLICY_VIOLATION' : null)
                const canLimit = (p.can_limit_exit ?? true) && enabled
                const canMarket = (p.can_market_exit ?? true) && enabled
                const blockedTitle = blockedReason?.startsWith('UNSUPPORTED_INSTRUMENT')
                  ? `${p.asset_type ?? p.sec_type ?? 'This instrument'} is not traded by Intellect. `
                    + 'It is shown for visibility only — close it in your broker platform.'
                  : blockedReason === 'POLICY_VIOLATION'
                    ? 'Exits are blocked while this position is flagged for investigation.'
                    : blockedReason === 'BROKER_DISCONNECTED'
                      ? 'No broker session — reconnect before placing an exit.'
                      : undefined
                return (
                  <tr key={p.con_id} style={{ borderLeft: `3px solid ${hasInvariantError ? 'rgba(251,191,36,0.7)' : 'rgba(74,222,128,0.5)'}` }}>
                    <td style={{ ...td, overflow: 'visible', whiteSpace: 'nowrap' }}
                        title={`Trade ${p.trade_id} · #${p.session_trade_num || ''}`}>
                      <TradeRefBadge 
                        tradeId={p.trade_id || undefined}
                        sessionTradeNum={p.session_trade_num || undefined}
                        tiny
                      />
                    </td>
                    <td style={{ ...td, color: '#7dd3fc', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>
                      <span style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                        {fmtContract(contractLabel, `${p.symbol ?? p.underlying ?? ''}`)}
                        {onEyeClick && p.strike != null && Number(p.strike) > 0 && (p.option_right || p.right) && (
                          <button
                            onClick={() => {
                              const r = String(p.option_right ?? p.right ?? '').toUpperCase().charAt(0)
                              onEyeClick({
                                symbol: p.symbol ?? p.underlying ?? '',
                                strike: Number(p.strike),
                                right: (r === 'C' ? 'C' : 'P') as 'C' | 'P',
                                bid: p.bid ?? null,
                                ask: p.ask ?? null,
                                delta: null,
                              })
                            }}
                            title={`Open option chart for ${p.symbol} ${String(p.option_right ?? p.right ?? '').toUpperCase().charAt(0) === 'C' ? 'CALL' : 'PUT'} ${p.strike}`}
                            style={{
                              background: 'none', border: 'none', cursor: 'pointer',
                              color: '#38bdf8', padding: '0 2px', fontSize: 11,
                              opacity: 0.8, lineHeight: 1, flexShrink: 0,
                            }}
                          >
                            👁
                          </button>
                        )}
                      </span>
                    </td>
                    <td style={{ ...td, color: '#4ade80', fontWeight: 700, textAlign: 'right' }}>
                      ×{Math.abs(p.quantity)}
                      {/* Coverage indicator: amber badge when any contracts are uncovered */}
                      {(p.uncovered_qty != null && p.uncovered_qty > 0) && (
                        <span
                          title={`${p.uncovered_qty} contract${p.uncovered_qty > 1 ? 's' : ''} uncovered — no active SELL order protecting them`}
                          style={{
                            display: 'block', fontSize: 8, color: '#fbbf24', fontWeight: 800,
                            letterSpacing: '0.2px', marginTop: 1, cursor: 'help',
                          }}>
                          ⚠ {p.uncovered_qty} open
                        </span>
                      )}
                    </td>
                    <td style={{ ...td, color: '#94a3b8', textAlign: 'right' }}>{fmt(entryPrice || undefined)}</td>
                    <td style={{ ...td, color: '#fbbf24', fontWeight: 700, textAlign: 'right' }}>
                      {workingLimitPrice > 0 ? fmtRaw(workingLimitPrice) : '—'}
                    </td>
                    <td style={{ ...td, color: '#c9a84c', textAlign: 'right' }}>
                      {workingLimitPrice > 0 && entryPrice > 0
                        ? (() => {
                            const actualPct = (workingLimitPrice - entryPrice) / entryPrice * 100
                            const color = actualPct >= 0 ? '#4ade80' : '#f87171'
                            return (
                              <span style={{ color, fontWeight: 700 }}>
                                {actualPct >= 0 ? '+' : ''}{actualPct.toFixed(1)}%
                              </span>
                            )
                          })()
                        : p.target_missing_reason
                          ? <span style={{ color: '#475569', fontSize: 9 }} title={p.target_missing_reason}>—</span>
                          : <span style={{ color: '#334155' }}>—</span>}
                    </td>
                    <td
                      style={{ ...tdPrice, color: staleQuoteLabel(p) ? '#94a3b8' : '#86efac' }}
                      title={staleQuoteLabel(p)
                        ? `Price not updated for ${p.quote_age_sec != null ? Math.round(p.quote_age_sec) + 's' : 'an unknown time'} (source: ${p.quote_source ?? 'unknown'}). P/L uses this old price.`
                        : undefined}
                    >
                      {fmtRaw(p.bid)}
                      {staleQuoteLabel(p) && (
                        <span
                          role="status"
                          style={{ display: 'block', fontSize: 9, fontWeight: 700, color: '#fbbf24' }}
                        >
                          {staleQuoteLabel(p)}
                        </span>
                      )}
                    </td>
                    <td style={{ ...tdPrice, color: '#fca5a5' }}>{fmtRaw(p.ask)}</td>
                    <td style={{ ...td, color: pctColor, fontWeight: 700, textAlign: 'right' }}>
                      {pnlPct != null ? `${pnlPct >= 0 ? '+' : ''}${pnlPct.toFixed(1)}%` : '—'}
                    </td>
                    <td style={{ ...td, color: pnlColor, fontWeight: 700, textAlign: 'right' }}>
                      {pnlDollars != null ? (
                        <div>
                          <div>{`${pnlDollars >= 0 ? '+' : ''}$${Math.abs(pnlDollars).toFixed(2)}`}</div>
                          {/* P/L velocity — $/min since this position was first seen */}
                          {(() => {
                            const entryMs = posEntryTimesRef.current.get(p.con_id)
                            const minHeld = entryMs != null ? (nowMs - entryMs) / 60_000 : null
                            if (minHeld == null || minHeld < 0.5 || pnlDollars == null) return null
                            const velocity = pnlDollars / minHeld  // $/min
                            const vColor = velocity >= 0 ? 'rgba(74,222,128,0.65)' : 'rgba(248,113,113,0.65)'
                            const minLabel = minHeld >= 60
                              ? `${(minHeld / 60).toFixed(1)}h`
                              : `${minHeld.toFixed(0)}m`
                            return (
                              <div style={{ fontSize: 8, color: vColor, fontWeight: 700, fontFamily: MONO, marginTop: 1 }}
                                   title={`P/L velocity: ${velocity >= 0 ? '+' : ''}$${velocity.toFixed(1)}/min over ${minLabel}`}>
                                {velocity >= 0 ? '+' : ''}${Math.abs(velocity).toFixed(1)}/m
                              </div>
                            )
                          })()}
                        </div>
                      ) : '—'}
                    </td>
                    {/* Brk column removed from positions — shown in working orders already */}
                    <td style={{ ...td, textAlign: 'center', overflow: 'visible' }}>
                      <div style={{ display: 'flex', gap: 2, justifyContent: 'center', alignItems: 'center' }} title={blockedTitle}>
                        {canLimit && entryPrice > 0 && ([5, 10, 25] as const).map((pct) => {
                          const rawTarget = entryPrice * (1 + pct / 100)
                          const targetP = Math.round(rawTarget * 100) / 100
                          return (
                            <button
                              key={pct}
                              type="button"
                              title={`Set target +${pct}% → $${targetP.toFixed(2)}`}
                              onClick={async () => {
                                try {
                                  await limitSellAction(p as any, targetP)
                                  showToast(`Target set +${pct}% → $${targetP.toFixed(2)}`, 'ok')
                                } catch (e: any) {
                                  showToast(e?.message || `Target set failed`, 'err')
                                }
                              }}
                              style={{
                                padding: '1px 4px', borderRadius: 3, border: 'none',
                                background: pct === 25
                                  ? 'rgba(201,168,76,0.18)'
                                  : pct === 10
                                    ? 'rgba(74,222,128,0.12)'
                                    : 'rgba(148,163,184,0.10)',
                                color: pct === 25 ? '#c9a84c' : pct === 10 ? '#4ade80' : '#94a3b8',
                                fontSize: 7, fontFamily: MONO, fontWeight: 800,
                                cursor: 'pointer', letterSpacing: '0.2px',
                                lineHeight: '12px',
                              }}
                            >+{pct}%</button>
                          )
                        })}
                        <Btn onClick={() => openLimitDialog(p)} label="Lmt" tone="blue" enabled={canLimit} />
                        <Btn onClick={() => doEmergencySell(p)} label="Sell" tone="red" enabled={canMarket} />
                        {blockedTitle && (
                          <span aria-label={blockedTitle} style={{ color: '#94a3b8', fontSize: 10, cursor: 'help' }}>ⓘ</span>
                        )}
                      </div>
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      </div>

      {/* ═══ LIMIT SELL DIALOG ═══ */}
      {limitDialog && (
        <div
          style={{
            position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.75)',
            display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 10000,
          }}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setLimitDialog(null)
          }}
        >
          <form
            onSubmit={(e) => { e.preventDefault(); doLimitSell() }}
            className="panel"
            style={{ minWidth: 360, maxWidth: 440, padding: 20, fontFamily: MONO }}
            onMouseDown={(e) => e.stopPropagation()}
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); setLimitDialog(null) } }}
          >
            {/* Header */}
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 14, paddingBottom: 10, borderBottom: '1px solid var(--border-panel)' }}>
              <span style={{ fontWeight: 800, fontSize: 13, color: '#7dd3fc', letterSpacing: '1px' }}>LIMIT SELL</span>
              <button type="button" onClick={() => setLimitDialog(null)} style={{ background: 'none', border: 'none', color: 'var(--text-muted)', cursor: 'pointer', fontSize: 18, lineHeight: 1, padding: '0 2px' }}>✕</button>
            </div>

            {/* Position info */}
            <div style={{ fontSize: 12, color: 'var(--text-primary)', fontWeight: 700, marginBottom: 4 }}>
              {fmtContract(limitDialog.pos.contract_symbol ?? limitDialog.pos.local_symbol, String(limitDialog.pos.symbol ?? limitDialog.pos.underlying ?? ''))} ×{Math.abs(limitDialog.pos.quantity)}
            </div>

            {/* Entry / Bid / Ask reference */}
            <div style={{ display: 'flex', gap: 16, fontSize: 11, marginBottom: 14, padding: '6px 10px', background: 'rgba(255,255,255,0.03)', borderRadius: 6, border: '1px solid rgba(255,255,255,0.06)' }}>
              <span style={{ color: 'var(--text-muted)' }}>Entry: <span style={{ color: 'var(--text-primary)', fontWeight: 700 }}>{fmt(limitDialog.pos.entry_price ?? limitDialog.pos.entry_per_contract)}</span></span>
              <span style={{ color: 'var(--text-muted)' }}>Bid: <span style={{ color: '#86efac', fontWeight: 700 }}>{fmtRaw(limitDialog.pos.bid)}</span></span>
              <span style={{ color: 'var(--text-muted)' }}>Ask: <span style={{ color: '#fca5a5', fontWeight: 700 }}>{fmtRaw(limitDialog.pos.ask)}</span></span>
              {/* Quick-set buttons */}
              {limitDialog.pos.bid != null && limitDialog.pos.bid > 0 && (
                <button type="button"
                  onClick={() => setLimitDialog({ ...limitDialog, price: limitDialog.pos.bid!.toFixed(2) })}
                  style={{ marginLeft: 'auto', padding: '2px 8px', borderRadius: 4, border: '1px solid rgba(134,239,172,0.35)', background: 'rgba(134,239,172,0.08)', color: '#86efac', fontSize: 9, fontWeight: 700, cursor: 'pointer', fontFamily: MONO }}>
                  USE BID
                </button>
              )}
              {limitDialog.pos.ask != null && limitDialog.pos.ask > 0 && (
                <button type="button"
                  onClick={() => setLimitDialog({ ...limitDialog, price: limitDialog.pos.ask!.toFixed(2) })}
                  style={{ padding: '2px 8px', borderRadius: 4, border: '1px solid rgba(252,165,165,0.35)', background: 'rgba(252,165,165,0.08)', color: '#fca5a5', fontSize: 9, fontWeight: 700, cursor: 'pointer', fontFamily: MONO }}>
                  USE ASK
                </button>
              )}
            </div>

            {/* Price input with +/- buttons */}
            <div style={{ marginBottom: 16 }}>
              <div style={{ fontSize: 9, color: 'var(--text-muted)', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 6 }}>Limit Price</div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <button type="button"
                  onClick={() => {
                    const v = parseFloat(limitDialog.price) || 0
                    const step = v >= 20 ? 0.25 : v >= 5 ? 0.10 : 0.05
                    setLimitDialog({ ...limitDialog, price: Math.max(0.05, v - step).toFixed(2) })
                  }}
                  style={{ width: 36, height: 44, borderRadius: 6, border: '1px solid rgba(125,211,252,0.35)', background: 'rgba(125,211,252,0.08)', color: '#7dd3fc', fontSize: 20, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>
                  −
                </button>
                <input
                  type="text"
                  inputMode="decimal"
                  value={limitDialog.price}
                  onChange={(e) => {
                    const raw = e.target.value.replace(/[^0-9.]/g, '')
                    setLimitDialog({ ...limitDialog, price: raw })
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') { e.preventDefault(); doLimitSell() }
                    if (e.key === 'Escape') { e.preventDefault(); setLimitDialog(null) }
                    if (e.key === 'ArrowUp') {
                      e.preventDefault()
                      const v = parseFloat(limitDialog.price) || 0
                      const step = v >= 20 ? 0.25 : v >= 5 ? 0.10 : 0.05
                      setLimitDialog({ ...limitDialog, price: (v + step).toFixed(2) })
                    }
                    if (e.key === 'ArrowDown') {
                      e.preventDefault()
                      const v = parseFloat(limitDialog.price) || 0
                      const step = v >= 20 ? 0.25 : v >= 5 ? 0.10 : 0.05
                      setLimitDialog({ ...limitDialog, price: Math.max(0.05, v - step).toFixed(2) })
                    }
                  }}
                  onFocus={(e) => e.target.select()}
                  autoFocus
                  style={{
                    flex: 1, padding: '10px 12px', background: 'rgba(125,211,252,0.06)',
                    border: '1px solid rgba(125,211,252,0.4)', borderRadius: 6,
                    color: '#7dd3fc', fontSize: 20, fontFamily: MONO, fontWeight: 800,
                    outline: 'none', textAlign: 'center', boxSizing: 'border-box',
                  }}
                />
                <button type="button"
                  onClick={() => {
                    const v = parseFloat(limitDialog.price) || 0
                    const step = v >= 20 ? 0.25 : v >= 5 ? 0.10 : 0.05
                    setLimitDialog({ ...limitDialog, price: (v + step).toFixed(2) })
                  }}
                  style={{ width: 36, height: 44, borderRadius: 6, border: '1px solid rgba(125,211,252,0.35)', background: 'rgba(125,211,252,0.08)', color: '#7dd3fc', fontSize: 20, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>
                  +
                </button>
              </div>
              <div style={{ fontSize: 9, color: '#475569', marginTop: 5, textAlign: 'center' }}>
                ↑↓ arrow keys · Enter to confirm · Esc to cancel
              </div>
            </div>

            {/* Live P/L preview at the typed sell price */}
            {(() => {
              const pos = limitDialog.pos
              const entryP = pos.entry_price ?? pos.entry_per_contract ?? 0
              const sellP = parseFloat(limitDialog.price) || 0
              const qtyAbs = Math.abs(pos.quantity || 0)
              if (entryP <= 0 || sellP <= 0 || qtyAbs <= 0) return null
              const mult = pos.multiplier ?? 100
              const dollars = (sellP - entryP) * qtyAbs * mult
              const pct = ((sellP - entryP) / entryP) * 100
              const positive = dollars >= 0
              const c = positive ? '#4ade80' : '#f87171'
              return (
                <div style={{
                  marginBottom: 16, padding: '8px 12px',
                  background: positive ? 'rgba(74,222,128,0.06)' : 'rgba(248,113,113,0.06)',
                  border: `1px solid ${positive ? 'rgba(74,222,128,0.28)' : 'rgba(248,113,113,0.28)'}`,
                  borderRadius: 6,
                  display: 'flex', alignItems: 'center', justifyContent: 'space-between',
                }}>
                  <span style={{ fontSize: 9, color: 'var(--text-muted)', fontWeight: 700, textTransform: 'uppercase' }}>
                    P/L if filled
                  </span>
                  <div style={{ display: 'flex', alignItems: 'baseline', gap: 8 }}>
                    <span style={{ fontSize: 11, color: c, fontWeight: 700, fontFamily: MONO }}>
                      {pct >= 0 ? '+' : ''}{pct.toFixed(1)}%
                    </span>
                    <span style={{ fontSize: 16, color: c, fontWeight: 900, fontFamily: MONO }}>
                      {dollars >= 0 ? '+' : '−'}${Math.abs(dollars).toLocaleString('en-US', { maximumFractionDigits: 0 })}
                    </span>
                  </div>
                </div>
              )
            })()}

            {/* Actions */}
            <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
              <button type="button" onClick={() => setLimitDialog(null)} style={{
                padding: '8px 18px', borderRadius: 6, border: '1px solid var(--border-panel)',
                background: 'transparent', color: 'var(--text-muted)', fontWeight: 600, fontSize: 12, cursor: 'pointer', fontFamily: MONO,
              }}>Cancel</button>
              <button type="submit" disabled={pending} style={{
                padding: '8px 20px', borderRadius: 6,
                border: '1px solid rgba(125,211,252,0.5)',
                background: pending ? 'rgba(125,211,252,0.05)' : 'rgba(125,211,252,0.15)',
                color: pending ? '#64748b' : '#7dd3fc', fontWeight: 700, fontSize: 12,
                cursor: pending ? 'not-allowed' : 'pointer', fontFamily: MONO,
                opacity: pending ? 0.6 : 1,
              }}>{pending ? 'Placing...' : 'Place Limit Sell'}</button>
            </div>
          </form>
        </div>
      )}

      {/* ═══ ORDER LIMIT MODIFY DIALOG — Redesigned ═══ */}
      {orderLimitDialog && (() => {
        // Use live order data from openOrders (updates via WS every 250ms)
        // so bid/ask buttons reflect real-time prices, not stale snapshot.
        const liveOrder = openOrders.find(ord => ord.order_id === orderLimitDialog.order.order_id)
        const o = liveOrder ?? orderLimitDialog.order
        const currentPrice = o.limit_price || o.lmt_price || 0
        const currentQty = o.qty || o.quantity || 1
        const newPrice = parseFloat(orderLimitDialog.price) || 0
        const newQty = parseInt(orderLimitDialog.quantity) || 1
        // Resolve multiplier from the order's underlying symbol so cost is
        // accurate for ES (50), MES (5), NQ (20), SPX (100), etc.
        // `o.underlying` carries the root symbol (e.g. "ES"); `o.symbol` may be
        // a full local symbol like "E1CM6 P7575" which doesn't match the lookup.
        const multiplier = getMultiplier(o.underlying || o.symbol || '')
        const totalCost = newPrice * newQty * multiplier
        const priceChanged = Math.abs(newPrice - currentPrice) > 0.001
        const qtyChanged = newQty !== currentQty
        const isBuy = o.action === 'BUY'
        const actionColor = isBuy ? '#4ade80' : '#f87171'
        const step = newPrice >= 20 ? 0.25 : newPrice >= 5 ? 0.10 : 0.05
        return (
        <div
          style={{
            position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.82)',
            display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 10000,
            backdropFilter: 'blur(4px)',
          }}
          onMouseDown={(e) => { if (e.target === e.currentTarget) setOrderLimitDialog(null) }}
        >
          <form
            onSubmit={(e) => { e.preventDefault(); doModifyOrderFromDialog() }}
            style={{
              width: 400,
              background: 'linear-gradient(180deg, #0d1a2e 0%, #080f1c 100%)',
              border: '1px solid rgba(201,168,76,0.35)',
              borderRadius: 14, overflow: 'hidden', fontFamily: MONO,
              boxShadow: '0 24px 60px rgba(0,0,0,0.6)',
            }}
            onMouseDown={(e) => e.stopPropagation()}
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); setOrderLimitDialog(null) } }}
          >
            {/* Header */}
            <div style={{
              padding: '14px 18px 12px', borderBottom: '1px solid rgba(201,168,76,0.15)',
              background: 'rgba(201,168,76,0.04)',
              display: 'flex', alignItems: 'center', justifyContent: 'space-between',
            }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                <span style={{ fontSize: 11, fontWeight: 900, color: '#c9a84c', letterSpacing: '1.5px', textTransform: 'uppercase' }}>✏ Modify Order</span>
                {qtyChanged && (
                  <span style={{ fontSize: 8, fontWeight: 700, color: '#fbbf24', background: 'rgba(251,191,36,0.12)', border: '1px solid rgba(251,191,36,0.3)', borderRadius: 3, padding: '1px 5px' }}>
                    ⚡ CANCEL + REPLACE
                  </span>
                )}
              </div>
              <button type="button" onClick={() => setOrderLimitDialog(null)} style={{
                background: 'rgba(255,255,255,0.05)', border: '1px solid rgba(255,255,255,0.1)',
                borderRadius: 6, color: '#64748b', cursor: 'pointer',
                width: 26, height: 26, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 14, fontWeight: 700,
              }}>✕</button>
            </div>

            <div style={{ padding: '14px 18px' }}>
              {/* Order Info Card */}
              <div style={{
                background: `${actionColor}08`, border: `1px solid ${actionColor}22`,
                borderRadius: 8, padding: '10px 12px', marginBottom: 12,
                display: 'flex', alignItems: 'center', justifyContent: 'space-between',
              }}>
                <div>
                  <div style={{ fontSize: 13, fontWeight: 800, color: actionColor }}>{o.action} {fmtContract(o.right && o.strike ? undefined : o.local_symbol, o.right && o.strike ? `${o.symbol || o.underlying || '?'} ${String(o.right).charAt(0).toUpperCase()}${Math.round(Number(o.strike))}` : o.symbol)}</div>
                  <div style={{ fontSize: 9, color: '#64748b', marginTop: 2 }}>Order #{o.order_id} · {o.order_type || 'LMT'}</div>
                </div>
                <div style={{ textAlign: 'right' }}>
                  <div style={{ fontSize: 10, color: '#94a3b8' }}>Current</div>
                  <div style={{ fontSize: 16, fontWeight: 900, color: '#c9a84c', fontFamily: MONO }}>${fmtRaw(currentPrice)}</div>
                  <div style={{ fontSize: 9, color: '#64748b' }}>×{currentQty} ct</div>
                </div>
              </div>

              {/* Bid / Mid / Ask Quick-Set */}
              <div style={{ display: 'flex', gap: 4, marginBottom: 12 }}>
                {o.bid != null && o.bid > 0 && (
                  <button type="button" onClick={() => setOrderLimitDialog(syncTargetPctFromPrice(o.bid!.toFixed(2), orderLimitDialog))}
                    style={{ flex: 1, padding: '6px 0', borderRadius: 6, border: '1px solid rgba(134,239,172,0.3)', background: 'rgba(134,239,172,0.06)', color: '#86efac', fontSize: 10, fontWeight: 700, cursor: 'pointer', fontFamily: MONO }}>
                    BID {o.bid.toFixed(2)}
                  </button>
                )}
                {o.bid != null && o.ask != null && (
                  <button type="button" onClick={() => setOrderLimitDialog(syncTargetPctFromPrice(((o.bid! + o.ask!) / 2).toFixed(2), orderLimitDialog))}
                    style={{ flex: 1, padding: '6px 0', borderRadius: 6, border: '1px solid rgba(148,163,184,0.3)', background: 'rgba(148,163,184,0.06)', color: '#94a3b8', fontSize: 10, fontWeight: 700, cursor: 'pointer', fontFamily: MONO }}>
                    MID {((o.bid! + o.ask!) / 2).toFixed(2)}
                  </button>
                )}
                {o.ask != null && o.ask > 0 && (
                  <button type="button" onClick={() => setOrderLimitDialog(syncTargetPctFromPrice(o.ask!.toFixed(2), orderLimitDialog))}
                    style={{ flex: 1, padding: '6px 0', borderRadius: 6, border: '1px solid rgba(252,165,165,0.3)', background: 'rgba(252,165,165,0.06)', color: '#fca5a5', fontSize: 10, fontWeight: 700, cursor: 'pointer', fontFamily: MONO }}>
                    ASK {o.ask.toFixed(2)}
                  </button>
                )}
              </div>

              {/* Price + Qty stacked for better mobile/responsive layout */}
              <div style={{ marginBottom: 12 }}>
                {/* Price */}
                <div style={{ marginBottom: 10 }}>
                  <div style={{ fontSize: 8, color: '#c9a84c', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 5 }}>
                    Limit Price {priceChanged && <span style={{ color: '#fbbf24' }}>●</span>}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                    <button type="button"
                      onClick={() => setOrderLimitDialog(syncTargetPctFromPrice(Math.max(0.05, newPrice - step).toFixed(2), orderLimitDialog))}
                      style={{ width: 32, height: 40, borderRadius: 6, border: '1px solid rgba(201,168,76,0.3)', background: 'rgba(201,168,76,0.08)', color: '#c9a84c', fontSize: 18, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>−</button>
                    <input type="text" inputMode="decimal" value={orderLimitDialog.price}
                      onChange={(e) => setOrderLimitDialog(syncTargetPctFromPrice(e.target.value.replace(/[^0-9.]/g, ''), orderLimitDialog))}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') { e.preventDefault(); doModifyOrderFromDialog() }
                        if (e.key === 'Escape') { e.preventDefault(); setOrderLimitDialog(null) }
                        if (e.key === 'ArrowUp') { e.preventDefault(); setOrderLimitDialog(syncTargetPctFromPrice((newPrice + step).toFixed(2), orderLimitDialog)) }
                        if (e.key === 'ArrowDown') { e.preventDefault(); setOrderLimitDialog(syncTargetPctFromPrice(Math.max(0.05, newPrice - step).toFixed(2), orderLimitDialog)) }
                      }}
                      onFocus={(e) => e.target.select()} autoFocus
                      style={{ flex: 1, height: 40, textAlign: 'center', background: priceChanged ? 'rgba(201,168,76,0.1)' : 'rgba(201,168,76,0.05)', border: `1px solid ${priceChanged ? 'rgba(201,168,76,0.6)' : 'rgba(201,168,76,0.3)'}`, borderRadius: 6, color: '#e2c87a', fontSize: 18, fontFamily: MONO, fontWeight: 800, outline: 'none', boxSizing: 'border-box' }}
                    />
                    <button type="button"
                      onClick={() => setOrderLimitDialog(syncTargetPctFromPrice((newPrice + step).toFixed(2), orderLimitDialog))}
                      style={{ width: 32, height: 40, borderRadius: 6, border: '1px solid rgba(201,168,76,0.3)', background: 'rgba(201,168,76,0.08)', color: '#c9a84c', fontSize: 18, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>+</button>
                  </div>
                  <div style={{ fontSize: 7, color: '#475569', marginTop: 3, textAlign: 'center' }}>↑↓ keys · Enter confirm</div>
                </div>

                {/* Qty */}
                <div>
                  <div style={{ fontSize: 8, color: '#7dd3fc', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 5 }}>
                    Quantity {qtyChanged && <span style={{ color: '#fbbf24', fontSize: 7 }}>● cancel+replace</span>}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                    <button type="button"
                      onClick={() => setOrderLimitDialog({ ...orderLimitDialog, quantity: String(Math.max(1, newQty - 1)) })}
                      style={{ width: 32, height: 40, borderRadius: 6, border: '1px solid rgba(125,211,252,0.3)', background: 'rgba(125,211,252,0.08)', color: '#7dd3fc', fontSize: 18, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>−</button>
                    <input type="number" inputMode="numeric" min="1" value={orderLimitDialog.quantity}
                      onChange={(e) => setOrderLimitDialog({ ...orderLimitDialog, quantity: String(Math.max(1, parseInt(e.target.value) || 1)) })}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') { e.preventDefault(); doModifyOrderFromDialog() }
                        if (e.key === 'Escape') { e.preventDefault(); setOrderLimitDialog(null) }
                        if (e.key === 'ArrowUp') { e.preventDefault(); setOrderLimitDialog({ ...orderLimitDialog, quantity: String(newQty + 1) }) }
                        if (e.key === 'ArrowDown') { e.preventDefault(); setOrderLimitDialog({ ...orderLimitDialog, quantity: String(Math.max(1, newQty - 1)) }) }
                      }}
                      onFocus={(e) => e.target.select()}
                      style={{ flex: 1, height: 40, textAlign: 'center', background: qtyChanged ? 'rgba(251,191,36,0.1)' : 'rgba(125,211,252,0.05)', border: `1px solid ${qtyChanged ? 'rgba(251,191,36,0.5)' : 'rgba(125,211,252,0.3)'}`, borderRadius: 6, color: qtyChanged ? '#fbbf24' : '#7dd3fc', fontSize: 18, fontFamily: MONO, fontWeight: 800, outline: 'none', boxSizing: 'border-box' }}
                    />
                    <button type="button"
                      onClick={() => setOrderLimitDialog({ ...orderLimitDialog, quantity: String(newQty + 1) })}
                      style={{ width: 32, height: 40, borderRadius: 6, border: '1px solid rgba(125,211,252,0.3)', background: 'rgba(125,211,252,0.08)', color: '#7dd3fc', fontSize: 18, fontWeight: 700, cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0, fontFamily: MONO }}>+</button>
                  </div>
                  {qtyChanged && (
                    <div style={{ fontSize: 7, color: '#fbbf24', marginTop: 3, textAlign: 'center', fontWeight: 700 }}>{currentQty} → {newQty} ct</div>
                  )}
                </div>

                {/* Target % — SELL: drives limit price from entry; BUY: projects exit */}
                {/* Empty value = leave existing target_pct unchanged. */}
                {(() => {
                  const tgtRaw = orderLimitDialog.targetPct
                  const tgtNum = tgtRaw === '' ? null : parseFloat(tgtRaw)
                  const entryPrice = o.entry_price || 0
                  const isSellWithEntry = o.action === 'SELL' && entryPrice > 0
                  const tgtValid = tgtNum != null && !isNaN(tgtNum) && tgtNum >= (isSellWithEntry ? -99 : 0) && tgtNum <= 500
                  const tgtHigh = tgtValid && tgtNum >= 50

                  // For SELL orders with known entry: target % drives the limit price
                  // derivedSellPrice = entry * (1 + tgt%/100)
                  const derivedSellPrice = (isSellWithEntry && tgtValid)
                    ? entryPrice * (1 + tgtNum / 100) : 0

                  // For BUY orders: projected target = buy price * (1 + tgt%/100)
                  const projTarget = (o.action === 'BUY' && tgtValid && newPrice > 0)
                    ? newPrice * (1 + tgtNum / 100) : 0

                  // Profit projection
                  // SELL: (sellPrice - entry) * qty * multiplier
                  // BUY:  buy cost * tgt% / 100  (projected if filled)
                  const profitSell = (isSellWithEntry && tgtValid)
                    ? (derivedSellPrice - entryPrice) * newQty * multiplier : 0
                  const profitBuy = (o.action === 'BUY' && tgtValid && totalCost > 0)
                    ? totalCost * tgtNum / 100 : 0
                  const projProfit = isSellWithEntry ? profitSell : profitBuy
                  // Capital at risk for SELL = entry * qty * multiplier
                  const capitalAtRisk = isSellWithEntry
                    ? entryPrice * newQty * multiplier : totalCost

                  return (
                    <div style={{ marginTop: 10 }}>
                      <div style={{ fontSize: 8, color: '#4ade80', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 5, display: 'flex', alignItems: 'center', gap: 6 }}>
                        <span>Target % {isSellWithEntry ? '(sets sell price)' : o.action === 'BUY' ? '(post-fill sell)' : '(re-anchor)'}</span>
                        <span style={{ color: '#475569', fontSize: 7, fontWeight: 600, fontStyle: 'italic' }}>blank = keep existing</span>
                      </div>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                        <input type="text" inputMode="decimal"
                          value={orderLimitDialog.targetPct}
                          placeholder="—"
                          onChange={(e) => {
                            const v = e.target.value.replace(/[^0-9.\-]/g, '')
                            // For SELL with entry: auto-adjust limit price from target %
                            if (isSellWithEntry && v !== '' && v !== '-') {
                              const pct = parseFloat(v)
                              if (!isNaN(pct) && pct >= -99 && pct <= 500) {
                                const derived = entryPrice * (1 + pct / 100)
                                setOrderLimitDialog({ ...orderLimitDialog, targetPct: v, price: derived.toFixed(2) })
                                return
                              }
                            }
                            setOrderLimitDialog({ ...orderLimitDialog, targetPct: v })
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') { e.preventDefault(); doModifyOrderFromDialog() }
                            if (e.key === 'Escape') { e.preventDefault(); setOrderLimitDialog(null) }
                          }}
                          onFocus={(e) => e.currentTarget.select()}
                          style={{
                            flex: 1, height: 40, textAlign: 'center',
                            background: tgtHigh ? 'rgba(251,191,36,0.10)' : tgtValid ? 'rgba(74,222,128,0.07)' : 'rgba(255,255,255,0.03)',
                            border: `1px solid ${tgtHigh ? 'rgba(251,191,36,0.55)' : tgtValid ? 'rgba(74,222,128,0.4)' : '#1e293b'}`,
                            borderRadius: 6,
                            color: tgtHigh ? '#fbbf24' : tgtValid ? '#4ade80' : '#475569',
                            fontSize: 18, fontFamily: MONO, fontWeight: 800,
                            outline: 'none', boxSizing: 'border-box',
                          }}
                        />
                        <span style={{ fontSize: 14, fontWeight: 800, color: tgtValid ? '#4ade80' : '#475569', minWidth: 16 }}>%</span>
                      </div>
                      {/* SELL with entry: show derived sell price + entry reference */}
                      {isSellWithEntry && tgtValid && (
                        <div style={{ fontSize: 8, color: '#4ade80', marginTop: 3, textAlign: 'center', fontWeight: 700 }}>
                          entry ${entryPrice.toFixed(2)} × {tgtNum}% → sell @ ${derivedSellPrice.toFixed(2)}
                        </div>
                      )}
                      {/* BUY: show projected exit price */}
                      {projTarget > 0 && (
                        <div style={{ fontSize: 8, color: '#4ade80', marginTop: 3, textAlign: 'center', fontWeight: 700 }}>
                          → projected target ${projTarget.toFixed(2)}
                        </div>
                      )}
                      {/* Profit projection based on capital */}
                      {projProfit !== 0 && tgtValid && (
                        <div style={{
                          marginTop: 5, padding: '5px 8px', borderRadius: 6,
                          background: projProfit > 0 ? 'rgba(74,222,128,0.06)' : 'rgba(248,113,113,0.06)',
                          border: `1px solid ${projProfit > 0 ? 'rgba(74,222,128,0.15)' : 'rgba(248,113,113,0.15)'}`,
                          textAlign: 'center',
                        }}>
                          <div style={{ fontSize: 8, color: '#64748b', fontWeight: 600 }}>
                            {isSellWithEntry ? `${newQty}ct × $${Math.abs(derivedSellPrice - entryPrice).toFixed(2)} ${projProfit >= 0 ? 'gain' : 'loss'} × ${multiplier}` : `On $${capitalAtRisk.toLocaleString('en-US', { maximumFractionDigits: 0 })} capital @ ${tgtNum}%`}
                          </div>
                          <div style={{ fontSize: 13, fontWeight: 900, color: projProfit >= 0 ? '#4ade80' : '#f87171', fontFamily: MONO, marginTop: 1 }}>
                            {projProfit >= 0 ? '+' : '-'}${Math.abs(projProfit).toLocaleString('en-US', { maximumFractionDigits: 0 })} {projProfit >= 0 ? 'profit' : 'loss'}
                          </div>
                        </div>
                      )}
                      {tgtHigh && (
                        <div style={{ fontSize: 8, color: '#fbbf24', marginTop: 3, textAlign: 'center', fontWeight: 700 }}>
                          ⚠ {tgtNum}% is high — verify
                        </div>
                      )}
                    </div>
                  )
                })()}
              </div>

              {/* Cost / Capital Summary */}
              {(() => {
                const entryP = o.entry_price || 0
                const isSellWithEntry = o.action === 'SELL' && entryP > 0
                const entryCost = isSellWithEntry ? entryP * newQty * multiplier : 0
                return (
                  <div style={{ background: 'rgba(125,211,252,0.04)', border: '1px solid rgba(125,211,252,0.15)', borderRadius: 8, padding: '8px 12px', marginBottom: 14 }}>
                    {isSellWithEntry ? (
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                        <div>
                          <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Entry Capital</div>
                          <div style={{ fontSize: 9, color: '#475569', marginTop: 1 }}>${entryP.toFixed(2)} × {newQty} × {multiplier}</div>
                        </div>
                        <div style={{ fontSize: 18, fontWeight: 900, color: '#7dd3fc', fontFamily: MONO }}>${entryCost.toLocaleString('en-US', { maximumFractionDigits: 0 })}</div>
                      </div>
                    ) : (
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                        <div>
                          <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Total Cost (Capital)</div>
                          <div style={{ fontSize: 9, color: '#475569', marginTop: 1 }}>${newPrice.toFixed(2)} × {newQty} × {multiplier}</div>
                        </div>
                        <div style={{ fontSize: 18, fontWeight: 900, color: '#7dd3fc', fontFamily: MONO }}>${totalCost.toLocaleString('en-US', { maximumFractionDigits: 0 })}</div>
                      </div>
                    )}
                    {/* Sell proceeds line for SELL orders */}
                    {isSellWithEntry && newPrice > 0 && (
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginTop: 6, paddingTop: 6, borderTop: '1px solid rgba(125,211,252,0.08)' }}>
                        <div>
                          <div style={{ fontSize: 8, color: '#4ade80', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Sell Proceeds</div>
                          <div style={{ fontSize: 9, color: '#475569', marginTop: 1 }}>${newPrice.toFixed(2)} × {newQty} × {multiplier}</div>
                        </div>
                        <div style={{ fontSize: 18, fontWeight: 900, color: '#4ade80', fontFamily: MONO }}>${totalCost.toLocaleString('en-US', { maximumFractionDigits: 0 })}</div>
                      </div>
                    )}
                  </div>
                )
              })()}

              {/* Action Buttons */}
              <div style={{ display: 'flex', gap: 8 }}>
                <button type="button" onClick={() => setOrderLimitDialog(null)} style={{
                  flex: 1, padding: '10px 0', borderRadius: 8, border: '1px solid rgba(148,163,184,0.2)',
                  background: 'transparent', color: '#64748b', fontWeight: 600, fontSize: 11, cursor: 'pointer', fontFamily: MONO,
                }}>Cancel</button>
                <button type="submit" disabled={pending || (!priceChanged && !qtyChanged)} style={{
                  flex: 2, padding: '10px 0', borderRadius: 8,
                  border: `1px solid ${pending ? 'rgba(201,168,76,0.2)' : 'rgba(201,168,76,0.6)'}`,
                  background: pending ? 'rgba(201,168,76,0.05)' : qtyChanged ? 'linear-gradient(180deg, rgba(251,191,36,0.2) 0%, rgba(201,168,76,0.25) 100%)' : 'linear-gradient(180deg, rgba(201,168,76,0.18) 0%, rgba(201,168,76,0.22) 100%)',
                  color: pending ? '#64748b' : qtyChanged ? '#fbbf24' : '#c9a84c',
                  fontWeight: 800, fontSize: 11, cursor: pending ? 'not-allowed' : 'pointer', fontFamily: MONO,
                  opacity: (!priceChanged && !qtyChanged) ? 0.4 : 1,
                  boxShadow: (!pending && (priceChanged || qtyChanged)) ? '0 0 16px rgba(201,168,76,0.15)' : 'none',
                }}>
                  {pending ? '⏳ Modifying...' : qtyChanged ? `⚡ Cancel + Replace (${newQty}ct @ $${newPrice.toFixed(2)})` : `✓ Modify to $${newPrice.toFixed(2)}`}
                </button>
              </div>
            </div>
          </form>
        </div>
        )
      })()}

      {/* ═══ TOAST ALERT — supports UNDO action with progress bar ═══ */}
      {toast && (() => {
        const isUndoable = !!toast.undo
        const dur = toast.duration ?? 3000
        return (
          <div style={{
            position: 'fixed', bottom: 20, right: 20, zIndex: 10001,
            padding: '10px 14px', borderRadius: 8,
            background: toast.tone === 'ok' ? 'rgba(74,222,128,0.15)' : 'rgba(248,113,113,0.15)',
            border: `1px solid ${toast.tone === 'ok' ? 'rgba(74,222,128,0.4)' : 'rgba(248,113,113,0.4)'}`,
            color: toast.tone === 'ok' ? 'var(--accent-green)' : 'var(--accent-red)',
            fontFamily: MONO, fontSize: 11, fontWeight: 600,
            boxShadow: '0 4px 20px rgba(0,0,0,0.4)',
            minWidth: 240,
            overflow: 'hidden',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <span style={{ flex: 1 }}>{toast.message}</span>
              {isUndoable && (
                <button
                  type="button"
                  onClick={() => { toast.undo!() }}
                  style={{
                    padding: '3px 10px', borderRadius: 5,
                    border: '1px solid rgba(125,211,252,0.5)',
                    background: 'rgba(125,211,252,0.15)',
                    color: '#7dd3fc',
                    fontFamily: MONO, fontSize: 10, fontWeight: 800,
                    cursor: 'pointer', letterSpacing: '0.5px',
                  }}
                >UNDO</button>
              )}
            </div>
            {isUndoable && (
              <div style={{ marginTop: 6, height: 2, background: 'rgba(255,255,255,0.05)', borderRadius: 1, overflow: 'hidden' }}>
                <div style={{
                  height: '100%', width: '100%',
                  background: 'rgba(248,113,113,0.6)',
                  animation: `toast-shrink ${dur}ms linear forwards`,
                }} />
              </div>
            )}
          </div>
        )
      })()}
      <style>{`@keyframes toast-shrink { from { width: 100%; } to { width: 0%; } }`}</style>
    </div>
  )
})
