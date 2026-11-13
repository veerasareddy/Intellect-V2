import { useState, useCallback, useMemo, useEffect, useRef } from 'react'
import type { ManualOrderState } from '../types/manual-orders'
import { useDeltaLadderWS } from '../hooks/useDeltaLadderWS'
import { useSafetyStatus } from '../hooks/useSafetyStatus'
import { useServerReachable } from '../live/serverReachability'
import { useAtmIv } from '../hooks/useAtmIv'
import { AtmIvCard } from '../components/shared/AtmIvCard'
import { submitPreflight, submitOrder, submitQuickOrder, setPreferredInstrument, cancelAllOrders as cancelAllOrdersApi, submitMultiBrokerOrder, type SwitchPreferredResult } from '../services/manualOrdersApi'
import { emergencySellAction } from '../services/orderActionService'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { SafetyBar } from '../components/manual-orders/SafetyBar'
import { InstrumentSelector } from '../components/manual-orders/InstrumentSelector'
import { DeltaStrikeGrid } from '../components/manual-orders/DeltaStrikeGrid'
import { ConfirmDialog } from '../components/manual-orders/ConfirmDialog'
import { ActiveOrdersPanel, type ActiveOrdersPanelHandle } from '../components/manual-orders/ActiveOrdersPanel'
import { ScalpPanel } from '../components/manual-orders/ScalpPanel'
import { SpreadPanel } from '../components/manual-orders/SpreadPanel'
import { SpreadPositionsPanel } from '../components/manual-orders/SpreadPositionsPanel'
import { DirectionCard } from '../components/manual-orders/DirectionCard'
import { SystemControlBar } from '../components/layout/SystemControlBar'
import { QuickChart } from '../components/manual-orders/QuickChart'
import { VixBadge } from '../components/manual-orders/VixBadge'
import { TrendDecisionBadge } from '../components/manual-orders/TrendDecisionBadge'
import { BrokerBar } from '../components/manual-orders/BrokerBar'
import { tradeSounds } from '../utils/tradeSounds'
import { syncTradingInstrument } from '../utils/tradingInstrument'
import { OptionChartModal } from '../components/manual-orders/OptionChartModal'
import type { OptionChartTarget } from '../components/manual-orders/OptionChartModal'

const MONO = "'SF Mono', 'Fira Code', 'Consolas', monospace"

// ─────────────────────────────────────────────────────────────────────────────
// SpreadManagerBadge — promoted nav element with live count badge (Task 4.1)
// Polls /api/v2/manual/spread-counts every 5s while in spread mode.
// Shows count badge when active orders/positions exist.
// ─────────────────────────────────────────────────────────────────────────────
function SpreadManagerBadge() {
  const [counts, setCounts] = useState({ working: 0, open: 0 })
  useEffect(() => {
    let mounted = true
    const poll = async () => {
      try {
        const r = await fetch('/api/v2/manual/spread-counts')
        if (r.ok && mounted) {
          const data = await r.json()
          setCounts({ working: data.working ?? 0, open: data.open ?? 0 })
        }
      } catch { /* non-fatal */ }
    }
    poll()
    const id = setInterval(poll, 5000)
    return () => { mounted = false; clearInterval(id) }
  }, [])

  const total = counts.working + counts.open
  const hasActivity = total > 0

  return (
    <div style={{
      marginBottom: 6,
      padding: '8px 12px',
      background: hasActivity ? 'rgba(167,139,250,0.08)' : 'rgba(167,139,250,0.04)',
      borderRadius: 8,
      border: hasActivity ? '1px solid rgba(167,139,250,0.30)' : '1px solid rgba(167,139,250,0.14)',
      display: 'flex', alignItems: 'center', gap: 10,
      transition: 'border-color 0.3s, background 0.3s',
    }}>
      {/* Pulse dot when active */}
      {hasActivity && (
        <span style={{
          width: 6, height: 6, borderRadius: '50%',
          background: '#a78bfa', display: 'inline-block',
          boxShadow: '0 0 6px #a78bfa',
          animation: 'none',
        }} />
      )}
      <span style={{ fontSize: 11, color: '#c084fc', fontWeight: 700 }}>
        ◈ Spread positions & orders
      </span>
      {/* Count badges */}
      {counts.working > 0 && (
        <span style={{
          fontSize: 9, fontWeight: 900, padding: '2px 6px', borderRadius: 10,
          background: 'rgba(251,191,36,0.15)', color: '#fbbf24',
          border: '1px solid rgba(251,191,36,0.25)',
        }}>
          {counts.working} working
        </span>
      )}
      {counts.open > 0 && (
        <span style={{
          fontSize: 9, fontWeight: 900, padding: '2px 6px', borderRadius: 10,
          background: 'rgba(52,211,153,0.12)', color: '#34d399',
          border: '1px solid rgba(52,211,153,0.22)',
        }}>
          {counts.open} open
        </span>
      )}
      <div style={{ flex: 1 }} />
      {/* Navigate button */}
      <button
        onClick={() => { window.location.hash = 'spread-manager' }}
        style={{
          padding: '5px 14px', borderRadius: 6, cursor: 'pointer',
          background: hasActivity ? 'rgba(167,139,250,0.18)' : 'rgba(167,139,250,0.08)',
          border: '1px solid rgba(167,139,250,0.35)',
          color: '#a78bfa', fontWeight: 800, fontSize: 10,
          fontFamily: MONO, letterSpacing: '0.3px',
          transition: 'background 0.2s',
        }}
      >
        Open Spread Manager →
      </button>
    </div>
  )
}

// Read order mode from localStorage — Spread is the default (multi-leg)
function readCachedOrderMode(): 'single' | 'spread' {
  try {
    const cached = localStorage.getItem('intellect_order_mode')
    if (cached === 'single' || cached === 'spread') return cached
  } catch { /* ignore */ }
  return 'spread'  // Default: multi-leg spread (primary trading mode)
}

// Read preferred instrument from localStorage immediately so the page
// renders with the correct instrument on the very first paint — no flash.
function readCachedInstrument(): ManualOrderState['symbol'] {
  try {
    const cached = localStorage.getItem('intellect_preferred_instrument')
    // Accept any cached value — server validates via InstrumentRegistry
    if (cached && cached.length >= 1 && cached.length <= 10) {
      return cached as ManualOrderState['symbol']
    }
  } catch { /* ignore */ }
  return 'ES'  // safe default — matches what the backend returns for ES (24h futures)
}

/**
 * Initial page state, built PER MOUNT. The cached instrument used to be read
 * once at module import, so a later visit in the same tab opened on whatever
 * was cached when the bundle loaded and fetched that instrument's ladder and
 * Moxy data before correcting (ES requests on an SPX session, 2026-10-26).
 */
export function makeInitialState(): ManualOrderState {
  return { ...initialState, symbol: readCachedInstrument() }
}

const initialState: ManualOrderState = {
  symbol: 'ES',  // placeholder — makeInitialState() reads the cache per mount
  selectedStrike: null,
  selectedRight: null,
  quantity: 1,
  orderType: 'limit',
  limitPrice: null,
  sellPercentage: 25,
  trgMode: true,
  confirmDialogOpen: false,
  preflightResult: null,
}

/* ═══════════════════════════════════════════════════════════════════
   P&L Summary Bar — horizontal hero metrics strip
   ═══════════════════════════════════════════════════════════════════ */
function PnlSummaryBar({ positions, orders, tradingCapital }: {
  positions: Array<{ pnl_total?: number; entry_per_contract?: number; quantity: number; multiplier?: number }>
  orders: number
  tradingCapital: number
}) {
  const netPnl = useMemo(() =>
    positions.reduce((sum, p) => sum + (p.pnl_total ?? 0), 0),
  [positions])

  const capitalDeployed = useMemo(() =>
    positions.reduce((sum, p) => {
      const entry = p.entry_per_contract ?? 0
      const mult = p.multiplier ?? 100
      return sum + entry * Math.abs(p.quantity) * mult
    }, 0),
  [positions])

  const pnlColor = netPnl >= 0 ? 'var(--accent-green)' : 'var(--accent-red)'
  const fmtMoney = (v: number) => {
    const sign = v < 0 ? '-' : v > 0 ? '+' : ''
    const abs = Math.abs(v)
    return `${sign}$${abs.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
  }
  const fmtCapital = (v: number) => {
    return `$${v.toLocaleString('en-US', { minimumFractionDigits: 0, maximumFractionDigits: 0 })}`
  }

  const metrics: Array<{ label: string; value: string; color: string }> = [
    { label: 'Net P/L', value: fmtMoney(netPnl), color: pnlColor },
    { label: 'Positions', value: String(positions.length), color: 'var(--accent-blue)' },
    { label: 'Orders', value: String(orders), color: 'var(--accent-amber)' },
    { label: 'Capital', value: fmtCapital(tradingCapital), color: 'var(--text-primary)' },
  ]

  return (
    <div className="panel-dense" style={{
      display: 'flex',
      alignItems: 'center',
      gap: 0,
      padding: '0 4px',
      background: 'linear-gradient(90deg, rgba(11,18,32,0.95) 0%, rgba(15,23,42,0.85) 100%)',
      minHeight: 32,
      borderRadius: 6,
    }}>
      {metrics.map((m, i) => (
        <div key={m.label} style={{ display: 'contents' }}>
          {i > 0 && <div style={{ width: 1, height: 18, background: 'var(--border-panel)', margin: '0 10px', flexShrink: 0 }} />}
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '0 6px' }}>
            <span style={{
              fontSize: 9, color: 'var(--text-muted)', fontWeight: 700,
              textTransform: 'uppercase', letterSpacing: '0.5px', fontVariant: 'small-caps',
            }}>{m.label}</span>
            <span style={{
              fontSize: i === 0 ? 15 : 13, fontWeight: 800,
              color: m.color, fontFamily: MONO,
            }}>{m.value}</span>
          </div>
        </div>
      ))}
    </div>
  )
}

/* ═══════════════════════════════════════════════════════════════════
   ManualOrdersPage — main page component
   ═══════════════════════════════════════════════════════════════════ */
export function ManualOrdersPage() {
  const [state, setState] = useState<ManualOrderState>(makeInitialState)
  const [loading, setLoading] = useState(false)

  // ── Order Mode: Single (legacy scalp) vs Spread (multi-leg) ──
  const [orderMode, setOrderMode] = useState<'single' | 'spread'>(readCachedOrderMode)
  const handleModeChange = useCallback((mode: 'single' | 'spread') => {
    setOrderMode(mode)
    try { localStorage.setItem('intellect_order_mode', mode) } catch {}
  }, [])
  const [pendingAction, setPendingAction] = useState<'BUY' | 'SELL'>('BUY')
  const [positionsData, setPositionsData] = useState<any[]>([])
  const [openOrdersData, setOpenOrdersData] = useState<any[]>([])
  const [ordersCount, setOrdersCount] = useState(0)
  const [tradingCapital, setTradingCapital] = useState(5000)
  const [chainSelection, setChainSelection] = useState<{
    strike: number
    right: 'C' | 'P'
    price: number
    priceType: 'bid' | 'ask' | 'mid'
  } | null>(null)

  // ── Broker selection for manual order execution ───────────────────
  // Defaults to the configured execution_broker from Broker Connections config.
  // The user can click any connected broker pill to override per order.
  // Data (greeks, chains, prices) always comes from the data_broker (DXFeed/IBKR).
  const [selectedBroker, setSelectedBroker] = useState('ibkr')

  // Sync selectedBroker to the configured execution_broker on first load.
  // This ensures if the user set IBKR=exec, IBKR pill is pre-selected;
  // if they set Tastytrade=exec, Tastytrade pill is pre-selected.
  useEffect(() => {
    fetch('/api/v2/manual/broker-status')
      .then(r => r.json())
      .then(data => {
        const execBroker = data?.config?.execution_broker
        if (execBroker) setSelectedBroker(execBroker)
      })
      .catch(() => {})
  }, [])

  // ── Quick Buy mode (REQ-1 Scalper UX Spec) ───────────────────────
  // When enabled, BUY fires a single atomic POST (preflight inline + submit).
  // No confirm dialog, no token round trip. Opt-in via toggle, persisted.
  const [quickBuyEnabled, setQuickBuyEnabled] = useState(() => {
    try { return localStorage.getItem('intellect_quick_buy') === '1' } catch { return false }
  })
  const [quickBuyToast, setQuickBuyToast] = useState<{ msg: string; tone: 'ok' | 'err' } | null>(null)

  // ── Ref to ActiveOrdersPanel for optimistic order injection ──
  const ordersPanelRef = useRef<ActiveOrdersPanelHandle>(null)
  // Auto-dismiss quick buy toast
  useEffect(() => {
    if (!quickBuyToast) return
    const t = setTimeout(() => setQuickBuyToast(null), 3000)
    return () => clearTimeout(t)
  }, [quickBuyToast])

  // ── Instrument-switch state ───────────────────────────────────────
  // Tracks an in-flight switch so the banner renders and trading stays
  // disabled during the warmup window.
  const [switching, setSwitching] = useState<{
    target: ManualOrderState['symbol']
    startedAt: number
    etaSeconds: number   // from backend warmup_seconds_estimate (10 or 25)
  } | null>(null)
  // Confirm dialog payload — populated when the backend returns 409 with
  // open positions / working orders that would be left without a chain.
  const [switchConfirm, setSwitchConfirm] = useState<{
    target: ManualOrderState['symbol']
    result: SwitchPreferredResult
  } | null>(null)
  // Pre-switch confirmation — always shown before initiating any instrument switch
  const [pendingSwitch, setPendingSwitch] = useState<null>(null) // kept to avoid ref errors during transition — unused

  // ── Option Chart popup state ─────────────────────────────────────────
  const [chartTarget, setChartTarget] = useState<OptionChartTarget | null>(null)
  const handleViewChart = useCallback((target: OptionChartTarget) => {
    setChartTarget(target)
  }, [])
  const handleCloseChart = useCallback(() => {
    setChartTarget(null)
  }, [])

  // Auto-detect preferred instrument on mount and cache it for instant next load.
  // fetchPreferredInstrument() now returns { instrument, active_instrument }:
  //   instrument        = configured trade_preference (tab selector always uses this)
  //   active_instrument = what the engine is currently targeting (may be "ES"
  //                       outside RTH when after_hours_es_only is on)
  const [afterHoursOverride, setAfterHoursOverride] = useState<string | null>(null)

  useEffect(() => {
    // Same resolver as the Options page. Server returns the canonical
    // trade_preference — trust it. Backend unreachable → keep the cached tab.
    void syncTradingInstrument(matched => {
      setState((prev) => ({ ...prev, symbol: matched }) as ManualOrderState)
    }).then(res => {
      if (!res) return
      const { instrument: pref, active_instrument: active } = res
      // Surface engine override so the operator knows the engine is targeting
      // a different instrument outside RTH (after_hours_es_only).
      if (active && active !== pref) {
        setAfterHoursOverride(active.toUpperCase())
      } else {
        setAfterHoursOverride(null)
      }
    })
  }, [])

  const safety = useSafetyStatus()
  const serverReach = useServerReachable()
  const { data: snapshot } = useDeltaLadderWS(state.symbol)

  // displaySnapshot — what DeltaStrikeGrid actually receives.
  //
  // Three states:
  //   snapshot.symbol === state.symbol  → fresh data, always show
  //   snapshot.symbol !== state.symbol
  //     + switching != null             → stale data, show dimmed (old chain visible while
  //                                       new one warms — that's the point of task #1)
  //     + switching === null            → pass null so the chain renders "warming…" instead
  //                                       of the wrong instrument's data
  //
  // The third case is the root-cause fix: when the 35s banner timeout fires before
  // SPX data arrives, switching becomes null but snapshot.symbol is still "ES".
  // Previously this left ES chain showing permanently with no indicator — "switched
  // to SPX but ES chain shown". Now the chain falls through to the loading state.
  const displaySnapshot = (
    snapshot?.symbol === state.symbol || switching != null
  ) ? snapshot : null
  // Δ50 ATM IV — derived from live snapshot, zero extra fetches
  const atmIv = useAtmIv(state.symbol, snapshot)

  // Clear the "switching..." overlay once the WS snapshot for the target
  // symbol arrives with at least some live data.  Bails out after 35s as
  // a safety so a stuck warmup never permanently disables the page.
  // (Old value was 10s — too short for the documented ~25s warmup, causing
  // the overlay to clear before greeks were warm, making switches look stuck.)
  const snapshotRef = useRef(snapshot)
  useEffect(() => { snapshotRef.current = snapshot }, [snapshot])

  useEffect(() => {
    if (!switching) return
    // Check immediately before starting the interval
    const check = () => {
      const snap = snapshotRef.current
      const targetReached = snap?.symbol === switching.target
        && Array.isArray(snap?.calls) && snap.calls.length > 0
      const elapsed = Date.now() - switching.startedAt
      if (targetReached || elapsed > 35_000) {
        setSwitching(null)
      }
    }
    check()
    const interval = setInterval(check, 1_000)
    return () => clearInterval(interval)
  }, [switching])

  const tradingDisabled = safety.killSwitch || !safety.brokerConnected || switching != null

  const updateState = useCallback((partial: Partial<ManualOrderState>) => {
    setState((prev) => ({ ...prev, ...partial }))
  }, [])

  /**
   * Perform an instrument switch via the elite-grade single-source-of-truth path:
   *   1. POST /api/v2/manual/preferred-instrument
   *   2. Backend persists trade_preference + fires hot-reload (re-subscribes greeks)
   *   3. UI shows "switching..." banner until the snapshot for the new symbol
   *      arrives via WS (driven by useDeltaLadderWS effect).
   *
   * If the backend returns 409 (open positions / working orders), we surface
   * the confirm dialog and re-submit with confirm=true on operator approval.
   */
  const doSwitchInstrument = useCallback(async (
    target: ManualOrderState['symbol'],
    confirm: boolean,
  ) => {
    setSwitching({ target, startedAt: Date.now(), etaSeconds: 25 })
    try {
      const result = await setPreferredInstrument(target, confirm)
      if (result.status === 'confirm_required') {
        // Open the confirm dialog and stop the in-flight banner.
        setSwitchConfirm({ target, result })
        setSwitching(null)
        return
      }
      if (result.status === 'error') {
        console.warn('Instrument switch failed:', result.message)
        setSwitching(null)
        return
      }
      // 'switched' or 'noop' — update local state, cache, and refine ETA.
      try { localStorage.setItem('intellect_preferred_instrument', target) } catch { /* ignore */ }
      // Use the backend's warmup estimate (10s for pre-warmed/DXFeed, 25s for IBKR cold)
      const eta = result.warmup_seconds_estimate ?? 25
      setSwitching({ target, startedAt: Date.now(), etaSeconds: eta })
      setState((prev) => ({
        ...prev,
        symbol: target,
        selectedStrike: null,
        selectedRight: null,
        limitPrice: null,
        preflightResult: null,
      }))
      // Keep the banner until the WS snapshot for the new symbol comes in
      // — that's handled by an effect below.  noop has no warmup.
      if (result.status === 'noop') setSwitching(null)
    } catch (err) {
      console.warn('Instrument switch threw:', err)
      setSwitching(null)
    }
  }, [])

  const handleSymbolChange = useCallback((symbol: string) => {
    const target = symbol as ManualOrderState['symbol']
    if (target === state.symbol) return
    // Block while another switch is already running.
    if (switching) return
    // Fire immediately — no pre-confirm dialog for routine switches.
    // The backend returns 409 when there are open positions/orders, which
    // surfaces the SwitchConfirmDialog so the operator can acknowledge.
    // Removing the always-on pre-confirm eliminates one modal click every time.
    void doSwitchInstrument(target, /*confirm*/ false)
  }, [state.symbol, switching, doSwitchInstrument])

  const handleSelectStrike = useCallback((strike: number, right: 'C' | 'P', price: number | null, priceType?: 'bid' | 'ask' | 'mid') => {
    setState((prev) => ({
      ...prev,
      selectedStrike: strike,
      selectedRight: right,
      limitPrice: price,
      preflightResult: null,
    }))
    // Also push to ScalpPanel via chainSelection
    if (price != null && priceType) {
      setChainSelection({
        strike,
        right,
        price,
        priceType,
      })
    }
  }, [])

  const handleBuyFromScalp = useCallback((params: {
    strike: number
    right: 'C' | 'P'
    limitPrice: number
    quantity: number
    sellPercentage: number
    orderType: 'limit' | 'market'
  }) => {
    // ── Multi-broker routing: non-IBKR brokers use the multi-order endpoint ──
    if (selectedBroker !== 'ibkr') {
      setLoading(true)
      setQuickBuyToast(null)
      // Determine expiry from snapshot (today's chain)
      const expiry = snapshot?.chain_expiry || ''
      // Returned so ScalpPanel's BUY button stays "sending" until this POST settles.
      return submitMultiBrokerOrder({
        broker: selectedBroker,
        symbol: state.symbol,
        expiry,
        strike: params.strike,
        right: params.right,
        side: 'buy',
        quantity: params.quantity,
        price: params.orderType === 'limit' ? params.limitPrice : null,
        order_type: params.orderType,
        duration: 'DAY',
        target_pct: params.sellPercentage,
        confirm: true,
      }).then((result) => {
        if (result.status === 'submitted' || result.status === 'dry_run') {
          const brokerLabel = selectedBroker.toUpperCase()
          setQuickBuyToast({ msg: `✓ ${brokerLabel}: Order sent (tracking...)`, tone: 'ok' })
          // Optimistic injection — order appears in Working Orders instantly
          // Pull bid/ask from the delta ladder snapshot for the selected strike
          let optBid: number | undefined
          let optAsk: number | undefined
          if (snapshot) {
            const rows = params.right === 'C' ? snapshot.calls : snapshot.puts
            const row = rows?.find(r => r.strike === params.strike)
            if (row) {
              optBid = row.bid ?? undefined
              optAsk = row.ask ?? undefined
            }
          }
          ordersPanelRef.current?.injectOptimisticOrder({
            order_id: result.order_id ?? `opt-${Date.now()}`,
            symbol: state.symbol,
            underlying: state.symbol,
            local_symbol: `${state.symbol} ${params.strike} ${params.right}`,
            right: params.right,
            strike: params.strike,
            action: 'BUY',
            quantity: params.quantity,
            qty: params.quantity,
            lmt_price: params.orderType === 'limit' ? params.limitPrice : undefined,
            limit_price: params.orderType === 'limit' ? params.limitPrice : undefined,
            order_type: params.orderType === 'limit' ? 'LMT' : 'MKT',
            status: 'Submitted',
            bid: optBid,
            ask: optAsk,
            broker: selectedBroker,
          })
        } else {
          setQuickBuyToast({ msg: `${selectedBroker}: ${result.message || 'Failed'}`, tone: 'err' })
          tradeSounds.rejected()
        }
      }).catch((err) => {
        setQuickBuyToast({ msg: err?.message || 'Network error', tone: 'err' })
        tradeSounds.rejected()
      }).finally(() => setLoading(false))
    }

    // ── Quick Buy mode: single atomic POST, no dialog ──
    if (quickBuyEnabled) {
      setLoading(true)
      setQuickBuyToast(null)
      // Returned so ScalpPanel's BUY button stays "sending" until this POST settles.
      return submitQuickOrder({
        symbol: state.symbol,
        right: params.right,
        strike: params.strike,
        action: 'BUY',
        quantity: params.quantity,
        order_type: params.orderType,
        limit_price: params.orderType === 'limit' ? params.limitPrice : null,
        sell_percentage: params.sellPercentage,
        trg_mode: state.trgMode,
        broker: selectedBroker || 'ibkr',
      }).then((result) => {
        if (result.status === 'submitted') {
          setQuickBuyToast({ msg: `⚡ Order sent · ${result.trade_id} · ${result.latency_ms?.toFixed(0) ?? '?'}ms`, tone: 'ok' })
          // Optimistic injection — order appears in Working Orders instantly
          // Pull bid/ask from the delta ladder snapshot for the selected strike
          let optBid: number | undefined
          let optAsk: number | undefined
          if (snapshot) {
            const rows = params.right === 'C' ? snapshot.calls : snapshot.puts
            const row = rows?.find(r => r.strike === params.strike)
            if (row) {
              optBid = row.bid ?? undefined
              optAsk = row.ask ?? undefined
            }
          }
          ordersPanelRef.current?.injectOptimisticOrder({
            order_id: result.order_id ?? `opt-${Date.now()}`,
            trade_id: result.trade_id,
            symbol: state.symbol,
            underlying: state.symbol,
            local_symbol: `${state.symbol} ${params.strike} ${params.right}`,
            right: params.right,
            strike: params.strike,
            action: 'BUY',
            quantity: params.quantity,
            qty: params.quantity,
            lmt_price: params.orderType === 'limit' ? params.limitPrice : undefined,
            limit_price: params.orderType === 'limit' ? params.limitPrice : undefined,
            order_type: params.orderType === 'limit' ? 'LMT' : 'MKT',
            status: 'Submitted',
            bid: optBid,
            ask: optAsk,
          })
        } else {
          // Always show the actual backend reason — never fall through to generic 'Order rejected'.
          // result.message carries the specific blocking reason (kill switch, capital, market hours, etc.)
          const _broker = (selectedBroker || 'IBKR').toUpperCase()
          const _reason = result.message || result.status || 'Order rejected'
          setQuickBuyToast({ msg: `${_broker}: ${_reason}`, tone: 'err' })
        }
      }).catch((err) => {
        setQuickBuyToast({ msg: err?.message || 'Network error', tone: 'err' })
      }).finally(() => setLoading(false))
    }

    // ── Standard flow: open confirm dialog → preflight → confirm → submit ──
    // Set all order params + open confirm in a single setState call.
    // This guarantees handlePreflight reads the correct values when
    // ConfirmDialog fires onPreflight() via useEffect([open]).
    setState((prev) => ({
      ...prev,
      selectedStrike: params.strike,
      selectedRight: params.right,
      limitPrice: params.limitPrice,
      quantity: params.quantity,
      sellPercentage: params.sellPercentage,
      orderType: params.orderType,
      confirmDialogOpen: true,
      preflightResult: null,
    }))
    setPendingAction('BUY')
  }, [quickBuyEnabled, state.symbol, state.trgMode, selectedBroker, snapshot])

  const [confirmError, setConfirmError] = useState<string | null>(null)

  const handleCloseConfirm = useCallback(() => {
    updateState({ confirmDialogOpen: false })
    setConfirmError(null)
  }, [updateState])

  const handlePreflight = useCallback(async () => {
    if (!state.selectedStrike || !state.selectedRight) return
    setLoading(true)
    try {
      const result = await submitPreflight({
        symbol: state.symbol,
        right: state.selectedRight,
        strike: state.selectedStrike,
        action: pendingAction,
        quantity: state.quantity,
        order_type: state.orderType,
        limit_price: state.orderType === 'limit' ? state.limitPrice : null,
        broker: selectedBroker || 'ibkr',
      })
      updateState({ preflightResult: result })
    } catch {
      updateState({
        preflightResult: {
          can_submit: false,
          preflight_token: null,
          blocking_reasons: ['Preflight request failed'],
          warnings: [],
          checks: [],
        },
      })
    } finally {
      setLoading(false)
    }
  }, [state.symbol, state.selectedStrike, state.selectedRight, state.quantity, state.orderType, state.limitPrice, pendingAction, updateState])

  const handleConfirm = useCallback(async (token: string) => {
    if (!state.selectedStrike || !state.selectedRight) return
    setLoading(true)
    setConfirmError(null)
    try {
      const result = await submitOrder({
        preflight_token: token,
        confirm: true,
        symbol: state.symbol,
        right: state.selectedRight,
        strike: state.selectedStrike,
        action: pendingAction,
        quantity: state.quantity,
        order_type: state.orderType,
        limit_price: state.orderType === 'limit' ? state.limitPrice : null,
        sell_percentage: state.sellPercentage,
        trg_mode: state.trgMode,
      })
      if (result.status === 'rejected' || result.status === 'error') {
        setConfirmError(result.message || 'Order failed')
        return
      }
      // Optimistic injection — order appears in Working Orders instantly
      // Pull bid/ask from the delta ladder snapshot for the selected strike
      let optBid: number | undefined
      let optAsk: number | undefined
      if (snapshot) {
        const rows = state.selectedRight === 'C' ? snapshot.calls : snapshot.puts
        const row = rows?.find(r => r.strike === state.selectedStrike)
        if (row) {
          optBid = row.bid ?? undefined
          optAsk = row.ask ?? undefined
        }
      }
      ordersPanelRef.current?.injectOptimisticOrder({
        order_id: result.order_id ?? `opt-${Date.now()}`,
        trade_id: result.trade_id,
        symbol: state.symbol,
        underlying: state.symbol,
        local_symbol: `${state.symbol} ${state.selectedStrike} ${state.selectedRight}`,
        right: state.selectedRight ?? undefined,
        strike: state.selectedStrike ?? undefined,
        action: pendingAction,
        quantity: state.quantity,
        qty: state.quantity,
        lmt_price: state.orderType === 'limit' ? (state.limitPrice ?? undefined) : undefined,
        limit_price: state.orderType === 'limit' ? (state.limitPrice ?? undefined) : undefined,
        order_type: state.orderType === 'limit' ? 'LMT' : 'MKT',
        status: 'Submitted',
        bid: optBid,
        ask: optAsk,
      })
      updateState({ confirmDialogOpen: false, preflightResult: null })
      setConfirmError(null)
    } catch (err: any) {
      setConfirmError(err?.message || 'Network error — order not submitted')
    } finally {
      setLoading(false)
    }
  }, [state, pendingAction, updateState])

  const handlePositionsUpdate = useCallback((positions: any[]) => {
    setPositionsData(prev => {
      if (prev.length === positions.length && prev.every((p, i) => p.con_id === positions[i]?.con_id)) return prev
      return positions
    })
  }, [])
  const handleOrdersUpdate = useCallback((count: number) => setOrdersCount(prev => prev === count ? prev : count), [])
  const handleOrdersDataUpdate = useCallback((orders: any[]) => {
    setOpenOrdersData(prev => {
      if (prev.length === orders.length && prev.every((o, i) => o.order_id === orders[i]?.order_id)) return prev
      return orders
    })
  }, [])

  // ═══ GLOBAL KEYBOARD SHORTCUTS — elite scalper speed ═══
  // Active only when no input/textarea is focused (won't interfere with typing).
  const [showHotkeys, setShowHotkeys] = useState(false)
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      // Ignore if typing in an input, textarea, or contenteditable
      const tag = (e.target as HTMLElement)?.tagName
      if (tag === 'INPUT' || tag === 'TEXTAREA' || (e.target as HTMLElement)?.isContentEditable) return

      // ? or / → toggle hotkey legend
      if (e.key === '?' || (e.key === '/' && !e.shiftKey && !e.ctrlKey)) {
        e.preventDefault()
        setShowHotkeys(prev => !prev)
        return
      }

      // Escape — close any dialog / hotkey legend
      if (e.key === 'Escape') {
        if (showHotkeys) { setShowHotkeys(false); return }
        if (state.confirmDialogOpen) { updateState({ confirmDialogOpen: false }); return }
        return
      }

      // Shift+X — cancel all working orders instantly (no confirm dialog)
      if (e.key === 'X' && e.shiftKey && !e.ctrlKey && !e.metaKey) {
        e.preventDefault()
        cancelAllOrdersApi(true).catch(() => {})
        return
      }

      // Shift+F — flatten all positions (emergency sell all)
      if (e.key === 'F' && e.shiftKey && !e.ctrlKey && !e.metaKey) {
        e.preventDefault()
        for (const p of positionsData) {
          const conId = p.con_id
          if (conId) emergencySellAction(p).catch(() => {})
        }
        return
      }
    }

    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [showHotkeys, state.confirmDialogOpen, updateState, positionsData])
  return (
    <div style={{
      // Fixed height based on viewport — the option chain scrolls within the 1fr row.
      // Banners (Telegram, SetupChecklist) render above this div inside <main>;
      // they shrink the visible area slightly until dismissed, which is acceptable
      // since they are one-time first-launch items.
      height: 'calc(100vh - 50px)',
      minHeight: 0,
      display: 'grid',
      gridTemplateRows: 'auto auto 1fr auto',
      fontFamily: MONO,
      fontSize: 12,
      padding: '0 6px 4px',
      overflow: 'hidden',
      gap: 2,
      position: 'relative',
    }}>
      {/* ── System Control Bar — PAPER/LIVE + Dry Run + Restart (top-right) ── */}
      <SystemControlBar
        system={{
          environment: safety.environment,
          dry_run: safety.dryRun,
          running: safety.brokerConnected,
        }}
      />
      {/* ── Direction Engine — compact strip above Scalp Panel ── */}

      {/* Row 1: Page header */}
      <AppPageHeader title="Manual Orders">
        {/* Server unreachable ⇒ broker state is unknown here, not "down". */}
        <PageHeaderChip tone={!serverReach.reachable ? 'warn' : safety.brokerConnected ? 'live' : 'offline'}>
          {!serverReach.reachable ? '⟳ Server' : safety.brokerConnected ? '● Broker' : '✗ Broker'}
        </PageHeaderChip>
        <PageHeaderChip tone={!safety.killSwitch ? 'live' : 'offline'}>
          {safety.killSwitch ? '⚠ Kill ON' : '✓ Kill OFF'}
        </PageHeaderChip>
        {safety.dryRun && <PageHeaderChip tone="warn">DRY RUN</PageHeaderChip>}
        {snapshot?.underlying_price != null && (
          <PageHeaderChip tone="neutral">
            {state.symbol} {(snapshot.effective_underlying ?? snapshot.underlying_price).toFixed(2)}
            {snapshot.underlying_source === 'parity_implied' && (
              <span
                style={{ marginLeft: 4, fontSize: 9, color: '#fbbf24', fontWeight: 700 }}
                title={`Live feed ${snapshot.underlying_price.toFixed(2)} lags the option chain. Showing parity-implied price.`}
              >⚠</span>
            )}
          </PageHeaderChip>
        )}
        <VixBadge />
        <TrendDecisionBadge />
        <PnlSummaryBar positions={positionsData} orders={ordersCount} tradingCapital={tradingCapital} />
      </AppPageHeader>

      {/* Row 2: Instrument selector + safety + ATM IV */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
        <InstrumentSelector
          value={state.symbol}
          onChange={handleSymbolChange}
          switching={switching?.target ?? null}
        />
        {/* After-hours override badge — shown when after_hours_es_only redirects
            the engine to ES despite a different instrument being configured.
            Lets the operator know the chain view is correct (SPX) but entries
            will be placed on ES until RTH opens. */}
        {afterHoursOverride && afterHoursOverride !== state.symbol && (
          <span title={`Engine is targeting ${afterHoursOverride} outside RTH (after_hours_es_only). Chain shows ${state.symbol} as configured.`}
            style={{
              fontFamily: "'SF Mono','Fira Code','Consolas',monospace",
              fontSize: 9, fontWeight: 700, letterSpacing: '0.4px',
              padding: '2px 6px', borderRadius: 3,
              background: 'rgba(251,191,36,0.12)',
              border: '1px solid rgba(251,191,36,0.3)',
              color: '#fbbf24',
              flexShrink: 0,
            }}>
            ⏰ ENGINE → {afterHoursOverride} (RTH)
          </span>
        )}
        <SafetyBar status={safety} serverReachable={serverReach.reachable} />
        {/* ATM IV card — Δ50 call/put IV from live chain snapshot */}
        <div style={{
          display: 'flex', alignItems: 'center',
          padding: '2px 8px',
          background: 'rgba(255,255,255,0.02)',
          border: '1px solid var(--border-panel)',
          borderRadius: 4,
          flexShrink: 0,
        }}>
          <AtmIvCard iv={atmIv} size="sm" />
        </div>
        {/* Broker execution selector */}
        <BrokerBar selectedBroker={selectedBroker} onSelectBroker={setSelectedBroker} />
        {/* Quick Buy toggle — opt-in for scalper speed */}
        <button
          type="button"
          onClick={() => {
            const next = !quickBuyEnabled
            setQuickBuyEnabled(next)
            try { localStorage.setItem('intellect_quick_buy', next ? '1' : '0') } catch { /* ignore */ }
          }}
          title={quickBuyEnabled
            ? 'Quick Buy ON — BUY fires instantly (no confirm dialog). Click to disable.'
            : 'Quick Buy OFF — BUY opens confirm dialog. Click to enable instant mode.'}
          style={{
            padding: '4px 12px',
            borderRadius: 5,
            border: quickBuyEnabled ? '1px solid rgba(74,222,128,0.6)' : '1px solid var(--border-panel)',
            background: quickBuyEnabled ? 'rgba(74,222,128,0.14)' : 'var(--bg-panel-alt)',
            color: quickBuyEnabled ? '#4ade80' : 'var(--text-muted)',
            fontWeight: 800,
            fontSize: 10,
            fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
            cursor: 'pointer',
            letterSpacing: '0.5px',
            transition: 'all 0.15s',
          }}
        >
          {quickBuyEnabled ? '⚡ QUICK' : '⚡ Quick'}
        </button>
      </div>
      {/* Quick Buy inline toast */}
      {quickBuyToast && (
        <div style={{
          position: 'fixed', bottom: 60, right: 16, zIndex: 9999,
          padding: '8px 16px', borderRadius: 8,
          background: quickBuyToast.tone === 'ok'
            ? 'linear-gradient(135deg, rgba(74,222,128,0.20) 0%, rgba(34,197,94,0.30) 100%)'
            : 'linear-gradient(135deg, rgba(248,113,113,0.20) 0%, rgba(220,38,38,0.30) 100%)',
          border: `1px solid ${quickBuyToast.tone === 'ok' ? 'rgba(74,222,128,0.5)' : 'rgba(248,113,113,0.5)'}`,
          color: quickBuyToast.tone === 'ok' ? '#4ade80' : '#f87171',
          fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
          fontSize: 11, fontWeight: 700,
          boxShadow: '0 4px 20px rgba(0,0,0,0.4)',
          animation: 'fadeIn 0.15s ease-out',
        }}>
          {quickBuyToast.msg}
        </div>
      )}

      {/* Row 3: 3-column layout — Quick Chart | Option Chain | Scalp Panel */}
      <div style={{
        display: 'grid',
        gridTemplateColumns: '300px 1fr 340px',
        gridTemplateRows: '1fr',
        alignItems: 'stretch',
        gap: 3,
        overflow: 'hidden',
        minHeight: 0,
        flex: 1,
      }}>
        {/* Col 1: Quick Chart — 1-min + 5-min, full height */}
        <div style={{ overflow: 'hidden', minHeight: 0, height: '100%' }}>
          <QuickChart
            symbol={state.symbol}
            currentPrice={snapshot?.underlying_price ?? null}
          />
        </div>

        {/* Col 2: Option Chain — dimmed while a switch warms so the old
            chain stays readable but clearly in-transition */}
        <div style={{
          overflow: 'hidden', minHeight: 0, height: '100%',
          opacity: switching ? 0.40 : 1,
          transition: 'opacity 0.25s ease',
          pointerEvents: switching ? 'none' : 'auto',
        }}>
          <DeltaStrikeGrid
            snapshot={displaySnapshot}
            onSelectStrike={handleSelectStrike}
            onViewChart={handleViewChart}
            positions={positionsData}
            openOrders={openOrdersData}
          />
        </div>

        {/* Col 3: Strategy Panel — Single (default) or Multi (spreads) */}
        <div style={{ overflow: 'auto', minHeight: 0, height: '100%', display: 'flex', flexDirection: 'column', gap: 2 }}>
          {orderMode === 'spread' ? (
            <>
              {/* Mode toggle + Strategy selector in one compact row */}
              <div style={{
                display: 'flex', alignItems: 'center', gap: 4,
              }}>
                {/* SINGLE / MULTI toggle */}
                <div style={{
                  display: 'flex', borderRadius: 3, overflow: 'hidden',
                  border: '1px solid rgba(100,116,139,0.25)',
                  flexShrink: 0,
                }}>
                  <button
                    onClick={() => handleModeChange('single')}
                    style={{
                      padding: '4px 8px', border: 'none',
                      background: 'transparent',
                      color: 'var(--text-muted)',
                      fontWeight: 700, fontSize: 8, fontFamily: MONO, cursor: 'pointer',
                    }}
                  >SINGLE</button>
                  <button
                    onClick={() => handleModeChange('spread')}
                    style={{
                      padding: '4px 8px', border: 'none',
                      background: 'rgba(167,139,250,0.18)',
                      color: '#a78bfa',
                      fontWeight: 700, fontSize: 8, fontFamily: MONO, cursor: 'pointer',
                    }}
                  >MULTI</button>
                </div>
              </div>
              <SpreadPanel
                snapshot={snapshot ?? null}
                symbol={state.symbol}
                disabled={tradingDisabled}
                quickMode={quickBuyEnabled}
                selectedBroker={selectedBroker}
              />
            </>
          ) : (
            <>
              {/* Mode toggle inline with DirectionCard — zero extra height */}
              <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                <div style={{
                  display: 'flex', borderRadius: 3, overflow: 'hidden',
                  border: '1px solid rgba(100,116,139,0.25)',
                  flexShrink: 0,
                }}>
                  <button
                    onClick={() => handleModeChange('single')}
                    style={{
                      padding: '4px 8px', border: 'none',
                      background: orderMode === 'single' ? 'rgba(74,222,128,0.12)' : 'transparent',
                      color: orderMode === 'single' ? '#4ade80' : 'var(--text-muted)',
                      fontWeight: 700, fontSize: 8, fontFamily: MONO, cursor: 'pointer',
                    }}
                  >SINGLE</button>
                  <button
                    onClick={() => handleModeChange('spread')}
                    style={{
                      padding: '4px 8px', border: 'none',
                      background: 'transparent',
                      color: 'var(--text-muted)',
                      fontWeight: 700, fontSize: 8, fontFamily: MONO, cursor: 'pointer',
                    }}
                  >MULTI</button>
                </div>
                <div style={{ flex: 1 }}>
                  <DirectionCard />
                </div>
              </div>
              <ScalpPanel
                snapshot={snapshot ?? null}
                state={state}
                onStateChange={updateState}
                onBuy={handleBuyFromScalp}
                disabled={tradingDisabled}
                onCapitalChange={setTradingCapital}
                chainSelection={chainSelection}
                selectedBroker={selectedBroker}
              />
            </>
          )}
        </div>
      </div>

      {/* Row 4: Positions + Working Orders — horizontal bottom strip, fixed height */}
      <div style={{ flexShrink: 0, minHeight: 110, overflow: 'hidden' }}>
        {/* Spread mode: show promoted button to Spread Manager with count badge */}
        {orderMode === 'spread' && <SpreadManagerBadge />}
        <ActiveOrdersPanel
          ref={ordersPanelRef}
          disabled={tradingDisabled}
          onPositionsUpdate={handlePositionsUpdate}
          onOrdersUpdate={handleOrdersUpdate}
          onOrdersDataUpdate={handleOrdersDataUpdate}
          horizontal
          onEyeClick={(t) => setChartTarget({
            symbol: t.symbol,
            strike: t.strike,
            right: t.right,
            bid: t.bid ?? undefined,
            ask: t.ask ?? undefined,
            delta: t.delta ?? undefined,
          })}
        />
      </div>

      {/* Confirm Dialog */}
      <ConfirmDialog
        open={state.confirmDialogOpen}
        onClose={handleCloseConfirm}
        state={state}
        preflightResult={state.preflightResult}
        onPreflight={handlePreflight}
        onConfirm={handleConfirm}
        loading={loading}
        error={confirmError}
        liveBid={(() => {
          // Surface the current live bid for the selected strike so the
          // confirm dialog can show drift between click-time price and now.
          if (!snapshot || state.selectedStrike == null || !state.selectedRight) return null
          const rows = state.selectedRight === 'C' ? snapshot.calls : snapshot.puts
          const row = rows.find(r => r.strike === state.selectedStrike)
          return row?.bid ?? null
        })()}
      />

      {/* Pre-switch confirmation — removed: switch now fires directly.
          The 409 conflict path still surfaces SwitchConfirmDialog below. */}
      {pendingSwitch && null}

      {/* Instrument-switch confirm dialog — shown when there are open positions
          or working orders on the current instrument that would be left without
          a live chain view after switching. */}
      {switchConfirm && (
        <SwitchConfirmDialog
          target={switchConfirm.target}
          previous={switchConfirm.result.previous || ''}
          conflicts={switchConfirm.result.conflicts}
          message={switchConfirm.result.message || ''}
          onCancel={() => setSwitchConfirm(null)}
          onConfirm={() => {
            const target = switchConfirm.target
            setSwitchConfirm(null)
            void doSwitchInstrument(target, /*confirm*/ true)
          }}
        />
      )}

      {/* Switching banner — slim top strip, non-blocking.
          The chain stays visible (dimmed) beneath it while greeks warm. */}
      {switching && (
        <SwitchingBanner
          target={switching.target}
          startedAt={switching.startedAt}
          etaSeconds={switching.etaSeconds}
        />
      )}

      {/* ── Option Chart popup — 2-min HA candles + EMA8/21/50 + Moxy ── */}
      <OptionChartModal target={chartTarget} onClose={handleCloseChart} />

      {/* ═══ HOTKEY LEGEND ═══ */}
      {showHotkeys && (
        <div style={{
          position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.75)',
          display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 20000,
          backdropFilter: 'blur(3px)',
        }} onClick={() => setShowHotkeys(false)}>
          <div style={{
            background: 'linear-gradient(180deg, #0d1a2e 0%, #080f1c 100%)',
            border: '1px solid rgba(125,211,252,0.3)', borderRadius: 14,
            padding: '20px 28px', minWidth: 320, fontFamily: MONO,
            boxShadow: '0 20px 50px rgba(0,0,0,0.6)',
          }} onClick={e => e.stopPropagation()}>
            <div style={{ fontSize: 12, fontWeight: 900, color: '#7dd3fc', letterSpacing: '1.5px', textTransform: 'uppercase', marginBottom: 16, textAlign: 'center' }}>⌨ Keyboard Shortcuts</div>
            {[
              { key: 'Shift + X', desc: 'Cancel all working orders', color: '#f87171' },
              { key: 'Shift + F', desc: 'Flatten all positions (market sell)', color: '#f87171' },
              { key: 'Escape', desc: 'Close dialog / this panel', color: '#94a3b8' },
              { key: '?', desc: 'Toggle this shortcut panel', color: '#7dd3fc' },
            ].map(({ key, desc, color }) => (
              <div key={key} style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '8px 0', borderBottom: '1px solid rgba(255,255,255,0.04)' }}>
                <kbd style={{ background: 'rgba(255,255,255,0.06)', border: '1px solid rgba(255,255,255,0.12)', borderRadius: 4, padding: '3px 8px', fontSize: 11, fontWeight: 700, color: '#e2e8f0', fontFamily: MONO }}>{key}</kbd>
                <span style={{ fontSize: 10, color, fontWeight: 600 }}>{desc}</span>
              </div>
            ))}
            <div style={{ marginTop: 14, textAlign: 'center', fontSize: 9, color: '#475569' }}>
              Shortcuts are disabled when typing in input fields
            </div>
          </div>
        </div>
      )}

      {/* Hotkey hint — bottom-left corner */}
      <div style={{
        position: 'fixed', bottom: 6, left: 8, zIndex: 100,
        fontSize: 9, color: '#334155', fontFamily: MONO,
        cursor: 'pointer', opacity: 0.7,
      }} onClick={() => setShowHotkeys(true)} title="Press ? for keyboard shortcuts">
        ⌨ Press <kbd style={{ background: 'rgba(255,255,255,0.06)', border: '1px solid #1e293b', borderRadius: 2, padding: '0 3px', fontSize: 9 }}>?</kbd> for hotkeys
      </div>
    </div>
  )
}

/* ═══════════════════════════════════════════════════════════════════
   SwitchingBanner — slim non-blocking top strip during instrument switch.
   Replaces the old full-page overlay so the (dimmed) chain stays visible
   beneath, giving the operator context while greeks warm.
   ═══════════════════════════════════════════════════════════════════ */
function SwitchingBanner({ target, startedAt, etaSeconds }: {
  target: string; startedAt: number; etaSeconds: number
}) {
  const [elapsed, setElapsed] = useState(0)
  useEffect(() => {
    const t = setInterval(() => setElapsed(Math.round((Date.now() - startedAt) / 1000)), 500)
    return () => clearInterval(t)
  }, [startedAt])

  const remaining = Math.max(0, etaSeconds - elapsed)
  const pct = Math.min(100, (elapsed / Math.max(etaSeconds, 1)) * 100)

  return (
    <div style={{
      position: 'fixed', top: 0, left: 0, right: 0, zIndex: 9_500,
      background: 'linear-gradient(90deg, #070d1a 0%, #0a1220 50%, #070d1a 100%)',
      borderBottom: '1px solid rgba(125,211,252,0.30)',
      padding: '5px 16px',
      display: 'flex', alignItems: 'center', gap: 12,
      fontFamily: MONO,
      boxShadow: '0 2px 16px rgba(0,0,0,0.5)',
    }}>
      {/* Spinner */}
      <div style={{
        width: 14, height: 14, borderRadius: '50%',
        border: '2px solid rgba(125,211,252,0.20)',
        borderTopColor: '#7dd3fc',
        flexShrink: 0,
        animation: 'sw-spin 0.8s linear infinite',
      }} />

      <span style={{ fontSize: 9, fontWeight: 800, color: '#7dd3fc',
        letterSpacing: '1.5px', textTransform: 'uppercase', flexShrink: 0 }}>
        Switching to
      </span>
      <span style={{ fontSize: 14, fontWeight: 900, color: '#e2e8f0',
        letterSpacing: '0.5px', flexShrink: 0 }}>
        {target}
      </span>

      {/* Progress track */}
      <div style={{ flex: 1, height: 3, background: '#1e293b', borderRadius: 2,
        overflow: 'hidden', minWidth: 80, maxWidth: 240 }}>
        <div style={{
          height: '100%',
          width: `${pct}%`,
          background: 'linear-gradient(90deg, #3b82f6, #7dd3fc)',
          borderRadius: 2,
          transition: 'width 0.5s linear',
        }} />
      </div>

      <span style={{ fontSize: 9, color: '#64748b', flexShrink: 0 }}>
        {elapsed}s{remaining > 0 ? ` · ~${remaining}s left` : ' · almost ready'}
      </span>

      <span style={{ fontSize: 9, color: '#334155', flexShrink: 0, marginLeft: 4 }}>
        Chain below ↓
      </span>

      <style>{`
        @keyframes sw-spin { to { transform: rotate(360deg); } }
      `}</style>
    </div>
  )
}

/* ═══════════════════════════════════════════════════════════════════
   SwitchConfirmDialog — shown on backend 409 with conflict details
   ═══════════════════════════════════════════════════════════════════ */
function SwitchConfirmDialog({
  target, previous, conflicts, message, onCancel, onConfirm,
}: {
  target: string
  previous: string
  conflicts?: SwitchPreferredResult['conflicts']
  message: string
  onCancel: () => void
  onConfirm: () => void
}) {
  const positions = conflicts?.positions ?? []
  const workingOrders = conflicts?.working_orders ?? []
  return (
    <div style={{
      position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.7)',
      display: 'flex', alignItems: 'center', justifyContent: 'center',
      zIndex: 10_000, fontFamily: MONO,
    }} onClick={onCancel}>
      <div className="panel" style={{ minWidth: 440, maxWidth: 560, padding: 20 }}
           onClick={(e) => e.stopPropagation()}>
        <div style={{
          display: 'flex', justifyContent: 'space-between', alignItems: 'center',
          marginBottom: 12, paddingBottom: 8,
          borderBottom: '1px solid var(--border-panel)',
        }}>
          <span style={{
            fontWeight: 800, color: '#fbbf24', fontSize: '0.85rem',
            letterSpacing: '1px', textTransform: 'uppercase',
          }}>Confirm Instrument Switch</span>
          <button type="button" onClick={onCancel} style={{
            background: 'none', border: 'none', color: 'var(--text-muted)',
            cursor: 'pointer', fontSize: '1.05rem',
          }}>✕</button>
        </div>

        <div style={{
          fontSize: 12, color: '#cbd5e1',
          background: 'rgba(251,191,36,0.06)',
          border: '1px solid rgba(251,191,36,0.2)',
          borderRadius: 6, padding: '10px 12px', marginBottom: 12,
        }}>
          {message || `Switch from ${previous || '(unset)'} to ${target}?`}
        </div>

        {positions.length > 0 && (
          <div style={{ marginBottom: 10 }}>
            <div style={{ fontSize: 9, color: '#94a3b8', fontWeight: 700, textTransform: 'uppercase', marginBottom: 4 }}>
              Open positions on {previous} ({positions.length})
            </div>
            {positions.map((p, i) => (
              <div key={i} style={{ fontSize: 11, color: '#e2e8f0', padding: '2px 0' }}>
                · {p.symbol} {p.strike} {p.right} × {p.quantity}
              </div>
            ))}
          </div>
        )}

        {workingOrders.length > 0 && (
          <div style={{ marginBottom: 10 }}>
            <div style={{ fontSize: 9, color: '#94a3b8', fontWeight: 700, textTransform: 'uppercase', marginBottom: 4 }}>
              Working orders on {previous} ({workingOrders.length})
            </div>
            {workingOrders.map((o, i) => (
              <div key={i} style={{ fontSize: 11, color: '#e2e8f0', padding: '2px 0' }}>
                · #{o.order_id} {o.action} {o.symbol} × {o.qty} @ ${o.limit_price ?? '—'}
              </div>
            ))}
          </div>
        )}

        <div style={{
          fontSize: 10, color: '#94a3b8', marginTop: 8, marginBottom: 14,
          fontStyle: 'italic',
        }}>
          Position protection by con_id is unaffected. Working orders stay live at
          the broker. You'll lose the live chain view for {previous}.
        </div>

        <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
          <button type="button" onClick={onCancel} style={{
            padding: '7px 16px', borderRadius: 6,
            border: '1px solid var(--border-panel)', background: 'transparent',
            color: 'var(--text-muted)', fontWeight: 600, fontSize: '0.78rem',
            fontFamily: MONO, cursor: 'pointer',
          }}>Cancel</button>
          <button type="button" onClick={onConfirm} style={{
            padding: '7px 20px', borderRadius: 6,
            border: '1px solid rgba(251,191,36,0.6)',
            background: 'rgba(251,191,36,0.18)',
            color: '#fbbf24', fontWeight: 800, fontSize: '0.78rem',
            fontFamily: MONO, cursor: 'pointer',
          }}>Switch to {target}</button>
        </div>
      </div>
    </div>
  )
}

/* ═══════════════════════════════════════════════════════════════════
   PreSwitchConfirmDialog — always shown before initiating an instrument
   switch, regardless of whether there are open positions/orders.
   ═══════════════════════════════════════════════════════════════════ */
function PreSwitchConfirmDialog({
  target, current, onCancel, onConfirm,
}: {
  target: string
  current: string
  onCancel: () => void
  onConfirm: () => void
}) {
  return (
    <div style={{
      position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.7)',
      display: 'flex', alignItems: 'center', justifyContent: 'center',
      zIndex: 10_000, fontFamily: MONO,
    }} onClick={onCancel}>
      <div className="panel" style={{ minWidth: 380, maxWidth: 480, padding: 20 }}
           onClick={(e) => e.stopPropagation()}>
        <div style={{
          display: 'flex', justifyContent: 'space-between', alignItems: 'center',
          marginBottom: 12, paddingBottom: 8,
          borderBottom: '1px solid var(--border-panel)',
        }}>
          <span style={{
            fontWeight: 800, color: '#fbbf24', fontSize: '0.85rem',
            letterSpacing: '1px', textTransform: 'uppercase',
          }}>Switch Instrument?</span>
          <button type="button" onClick={onCancel} style={{
            background: 'none', border: 'none', color: 'var(--text-muted)',
            cursor: 'pointer', fontSize: '1.05rem',
          }}>✕</button>
        </div>

        <div style={{
          fontSize: 12, color: '#cbd5e1',
          background: 'rgba(251,191,36,0.06)',
          border: '1px solid rgba(251,191,36,0.2)',
          borderRadius: 6, padding: '10px 12px', marginBottom: 12,
        }}>
          Switch trading instrument from <strong style={{ color: '#e2e8f0' }}>{current}</strong> to{' '}
          <strong style={{ color: '#fbbf24' }}>{target}</strong>?
          <div style={{ marginTop: 6, fontSize: 11, color: '#94a3b8' }}>
            This will cancel current greek subscriptions and subscribe to the new
            instrument (~25s warmup).
          </div>        </div>

        <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
          <button type="button" onClick={onCancel} style={{
            padding: '7px 16px', borderRadius: 6,
            border: '1px solid var(--border-panel)', background: 'transparent',
            color: 'var(--text-muted)', fontWeight: 600, fontSize: '0.78rem',
            fontFamily: MONO, cursor: 'pointer',
          }}>Cancel</button>
          <button type="button" onClick={onConfirm} style={{
            padding: '7px 20px', borderRadius: 6,
            border: '1px solid rgba(251,191,36,0.6)',
            background: 'rgba(251,191,36,0.18)',
            color: '#fbbf24', fontWeight: 800, fontSize: '0.78rem',
            fontFamily: MONO, cursor: 'pointer',
          }}>Switch to {target}</button>
        </div>
      </div>
    </div>
  )
}
