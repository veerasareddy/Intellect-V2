/**
 * System Tuning Section — exposes hardcoded runtime knobs to the Config UI.
 *
 * Groups:
 *  1. Sync Intervals — price/options/positions/portfolio refresh cadence
 *  2. Preflight & Flow — greeks freshness, preflight cache, flow trend thresholds
 *  3. Watchdog & Retry — offline/stale detection, order retry behaviour
 *  4. Promotion Gates — paper→micro and micro→live thresholds
 *  5. Risk Rails — daily loss, consecutive losses, position limits, reject spike, dedup
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import {
  useConfigDomain,
  useSaveConfigDomain,
} from '../../../hooks/useConfig'
import { getV2CircuitBreakerStatus, resetV2CircuitBreaker } from '../../../services/api'
import type { ConfigSectionProps } from './types'
import {
  ConfigPanelCard,
  ConfigInputRow,
  ConfigRangeRow,
  LegacySaveArea,
  asNumber,
} from './shared'

function deepClone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value))
}

export function SystemTuningSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const { data, isLoading, error } = useConfigDomain('system_tuning', env)
  const saveMutation = useSaveConfigDomain('system_tuning', env)
  const [drafts, setDrafts] = useState<Record<string, unknown>>({})

  const values = (data?.data?.values || {}) as Record<string, unknown>
  const isDirty = Object.keys(drafts).length > 0

  useEffect(() => { setDrafts({}) }, [env])

  const getNum = (key: string, fallback: number) => {
    if (drafts[key] !== undefined) return asNumber(drafts[key], fallback)
    return asNumber(values[key], fallback)
  }
  const update = (key: string, raw: string | number) => {
    const v = typeof raw === 'string' ? Number(raw) : raw
    setDrafts(prev => ({ ...prev, [key]: v }))
  }

  const save = useCallback(async () => {
    try {
      const merged = deepClone(values) as Record<string, unknown>
      Object.entries(drafts).forEach(([k, v]) => { merged[k] = v })
      await saveMutation.mutateAsync(merged)
      setDrafts({})
      onConfigChanged()
      showToast('ok', `System tuning: ${Object.keys(drafts).length} setting(s) saved`)
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Save failed')
    }
  }, [values, drafts, saveMutation, onConfigChanged, showToast])

  // Register save for "Save & Apply"
  const saveRef = useRef(save)
  useEffect(() => { saveRef.current = save }, [save])
  useEffect(() => {
    if (!registerSave) return
    registerSave('system_tuning', isDirty ? () => saveRef.current() : null)
    return () => { registerSave('system_tuning', null) }
  }, [isDirty, registerSave])

  if (isLoading) return <div className="scanner-loading">Loading system tuning…</div>
  if (error) return <div className="scanner-loading">Unable to load system tuning: {(error as Error).message}</div>

  return (
    <div className="config-section-stack">

      {/* ── Sync Intervals ─────────────────────────────────────── */}
      <ConfigPanelCard
        title="Sync Intervals"
        subtitle="How often the runtime pushes data from IBKR to the UI. Lower = faster but more IBKR load."
        accent="blue"
      >
        <ConfigInputRow
          label="Price Sync"
          help="Seconds between price updates (default 0.3s = 300ms)"
          type="number"
          step={0.05}
          min={0.05}
          max={30}
          value={getNum('price_sync_interval', 0.3)}
          onChange={v => update('price_sync_interval', v)}
          suffix="sec"
        />
        <ConfigInputRow
          label="Options / Greeks Sync"
          help="Seconds between greeks updates (default 0.75s)"
          type="number"
          step={0.05}
          min={0.05}
          max={30}
          value={getNum('options_sync_interval', 0.75)}
          onChange={v => update('options_sync_interval', v)}
          suffix="sec"
        />
        <ConfigInputRow
          label="Positions Sync"
          help="Seconds between position/P&L updates (default 0.15s)"
          type="number"
          step={0.05}
          min={0.05}
          max={30}
          value={getNum('positions_sync_interval', 0.15)}
          onChange={v => update('positions_sync_interval', v)}
          suffix="sec"
        />
        <ConfigInputRow
          label="Portfolio Sync"
          help="Seconds between account value / day-trade count updates (default 2.0s)"
          type="number"
          step={0.1}
          min={0.5}
          max={30}
          value={getNum('portfolio_sync_interval', 2.0)}
          onChange={v => update('portfolio_sync_interval', v)}
          suffix="sec"
        />
      </ConfigPanelCard>

      {/* ── Preflight & Flow ───────────────────────────────────── */}
      <ConfigPanelCard
        title="Preflight & Flow Thresholds"
        subtitle="Controls how fresh data must be for trade entry and how flow trends are classified"
        accent="gold"
      >
        <ConfigInputRow
          label="Greeks Freshness Max"
          help="Maximum age of greeks (ms) before preflight warns. Default 5000ms."
          type="number"
          step={500}
          min={500}
          max={60000}
          value={getNum('greeks_freshness_max_ms', 5000)}
          onChange={v => update('greeks_freshness_max_ms', v)}
          suffix="ms"
        />
        <ConfigInputRow
          label="Preflight Validity"
          help="How long a preflight result stays cached (seconds). Default 30s."
          type="number"
          step={5}
          min={5}
          max={300}
          value={getNum('preflight_validity_seconds', 30)}
          onChange={v => update('preflight_validity_seconds', v)}
          suffix="sec"
        />
        <ConfigInputRow
          label="Bullish Ratio Threshold"
          help="Call/put ratio above this → BULLISH. Default 1.05."
          type="number"
          step={0.01}
          min={0.5}
          max={2.0}
          value={getNum('flow_trend_bullish_ratio', 1.05)}
          onChange={v => update('flow_trend_bullish_ratio', v)}
        />
        <ConfigInputRow
          label="Bearish Ratio Threshold"
          help="Call/put ratio below this → BEARISH. Default 0.95."
          type="number"
          step={0.01}
          min={0.5}
          max={2.0}
          value={getNum('flow_trend_bearish_ratio', 0.95)}
          onChange={v => update('flow_trend_bearish_ratio', v)}
        />
        <ConfigInputRow
          label="Signal Strength Threshold"
          help="Net premium above this → 'medium' signal. Default 1.0."
          type="number"
          step={0.1}
          min={0}
          max={100}
          value={getNum('flow_signal_strength_threshold', 1.0)}
          onChange={v => update('flow_signal_strength_threshold', v)}
        />
      </ConfigPanelCard>

      {/* ── Watchdog & Retry ───────────────────────────────────── */}
      <ConfigPanelCard
        title="Watchdog & Order Retry"
        subtitle="Controls when the watchdog declares data stale/offline and how failed orders are retried"
        accent="amber"
      >
        <ConfigRangeRow
          label="Watchdog Offline Threshold"
          help="Seconds before watchdog declares snapshot offline"
          min={10}
          max={300}
          step={5}
          value={getNum('watchdog_offline_seconds', 60)}
          onChange={v => update('watchdog_offline_seconds', v)}
          display={`${getNum('watchdog_offline_seconds', 60)}s`}
        />
        <ConfigRangeRow
          label="Watchdog Stale Threshold"
          help="Seconds before watchdog declares snapshot stale"
          min={1}
          max={30}
          step={1}
          value={getNum('watchdog_stale_seconds', 3)}
          onChange={v => update('watchdog_stale_seconds', v)}
          display={`${getNum('watchdog_stale_seconds', 3)}s`}
        />
        <ConfigInputRow
          label="Retry Backoff"
          help="Wait time before retrying a failed order (ms). Default 500ms."
          type="number"
          step={100}
          min={100}
          max={10000}
          value={getNum('retry_backoff_ms', 500)}
          onChange={v => update('retry_backoff_ms', v)}
          suffix="ms"
        />
        <ConfigRangeRow
          label="Max Retries Per Trade"
          help="Hard cap on order retry attempts. 0 = no retries."
          min={0}
          max={5}
          step={1}
          value={getNum('max_retries_per_trade', 1)}
          onChange={v => update('max_retries_per_trade', v)}
          display={`${getNum('max_retries_per_trade', 1)}`}
        />
      </ConfigPanelCard>

      {/* ── Promotion Gates ────────────────────────────────────── */}
      <ConfigPanelCard
        title="Promotion Gates"
        subtitle="Thresholds that must be met before promoting from paper → micro → live"
        accent="green"
      >
        <div style={{ padding: '4px 0 8px', color: '#94a3b8', fontSize: '0.82rem' }}>Paper → Micro</div>
        <ConfigInputRow
          label="Trade Window"
          help="Number of trades evaluated for paper → micro gate"
          type="number"
          min={10}
          max={1000}
          value={getNum('promotion_trade_window_paper', 50)}
          onChange={v => update('promotion_trade_window_paper', v)}
          suffix="trades"
        />
        <ConfigInputRow
          label="Min Fill Rate"
          help="Minimum fill rate % required"
          type="number"
          step={1}
          min={50}
          max={100}
          value={getNum('promotion_fill_rate_paper', 85)}
          onChange={v => update('promotion_fill_rate_paper', v)}
          suffix="%"
        />
        <ConfigInputRow
          label="Max Slippage"
          help="Maximum average slippage % allowed"
          type="number"
          step={0.5}
          min={0.1}
          max={50}
          value={getNum('promotion_slippage_max_paper', 5)}
          onChange={v => update('promotion_slippage_max_paper', v)}
          suffix="%"
        />
        <div style={{ padding: '12px 0 8px', color: '#94a3b8', fontSize: '0.82rem', borderTop: '1px solid #1e293b' }}>Micro → Live</div>
        <ConfigInputRow
          label="Trade Window"
          help="Number of trades evaluated for micro → live gate"
          type="number"
          min={10}
          max={1000}
          value={getNum('promotion_trade_window_live', 100)}
          onChange={v => update('promotion_trade_window_live', v)}
          suffix="trades"
        />
        <ConfigInputRow
          label="Min Fill Rate"
          help="Minimum fill rate % required"
          type="number"
          step={1}
          min={50}
          max={100}
          value={getNum('promotion_fill_rate_live', 90)}
          onChange={v => update('promotion_fill_rate_live', v)}
          suffix="%"
        />
        <ConfigInputRow
          label="Max Slippage"
          help="Maximum average slippage % allowed"
          type="number"
          step={0.5}
          min={0.1}
          max={50}
          value={getNum('promotion_slippage_max_live', 3)}
          onChange={v => update('promotion_slippage_max_live', v)}
          suffix="%"
        />
      </ConfigPanelCard>

      {/* ── Risk Rails ─────────────────────────────────────────── */}
      <ConfigPanelCard
        title="Risk Rails"
        subtitle="Safety circuit breakers that halt trading when thresholds are breached"
        accent="red"
      >
        <ConfigInputRow
          label="Daily Loss Cap"
          help="Dollar amount of daily loss before risk rails halt all trading"
          type="number"
          step={100}
          min={1}
          value={getNum('risk_daily_loss_cap', 1000)}
          onChange={v => update('risk_daily_loss_cap', v)}
          suffix="USD"
        />
        <ConfigRangeRow
          label="Consecutive Loss Threshold"
          help="Consecutive losing trades before halt"
          min={1}
          max={20}
          step={1}
          value={getNum('risk_consecutive_loss_threshold', 5)}
          onChange={v => update('risk_consecutive_loss_threshold', v)}
          display={`${getNum('risk_consecutive_loss_threshold', 5)} losses`}
        />
        <ConfigRangeRow
          label="Max Open Positions"
          help="Maximum simultaneous open positions (risk rails)"
          min={1}
          max={20}
          step={1}
          value={getNum('risk_max_open_positions', 3)}
          onChange={v => update('risk_max_open_positions', v)}
          display={`${getNum('risk_max_open_positions', 3)}`}
        />
        <ConfigRangeRow
          label="Max Daily Trades"
          help="Maximum trades per day before halt"
          min={1}
          max={100}
          step={1}
          value={getNum('risk_max_daily_trades', 20)}
          onChange={v => update('risk_max_daily_trades', v)}
          display={`${getNum('risk_max_daily_trades', 20)}`}
        />
        <ConfigInputRow
          label="Reject Spike Count"
          help="Number of rejects within the window that triggers halt"
          type="number"
          min={1}
          max={100}
          value={getNum('risk_reject_spike_count', 5)}
          onChange={v => update('risk_reject_spike_count', v)}
          suffix="rejects"
        />
        <ConfigInputRow
          label="Reject Spike Window"
          help="Window in minutes for reject spike detection"
          type="number"
          min={1}
          max={120}
          value={getNum('risk_reject_spike_window_min', 10)}
          onChange={v => update('risk_reject_spike_window_min', v)}
          suffix="min"
        />
        <ConfigInputRow
          label="Duplicate Order Window"
          help="Seconds within which duplicate orders are blocked"
          type="number"
          min={1}
          max={300}
          value={getNum('risk_duplicate_window_sec', 30)}
          onChange={v => update('risk_duplicate_window_sec', v)}
          suffix="sec"
        />
      </ConfigPanelCard>

      {/* ── V2 Execution Circuit Breaker ───────────────────────── */}
      <V2CircuitBreakerPanel />

      {/* ── Submit Fallback Defaults ───────────────────────────── */}
      <ConfigPanelCard
        title="Submit Fallback Defaults"
        subtitle="Used when config is missing at trade submission time — prevents silent failures"
        accent="amber"
      >
        <ConfigInputRow
          label="Fallback Target %"
          help="Default sell target profit % if config lookup fails. Default 50%."
          type="number"
          step={1}
          min={1}
          max={500}
          value={getNum('fallback_target_pct', 50)}
          onChange={v => update('fallback_target_pct', v)}
          suffix="%"
        />
        <ConfigInputRow
          label="Fallback Stop Loss %"
          help="Default stop loss % if config lookup fails. Default 100% (no stop)."
          type="number"
          step={5}
          min={1}
          max={500}
          value={getNum('fallback_stop_loss_pct', 100)}
          onChange={v => update('fallback_stop_loss_pct', v)}
          suffix="%"
        />
        <ConfigRangeRow
          label="Fallback Max Contracts"
          help="Default max contracts if config lookup fails"
          min={1}
          max={20}
          step={1}
          value={getNum('fallback_max_contracts', 2)}
          onChange={v => update('fallback_max_contracts', v)}
          display={`${getNum('fallback_max_contracts', 2)}`}
        />
        <ConfigInputRow
          label="Fallback Cooldown"
          help="Default cooldown minutes if config lookup fails"
          type="number"
          min={0}
          max={1440}
          value={getNum('fallback_cooldown_minutes', 30)}
          onChange={v => update('fallback_cooldown_minutes', v)}
          suffix="min"
        />
        <ConfigInputRow
          label="Fallback Spread Limit"
          help="Default max spread if config lookup fails"
          type="number"
          step={0.05}
          min={0.01}
          max={10}
          value={getNum('fallback_spread_limit', 0.5)}
          onChange={v => update('fallback_spread_limit', v)}
        />
        <ConfigInputRow
          label="Fallback Delta Target"
          help="Default delta target if config lookup fails. Default 0.50."
          type="number"
          step={0.05}
          min={0.05}
          max={0.95}
          value={getNum('fallback_delta_target', 0.5)}
          onChange={v => update('fallback_delta_target', v)}
        />
      </ConfigPanelCard>

      {/* ── IBKR Subscription Budget ──────────────────────────── */}
      <ConfigPanelCard
        title="IBKR Subscription Budget"
        subtitle="Controls how many market data lines IBKR allows and how fast operations are sent"
        accent="blue"
      >
        <ConfigRangeRow
          label="Max Subscription Lines"
          help="Maximum concurrent IBKR market data subscriptions. IBKR paper=100, live varies by plan."
          min={10}
          max={200}
          step={1}
          value={getNum('ibkr_max_subscription_lines', 64)}
          onChange={v => update('ibkr_max_subscription_lines', v)}
          display={`${getNum('ibkr_max_subscription_lines', 64)} lines`}
        />
        <ConfigRangeRow
          label="Max Ops / Second"
          help="Maximum subscription operations per second (throttle). Too high may trigger IBKR pacing violations."
          min={5}
          max={50}
          step={1}
          value={getNum('ibkr_max_ops_per_second', 15)}
          onChange={v => update('ibkr_max_ops_per_second', v)}
          display={`${getNum('ibkr_max_ops_per_second', 15)} ops/s`}
        />
      </ConfigPanelCard>

      {/* ── Chain Confidence ──────────────────────────────────── */}
      <ConfigPanelCard
        title="Chain Confidence Thresholds"
        subtitle="Controls when the health page reports chain data as high/medium/low confidence"
        accent="green"
      >
        <ConfigInputRow
          label="High Confidence — Min Strikes"
          help="Minimum loaded strikes for 'high' confidence. Default 15."
          type="number"
          min={1}
          max={100}
          value={getNum('chain_confidence_high_strikes', 15)}
          onChange={v => update('chain_confidence_high_strikes', v)}
        />
        <ConfigInputRow
          label="High Confidence — Min Greeks"
          help="Minimum live greeks streaming for 'high' confidence. Default 10."
          type="number"
          min={1}
          max={100}
          value={getNum('chain_confidence_high_greeks', 10)}
          onChange={v => update('chain_confidence_high_greeks', v)}
        />
        <ConfigInputRow
          label="Medium Confidence — Min Strikes"
          help="Minimum loaded strikes for 'medium' confidence. Default 10."
          type="number"
          min={1}
          max={100}
          value={getNum('chain_confidence_medium_strikes', 10)}
          onChange={v => update('chain_confidence_medium_strikes', v)}
        />
        <ConfigInputRow
          label="ATM Band Width"
          help="Points around ATM to check for strike coverage. Default ±25."
          type="number"
          min={5}
          max={200}
          value={getNum('chain_atm_band_width', 25)}
          onChange={v => update('chain_atm_band_width', v)}
          suffix="pts"
        />
        <ConfigInputRow
          label="Min Strike Span"
          help="Minimum point span across loaded strikes. Default 50."
          type="number"
          min={10}
          max={500}
          value={getNum('chain_min_strike_span', 50)}
          onChange={v => update('chain_min_strike_span', v)}
          suffix="pts"
        />
      </ConfigPanelCard>

      <LegacySaveArea
        isDirty={isDirty}
        onSave={save}
        pending={saveMutation.isPending}
        saveLabel="Save System Tuning"
      />
    </div>
  )
}


/* ── V2 Execution Circuit Breaker Status & Reset ──────────────── */

const CB_STAGES = ['strategy_evaluation', 'option_selection', 'wealth_sizing'] as const
// hunter_loop removed — HunterLoop retired; circuit breaker stage no longer exists

const STAGE_LABELS: Record<string, string> = {
  strategy_evaluation: 'Strategy Evaluation',
  option_selection: 'Option Selection',
  wealth_sizing: 'Wealth Sizing',
}

interface CbStageStatus {
  paused: boolean
  recent_failures: number
  paused_at: number | null
}

function V2CircuitBreakerPanel() {
  const [status, setStatus] = useState<Record<string, CbStageStatus> | null>(null)
  const [loading, setLoading] = useState(false)
  const [resetting, setResetting] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  const fetchStatus = useCallback(async () => {
    setLoading(true)
    setError(null)
    try {
      const res = await getV2CircuitBreakerStatus()
      setStatus(res.status ?? {})
    } catch (e: unknown) {
      setError((e as Error).message || 'Failed to fetch status')
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => { fetchStatus() }, [fetchStatus])

  const handleReset = async (stage: string) => {
    setResetting(stage)
    try {
      const res = await resetV2CircuitBreaker(stage)
      setStatus(res.status ?? {})
    } catch (e: unknown) {
      setError((e as Error).message || 'Reset failed')
    } finally {
      setResetting(null)
    }
  }

  const anyPaused = status ? Object.values(status).some(s => s.paused) : false

  return (
    <ConfigPanelCard
      title="V2 Execution Circuit Breaker"
      subtitle="Trips after 3 failures in 5 min per stage. Auto-resets after 5 min, or reset manually below."
      accent="red"
    >
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
        <span style={{ fontSize: 12, color: anyPaused ? '#f87171' : '#4ade80' }}>
          {loading ? '⏳ Loading…' : error ? `⚠️ ${error}` : anyPaused ? '🔴 One or more stages paused' : '🟢 All stages OK'}
        </span>
        <button
          onClick={fetchStatus}
          disabled={loading}
          style={{
            background: 'transparent', border: '1px solid #334155', borderRadius: 4,
            color: '#94a3b8', fontSize: 11, padding: '3px 10px', cursor: 'pointer',
          }}
        >
          Refresh
        </button>
      </div>

      {CB_STAGES.map(stage => {
        const info = status?.[stage]
        const paused = info?.paused ?? false
        const failures = info?.recent_failures ?? 0

        return (
          <div
            key={stage}
            style={{
              display: 'flex', alignItems: 'center', justifyContent: 'space-between',
              padding: '8px 0', borderTop: '1px solid #1e293b',
            }}
          >
            <div style={{ flex: 1 }}>
              <div style={{ fontSize: 13, color: paused ? '#f87171' : '#e2e8f0' }}>
                {paused ? '⛔' : '✅'} {STAGE_LABELS[stage] ?? stage}
              </div>
              <div style={{ fontSize: 11, color: '#64748b' }}>
                {paused ? 'PAUSED — blocking trades' : `OK — ${failures} recent failure${failures !== 1 ? 's' : ''}`}
              </div>
            </div>
            {paused && (
              <button
                onClick={() => handleReset(stage)}
                disabled={resetting === stage}
                style={{
                  background: '#7f1d1d', border: '1px solid #991b1b', borderRadius: 4,
                  color: '#fca5a5', fontSize: 11, padding: '4px 12px', cursor: 'pointer',
                  opacity: resetting === stage ? 0.5 : 1,
                }}
              >
                {resetting === stage ? 'Resetting…' : 'Reset'}
              </button>
            )}
          </div>
        )
      })}

      {anyPaused && (
        <div style={{ marginTop: 10, display: 'flex', justifyContent: 'flex-end' }}>
          <button
            onClick={async () => {
              for (const stage of CB_STAGES) {
                if (status?.[stage]?.paused) await handleReset(stage)
              }
            }}
            disabled={resetting !== null}
            style={{
              background: '#7f1d1d', border: '1px solid #991b1b', borderRadius: 4,
              color: '#fca5a5', fontSize: 12, padding: '5px 16px', cursor: 'pointer',
              opacity: resetting !== null ? 0.5 : 1,
            }}
          >
            Reset All Paused
          </button>
        </div>
      )}
    </ConfigPanelCard>
  )
}
