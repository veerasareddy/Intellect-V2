/**
 * PortfolioRiskPage — production-grade portfolio, risk, and account view.
 *
 * Single data source: GET /api/views/portfolio-risk (polled every 2s for live updates).
 * No legacy WebSocket dependency.
 *
 * Layout:
 *   Header: AppPageHeader with runtime/broker status chips
 *   Hero: Net Liq, Today P/L, Daily P/L, Positions, Margin
 *   Grid: Account | P&L | Positions | Today Analytics
 *   Trade Log: closed trades with real P/L, TradeRefBadge → Story tab
 */

import { useState, useMemo } from 'react'
import { TradeRefBadge } from '../components/TradeRefBadge'
import { EmptyState } from '../components/common/EmptyState'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { DataSourceChip } from '../components/DataSourceBadge'
import { AccountGrowthChart } from '../components/common/AccountGrowthChart'
import { AiPostmortemModal } from '../components/trading/AiPostmortemModal'
import { useApi } from '../hooks/useApi'
import { brokerBadge } from '../utils/brokerBadge'
import { tradeLogFingerprint } from '../utils/tradeLogFingerprint'

// ── Types matching /api/views/portfolio-risk response ──

interface SystemState {
  running: boolean
  broker_connected: boolean
  environment: string
  dry_run: boolean
  shutdown?: boolean
}

interface AccountData {
  net_liq?: number | null
  cash?: number | null
  pos_val?: number | null
  margin?: number | null
  margin_pct?: number | null
  buying_power?: number | null
  available?: number | null
  excess?: number | null
  day_trades_remaining?: number | null
  all_null?: boolean
  // Paper environment additions: real wealth-state numbers
  wealth_model?: string
  wealth_week?: number
  wealth_phase?: string
  wealth_seed?: number
  withdrawn?: number
}

interface PnLData {
  unrealized?: number | null
  realized?: number | null
  combined?: number | null
  daily?: number | null
  today_trades?: number | null
}

interface PositionsSummary {
  open?: number | null
  total_contracts?: number | null
  winners?: number | null
  losers?: number | null
  best?: string | null
  worst?: string | null
}

interface TradeAnalytics {
  total?: number | null
  wins?: number | null
  losses?: number | null
  win_rate?: number | null
  gross_pnl?: number | null
  avg_win?: number | null
  avg_loss?: number | null
  avg_hold?: string | null
}

interface TradeLogEntry {
  trade_id?: string | null
  session_trade_num?: number | null
  num?: number | null
  contract?: string | null
  strategy?: string | null
  direction?: string | null
  qty?: number | string | null
  entry_price?: number | null
  exit_price?: number | null
  pnl?: number | null
  pct?: number | null
  outcome?: string | null
  entry_time?: string | null
  hold_seconds?: number | null
  environment?: string | null
  broker?: string | null
}

interface PortfolioRiskResponse {
  status: string
  generated_at: string
  data_source: string
  data: {
    system: SystemState
    account: AccountData
    pnl: PnLData
    positions_summary: PositionsSummary
    trade_analytics: TradeAnalytics
    risk_summary: { total_open_positions: number; total_unrealized_pnl: number; largest_single_loss: number }
    open_positions: any[]
    trade_log: TradeLogEntry[]
    tradier_account?: {
      connected: boolean
      account_id: string
      environment: string
      net_liquidation: number
      buying_power: number
      cash_balance: number
      broker_name: string
      today_pl?: number | null
      all_time_pl?: number | null
      error?: string | null
    } | null
    tastytrade_account?: {
      connected: boolean
      account_id: string
      environment: string
      net_liquidation: number
      buying_power: number
      cash_balance: number
      broker_name: string
      today_pl?: number | null
      all_time_pl?: number | null
    } | null
    schwab_account?: {
      connected: boolean
      account_id: string
      environment: string
      net_liquidation: number
      buying_power: number
      cash_balance: number
      broker_name: string
      today_pl?: number | null
      all_time_pl?: number | null
    } | null
  }
}

// ── Formatting ──

function fmtMoney(val: number | null | undefined, sign = false): string {
  if (val == null || Number.isNaN(val)) return '—'
  const abs = Math.abs(val)
  const formatted = abs.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
  if (val < 0) return `-$${formatted}`
  if (sign && val > 0) return `+$${formatted}`
  return `$${formatted}`
}

function fmtRounded(val: number | null | undefined): string {
  if (val == null || Number.isNaN(val)) return '—'
  return `$${Math.round(val).toLocaleString('en-US')}`
}

function fmtPct(val: number | null | undefined): string {
  if (val == null || Number.isNaN(val)) return '—'
  return `${val.toFixed(1)}%`
}

function pnlColor(val: number | null | undefined): string {
  if (val == null || val === 0) return '#a9b7d4'
  return val > 0 ? '#22c55e' : '#ef4444'
}

function envLabel(env?: string | null): string {
  if (!env) return 'PAPER'
  return env.toUpperCase().startsWith('LIVE') ? 'LIVE' : 'PAPER'
}

function outcomeIcon(outcome?: string | null, pnl?: number | null): string {
  if (!outcome) {
    // No close reason — infer from P/L
    if (pnl != null && pnl < 0) return '🛑'
    if (pnl != null && pnl > 0) return '✅'
    return '⏳'
  }
  const l = outcome.toLowerCase()
  if (l === 'position_closed' || l === 'closed') return '🔸'
  if (l === 'target_price_hit' || l === 'target_hit' || l === 'success' || l === 'win' || l === 'target') return '✅'
  if (l === 'stop_price_hit' || l === 'stop_triggered' || l === 'stop') return '🛑'
  if (l === 'manual_close' || l === 'operator_close' || l === 'eod_close' || l === 'manual' || l === 'manual exit' || l === 'eod close') return '🔸'
  if (l === 'operator cancel') return '🔸'
  if (l === 'pending' || l === 'buy_filled' || l === 'sell_submitted') return '⏳'
  // ── Named exit mechanisms — broker confirmed flat, profit or loss ──────────
  // broker_zero_recovery: broker confirmed position = 0, bounded recovery path.
  // This is a CLEAN close — target filled and confirmed. Show P/L outcome.
  if (l === 'broker_zero_recovery' || l === 'broker_zero_recovery_timeout') {
    if (pnl != null && pnl > 0) return '✅'
    if (pnl != null && pnl < 0) return '🛑'
    return '🔸'
  }
  // Shield exits — the shield fired and closed the position
  if (l === 'rapid_shield_close' || l === 'scalper_shield_close') return '⚡'
  if (l === 'day_shield_close') return '🛡'
  if (l === 'rapid_shield_max_hold' || l === 'scalper_shield_max_hold' || l === 'day_shield_max_hold') return '⏱'
  if (l === 'rapid_shield_time_stop' || l === 'scalper_shield_time_stop' || l === 'day_shield_time_stop') return '⏱'
  if (l === 'rapid_shield_hard_stop' || l === 'scalper_shield_hard_stop' || l === 'day_shield_hard_stop') return '🛑'
  if (l === 'loss_protection_close' || l === 'loss_protection') return '🛡'
  if (l === 'watchdog_breakeven') return '🔄'
  if (l === 'eod_330_force_close') return '🕐'
  if (l === 'kill_switch') return '🔴'
  if (l === 'system_error' || l === 'system_restart' || l === 'restart_recovery') return '⚠️'
  if (l === 'contract_expired' || l === 'expired') return pnl != null && pnl >= 0 ? '🔸' : '💀'
  // Unknown — infer from P/L rather than showing a misleading ❌
  if (pnl != null && pnl > 0) return '✅'
  if (pnl != null && pnl < 0) return '🛑'
  return '📋'
}

function fmtTime(val?: string | null): string {
  if (!val) return '—'
  try {
    const d = new Date(val)
    return d.toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })
  } catch { return '—' }
}

function fmtHold(seconds?: number | null): string {
  // Always show "Xm Ys" for sub-hour durations so 0DTE held times read
  // consistently (e.g. `0m 17s`, `15m 13s`). Matches the canonical
  // `format_hold` in backend/app/services/hold_time.py.
  if (seconds == null || seconds < 0) return '—'
  const total = Math.round(seconds)
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  if (h > 0) return `${h}h ${m}m ${s}s`
  return `${m}m ${s}s`
}

// ── Sub-components ──

function HeroCard({ value, label, color, accent }: { value: string; label: string; color?: string; accent?: boolean }) {
  const borderColor = accent ? '#c9a84c55' : '#1e293b'
  const glowShadow = accent ? '0 0 20px rgba(201,168,76,0.08), inset 0 1px 0 rgba(201,168,76,0.1)' : 'inset 0 1px 0 rgba(255,255,255,0.03)'
  return (
    <div style={{
      flex: '1 1 150px', minWidth: 130, position: 'relative',
      background: 'linear-gradient(160deg, #111d33 0%, #0c1525 50%, #0a1220 100%)',
      border: `1px solid ${borderColor}`, borderRadius: 12, padding: '16px 18px',
      boxShadow: glowShadow,
      transition: 'border-color 0.3s ease, box-shadow 0.3s ease',
    }}>
      {accent && <div style={{ position: 'absolute', top: 0, left: '15%', right: '15%', height: 1, background: 'linear-gradient(90deg, transparent, #c9a84c88, transparent)' }} />}
      <div style={{ color: '#7a8ba8', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase', marginBottom: 6 }}>{label}</div>
      <div style={{ color: color || '#edf3ff', fontSize: '1.3rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace', letterSpacing: '-0.3px' }}>{value}</div>
    </div>
  )
}

function MetricRow({ label, value, color }: { label: string; value: string; color?: string }) {
  return (
    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '5px 0', fontSize: '0.82rem', borderBottom: '1px solid #1e293b22' }}>
      <span style={{ color: '#7a8ba8', fontWeight: 500 }}>{label}</span>
      <span style={{ color: color || '#edf3ff', fontWeight: 700, fontFamily: 'ui-monospace, monospace', letterSpacing: '-0.2px' }}>{value}</span>
    </div>
  )
}

function SectionCard({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div style={{
      position: 'relative',
      background: 'linear-gradient(160deg, #111d33 0%, #0c1525 50%, #0a1220 100%)',
      border: '1px solid #1e293b', borderRadius: 12, padding: '18px 20px',
      boxShadow: 'inset 0 1px 0 rgba(255,255,255,0.03), 0 4px 16px rgba(0,0,0,0.2)',
    }}>
      <div style={{ position: 'absolute', top: 0, left: '10%', right: '10%', height: 1, background: 'linear-gradient(90deg, transparent, #c9a84c33, transparent)' }} />
      <div style={{ color: '#c9a84c', fontSize: '0.68rem', fontWeight: 800, letterSpacing: '1px', marginBottom: 12, display: 'flex', alignItems: 'center', gap: 8 }}>
        {title}
        <div style={{ flex: 1, height: 1, background: 'linear-gradient(90deg, #c9a84c22, transparent)' }} />
      </div>
      {children}
    </div>
  )
}

// ── Main Component ──

const POLL_MS = 2000

export function PortfolioRiskPage() {
  const { data: queryData } = useApi<PortfolioRiskResponse>(
    ['portfolio-risk'],
    '/api/views/portfolio-risk',
    POLL_MS,
  )
  const [tradePage, setTradePage] = useState(0)
  const [postmortemTrade, setPostmortemTrade] = useState<{ tradeId: string; label: string } | null>(null)

  const data = queryData?.data ?? null
  const status = queryData?.status ?? 'offline'
  const generatedAt = queryData?.generated_at ?? null
  const dataSource = queryData?.data_source ?? ''

  const system = data?.system ?? { running: false, broker_connected: false, environment: 'paper', dry_run: false }
  const account = data?.account ?? {}
  const pnl = data?.pnl ?? {}
  const positions = data?.positions_summary ?? {}
  const analytics = data?.trade_analytics ?? {}
  const tradierAccount = data?.tradier_account ?? null
  const tastytradeAccount = data?.tastytrade_account ?? null
  const schwabAccount = data?.schwab_account ?? null

  // Memoize trade log by its content fingerprint (first trade_id + last trade_id + length).
  // This prevents React from re-rendering 100 table rows every 2s when trades haven't changed.
  // Without this, each poll creates a new array reference → full table reconciliation → GC pressure
  // → eventual Chrome tab crash on long-running sessions.
  const rawTrades = data?.trade_log ?? []
  const tradesFingerprint = tradeLogFingerprint(rawTrades)
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const trades = useMemo(() => rawTrades, [tradesFingerprint])
  const env = envLabel(system.environment)

  return (
    <div style={{ padding: '0', color: '#edf3ff', fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace", fontSize: 12 }}>
      <AppPageHeader
        title="Portfolio & Risk"
        environment={env}
        subtitle={generatedAt ? `Live · ${new Date(generatedAt).toLocaleTimeString()}` : ''}
      >
        <PageHeaderChip tone={system.running && !system.shutdown ? 'live' : 'offline'}>
          {system.running && !system.shutdown ? 'Runtime Running' : 'Runtime Stopped'}
        </PageHeaderChip>
        <PageHeaderChip tone={system.broker_connected ? 'live' : 'offline'}>
          {system.broker_connected ? 'Broker Connected' : 'Broker Offline'}
        </PageHeaderChip>
        <DataSourceChip info={{ source: dataSource === 'runtime_store+lifecycle_db' ? 'runtime_store' : dataSource }} />
        <PageHeaderChip tone={status === 'live' ? 'live' : 'offline'}>
          Feed {status.toUpperCase()}
        </PageHeaderChip>
        {system.dry_run ? <PageHeaderChip tone="warn">DRY RUN</PageHeaderChip> : null}
        {env === 'LIVE' && !system.dry_run ? <PageHeaderChip tone="offline">🔴 LIVE</PageHeaderChip> : null}
      </AppPageHeader>

      {status === 'error' && !data && (
        <div style={{ padding: '40px 24px', textAlign: 'center' }}>
          <div style={{
            background: 'linear-gradient(135deg,#1a0f0f 0%,#0f172a 100%)',
            border: '1px solid #ef444466', borderRadius: 14,
            padding: '24px 28px', maxWidth: 520, margin: '0 auto',
            boxShadow: '0 0 24px rgba(239,68,68,0.15)',
          }}>
            <div style={{ fontSize: 18, fontWeight: 800, color: '#ef4444', marginBottom: 10 }}>
              ⚠ Data Unavailable
            </div>
            <div style={{ fontSize: 12, color: '#94a3b8', lineHeight: 1.6 }}>
              Backend returned an error. This can happen when the database is temporarily unavailable or corrupted.
              The page will auto-retry every 2 seconds.
            </div>
            <button type="button" onClick={() => window.location.reload()}
              style={{
                marginTop: 16, padding: '8px 18px', borderRadius: 8,
                background: '#c9a84c22', border: '1px solid #c9a84c66',
                color: '#c9a84c', fontWeight: 700, cursor: 'pointer', fontSize: 12,
              }}>
              ↻ Retry Now
            </button>
          </div>
        </div>
      )}

      <div style={{ padding: '12px 18px' }}>
        {/* ═══ MULTI-BROKER OVERVIEW ═══ */}
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 14, marginBottom: 16 }}>

          {/* ── IBKR Panel (Primary) ── */}
          <div style={{
            background: 'linear-gradient(160deg, #0d1526 0%, #111d35 50%, #0c1220 100%)',
            border: '1px solid rgba(201, 168, 76, 0.12)',
            borderRadius: 14, padding: '18px 22px', position: 'relative', overflow: 'hidden',
            boxShadow: '0 4px 24px rgba(0,0,0,0.3), inset 0 1px 0 rgba(255,255,255,0.03)',
          }}>
            <div style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 1, background: 'linear-gradient(90deg, transparent, rgba(201,168,76,0.4), transparent)' }} />
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
              <span style={{ width: 9, height: 9, borderRadius: '50%', background: system.broker_connected ? '#c9a84c' : '#475569', boxShadow: system.broker_connected ? '0 0 8px rgba(201,168,76,0.6)' : 'none', border: '1.5px solid rgba(201,168,76,0.3)' }} />
              <span style={{ color: '#f0e6c8', fontSize: '0.78rem', fontWeight: 700, letterSpacing: '2px' }}>IBKR</span>
              <div style={{ marginLeft: 'auto', background: 'rgba(201,168,76,0.08)', borderRadius: 6, padding: '2px 8px', border: '1px solid rgba(201,168,76,0.1)' }}>
                <span style={{ color: '#8b7a3a', fontSize: '0.58rem', fontWeight: 600, letterSpacing: '0.5px' }}>{system.environment || 'paper'} \u00b7 {system.broker_connected ? 'connected' : 'offline'}</span>
              </div>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
              <div>
                <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Net Liquidation</div>
                <div style={{ color: '#f1f5f9', fontSize: '1.2rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{fmtRounded(account.net_liq)}</div>
              </div>
              <div>
                <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Buying Power</div>
                <div style={{ color: '#c9a84c', fontSize: '1.2rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{fmtRounded(account.buying_power)}</div>
              </div>
              <div>
                <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Today P/L</div>
                <div style={{ color: pnlColor(pnl.today_trades), fontSize: '0.88rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(pnl.today_trades, true)}</div>
              </div>
              <div>
                <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Positions</div>
                <div style={{ color: '#e2e8f0', fontSize: '0.88rem', fontWeight: 700 }}>{positions.open ?? 0} open</div>
              </div>
              <div>
                <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Cash</div>
                <div style={{ color: '#94a3b8', fontSize: '0.82rem', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(account.cash)}</div>
              </div>
              <div>
                <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Day Trades Left</div>
                <div style={{ color: account.day_trades_remaining != null && account.day_trades_remaining < 0 ? '#67b8e3' : account.day_trades_remaining != null && account.day_trades_remaining >= 2 ? '#7fb8a0' : account.day_trades_remaining === 1 ? '#e2c87a' : account.day_trades_remaining === 0 ? '#d4807a' : '#64748b', fontSize: '0.82rem', fontWeight: 700 }}>
                  {account.day_trades_remaining == null ? '\u2014' : account.day_trades_remaining < 0 ? '\u221e' : `${account.day_trades_remaining} / 3`}
                </div>
              </div>
              {analytics.gross_pnl != null && (
                <div style={{ gridColumn: 'span 2' }}>
                  <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>All-Time P/L</div>
                  <div style={{ color: pnlColor(analytics.gross_pnl), fontSize: '0.88rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(analytics.gross_pnl, true)}</div>
                </div>
              )}
            </div>
          </div>

          {/* ── Tastytrade Panel ── */}
          {(() => {
            const tt = tastytradeAccount
            const ttConnected = tt && tt.connected
            // Not configured at all (null) → compact placeholder, not a full empty card
            if (!tt) return (
              <div style={{ background: 'rgba(13,21,38,0.4)', border: '1px solid rgba(30,41,59,0.35)', borderRadius: 14, padding: '12px 16px', display: 'flex', alignItems: 'center', gap: 8, opacity: 0.5 }}>
                <span style={{ width: 7, height: 7, borderRadius: '50%', background: '#334155', border: '1.5px solid rgba(100,116,139,0.3)', flexShrink: 0 }} />
                <span style={{ color: '#475569', fontSize: '0.72rem', fontWeight: 700, letterSpacing: '1.5px' }}>TASTYTRADE</span>
                <span style={{ marginLeft: 'auto', color: '#334155', fontSize: '0.65rem', fontStyle: 'italic' }}>not configured</span>
              </div>
            )
            return (
              <div style={{
                background: 'linear-gradient(160deg, #0d1526 0%, #111d35 50%, #0c1220 100%)',
                border: `1px solid ${ttConnected ? 'rgba(201,168,76,0.12)' : 'rgba(30,41,59,0.6)'}`,
                borderRadius: 14,
                padding: '18px 22px',
                position: 'relative',
                overflow: 'hidden',
                boxShadow: '0 4px 24px rgba(0,0,0,0.3), inset 0 1px 0 rgba(255,255,255,0.03)',
              }}>
                <div style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 1, background: ttConnected ? 'linear-gradient(90deg, transparent, rgba(201,168,76,0.4), transparent)' : 'transparent' }} />
                <div style={{ position: 'absolute', top: -30, right: -30, width: 80, height: 80, borderRadius: '50%', background: ttConnected ? 'radial-gradient(circle, rgba(201,168,76,0.04) 0%, transparent 70%)' : 'none' }} />
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
                  <span style={{ width: 9, height: 9, borderRadius: '50%', background: ttConnected ? '#c9a84c' : '#475569', boxShadow: ttConnected ? '0 0 8px rgba(201,168,76,0.6)' : 'none', border: '1.5px solid rgba(201,168,76,0.3)' }} />
                  <span style={{ color: '#f0e6c8', fontSize: '0.78rem', fontWeight: 700, letterSpacing: '2px' }}>TASTYTRADE</span>
                  <div style={{ marginLeft: 'auto', background: 'rgba(201,168,76,0.08)', borderRadius: 6, padding: '2px 8px', border: '1px solid rgba(201,168,76,0.1)' }}>
                    <span style={{ color: '#8b7a3a', fontSize: '0.58rem', fontWeight: 600, letterSpacing: '0.5px' }}>
                      {tt?.account_id || '—'} · {tt?.environment || '—'}
                    </span>
                  </div>
                </div>
                {ttConnected ? (
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Net Liquidation</div>
                      <div style={{ color: '#f1f5f9', fontSize: '1.2rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(tt.net_liquidation)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Buying Power</div>
                      <div style={{ color: '#c9a84c', fontSize: '1.2rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(tt.buying_power)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Cash</div>
                      <div style={{ color: '#94a3b8', fontSize: '0.88rem', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(tt.cash_balance)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Today P/L</div>
                      <div style={{ color: pnlColor(tt.today_pl), fontSize: '0.88rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{tt.today_pl != null ? fmtMoney(tt.today_pl, true) : '—'}</div>
                    </div>
                    {tt.all_time_pl != null && (
                      <div style={{ gridColumn: 'span 2' }}>
                        <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>All-Time P/L</div>
                        <div style={{ color: pnlColor(tt.all_time_pl), fontSize: '0.88rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(tt.all_time_pl, true)}</div>
                      </div>
                    )}
                  </div>
                ) : (
                  <div style={{ color: '#586882', fontSize: '0.75rem', padding: '20px 0', textAlign: 'center', fontStyle: 'italic' }}>
                    Not Connected
                  </div>
                )}
              </div>
            )
          })()}

          {/* ── Tradier Panel ── */}
          {(() => {
            const tr = tradierAccount
            const trConnected = tr && tr.connected
            if (!tr) return (
              <div style={{ background: 'rgba(13,21,38,0.4)', border: '1px solid rgba(30,41,59,0.35)', borderRadius: 14, padding: '12px 16px', display: 'flex', alignItems: 'center', gap: 8, opacity: 0.5 }}>
                <span style={{ width: 7, height: 7, borderRadius: '50%', background: '#334155', border: '1.5px solid rgba(100,116,139,0.3)', flexShrink: 0 }} />
                <span style={{ color: '#475569', fontSize: '0.72rem', fontWeight: 700, letterSpacing: '1.5px' }}>TRADIER</span>
                <span style={{ marginLeft: 'auto', color: '#334155', fontSize: '0.65rem', fontStyle: 'italic' }}>not configured</span>
              </div>
            )
            return (
              <div style={{
                background: 'linear-gradient(160deg, #0d1526 0%, #111d35 50%, #0c1220 100%)',
                border: `1px solid ${trConnected ? 'rgba(201,168,76,0.12)' : 'rgba(30,41,59,0.6)'}`,
                borderRadius: 14,
                padding: '18px 22px',
                position: 'relative',
                overflow: 'hidden',
                boxShadow: '0 4px 24px rgba(0,0,0,0.3), inset 0 1px 0 rgba(255,255,255,0.03)',
              }}>
                <div style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 1, background: trConnected ? 'linear-gradient(90deg, transparent, rgba(201,168,76,0.4), transparent)' : 'transparent' }} />
                <div style={{ position: 'absolute', top: -30, right: -30, width: 80, height: 80, borderRadius: '50%', background: trConnected ? 'radial-gradient(circle, rgba(201,168,76,0.04) 0%, transparent 70%)' : 'none' }} />
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
                  <span style={{ width: 9, height: 9, borderRadius: '50%', background: trConnected ? '#c9a84c' : '#475569', boxShadow: trConnected ? '0 0 8px rgba(201,168,76,0.6)' : 'none', border: '1.5px solid rgba(201,168,76,0.3)' }} />
                  <span style={{ color: '#f0e6c8', fontSize: '0.78rem', fontWeight: 700, letterSpacing: '2px' }}>TRADIER</span>
                  <div style={{ marginLeft: 'auto', background: 'rgba(201,168,76,0.08)', borderRadius: 6, padding: '2px 8px', border: '1px solid rgba(201,168,76,0.1)' }}>
                    <span style={{ color: '#8b7a3a', fontSize: '0.58rem', fontWeight: 600, letterSpacing: '0.5px' }}>
                      {tr?.account_id || '—'} · {tr?.environment || '—'}
                    </span>
                  </div>
                </div>
                {trConnected ? (
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Net Liquidation</div>
                      <div style={{ color: '#f1f5f9', fontSize: '1.2rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(tr.net_liquidation)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Buying Power</div>
                      <div style={{ color: '#c9a84c', fontSize: '1.2rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(tr.buying_power)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Cash</div>
                      <div style={{ color: '#94a3b8', fontSize: '0.88rem', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(tr.cash_balance)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Today P/L</div>
                      <div style={{ color: pnlColor(tr.today_pl), fontSize: '0.88rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{tr.today_pl != null ? fmtMoney(tr.today_pl, true) : '—'}</div>
                    </div>
                    {tr.all_time_pl != null && (
                      <div style={{ gridColumn: 'span 2' }}>
                        <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>All-Time P/L</div>
                        <div style={{ color: pnlColor(tr.all_time_pl), fontSize: '0.88rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(tr.all_time_pl, true)}</div>
                      </div>
                    )}
                  </div>
                ) : (
                  <div style={{ color: tr?.error === 'token_expired' ? '#fbbf24' : '#586882', fontSize: '0.75rem', padding: '20px 0', textAlign: 'center', fontStyle: 'italic' }}>
                    {tr?.error === 'token_expired' ? '⚠ Token Expired — refresh in Tradier dashboard' : 'Not Connected'}
                  </div>
                )}
              </div>
            )
          })()}

          {/* ── Schwab Panel ── */}
          {(() => {
            const sc = schwabAccount
            const scConnected = sc && sc.connected
            if (!sc) return (
              <div style={{ background: 'rgba(13,21,38,0.4)', border: '1px solid rgba(30,41,59,0.35)', borderRadius: 14, padding: '12px 16px', display: 'flex', alignItems: 'center', gap: 8, opacity: 0.5 }}>
                <span style={{ width: 7, height: 7, borderRadius: '50%', background: '#334155', border: '1.5px solid rgba(100,116,139,0.3)', flexShrink: 0 }} />
                <span style={{ color: '#475569', fontSize: '0.72rem', fontWeight: 700, letterSpacing: '1.5px' }}>SCHWAB</span>
                <span style={{ marginLeft: 'auto', color: '#334155', fontSize: '0.65rem', fontStyle: 'italic' }}>not configured</span>
              </div>
            )
            return (
              <div style={{
                background: 'linear-gradient(160deg, #0d1526 0%, #111d35 50%, #0c1220 100%)',
                border: `1px solid ${scConnected ? 'rgba(201,168,76,0.12)' : 'rgba(30,41,59,0.6)'}`,
                borderRadius: 14, padding: '18px 22px', position: 'relative', overflow: 'hidden',
                boxShadow: '0 4px 24px rgba(0,0,0,0.3), inset 0 1px 0 rgba(255,255,255,0.03)',
              }}>
                <div style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 1, background: scConnected ? 'linear-gradient(90deg, transparent, rgba(201,168,76,0.4), transparent)' : 'transparent' }} />
                <div style={{ position: 'absolute', top: -30, right: -30, width: 80, height: 80, borderRadius: '50%', background: scConnected ? 'radial-gradient(circle, rgba(201,168,76,0.04) 0%, transparent 70%)' : 'none' }} />
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
                  <span style={{ width: 9, height: 9, borderRadius: '50%', background: scConnected ? '#c9a84c' : '#475569', boxShadow: scConnected ? '0 0 8px rgba(201,168,76,0.6)' : 'none', border: '1.5px solid rgba(201,168,76,0.3)' }} />
                  <span style={{ color: '#f0e6c8', fontSize: '0.78rem', fontWeight: 700, letterSpacing: '2px' }}>SCHWAB</span>
                  <div style={{ marginLeft: 'auto', background: 'rgba(201,168,76,0.08)', borderRadius: 6, padding: '2px 8px', border: '1px solid rgba(201,168,76,0.1)' }}>
                    <span style={{ color: '#8b7a3a', fontSize: '0.58rem', fontWeight: 600, letterSpacing: '0.5px' }}>{sc?.account_id || '—'} · {sc?.environment || '—'}</span>
                  </div>
                </div>
                {scConnected ? (
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Net Liquidation</div>
                      <div style={{ color: '#f1f5f9', fontSize: '1.2rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(sc.net_liquidation)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Buying Power</div>
                      <div style={{ color: '#c9a84c', fontSize: '1.2rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(sc.buying_power)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Cash</div>
                      <div style={{ color: '#94a3b8', fontSize: '0.88rem', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(sc.cash_balance)}</div>
                    </div>
                    <div>
                      <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>Today P/L</div>
                      <div style={{ color: pnlColor(sc.today_pl), fontSize: '0.88rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{sc.today_pl != null ? fmtMoney(sc.today_pl, true) : '—'}</div>
                    </div>
                    {sc.all_time_pl != null && sc.all_time_pl !== 0 && (
                      <div style={{ gridColumn: 'span 2' }}>
                        <div style={{ color: '#586882', fontSize: '0.58rem', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 3 }}>All-Time P/L</div>
                        <div style={{ color: pnlColor(sc.all_time_pl), fontSize: '0.88rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{fmtMoney(sc.all_time_pl, true)}</div>
                      </div>
                    )}
                  </div>
                ) : (
                  <div style={{ color: '#586882', fontSize: '0.75rem', padding: '20px 0', textAlign: 'center', fontStyle: 'italic' }}>Not Connected</div>
                )}
              </div>
            )
          })()}
        </div>

        {/* Trade Log */}
        <SectionCard title="">
          {trades.length === 0 ? (
            <EmptyState message="No trades this session" hint="Trades appear here as soon as a BUY order fills" />
          ) : (() => {
            const pageSize = 20
            const totalPages = Math.ceil(trades.length / pageSize)
            const pageTrades = tradePage === -1 ? trades : trades.slice(tradePage * pageSize, (tradePage + 1) * pageSize)

            // ── Sidebar stats: prefer canonical `analytics` payload ─────────
            // The trade_log array is capped at 50 closed trades by the API,
            // so recomputing wins/losses from it gives stats for only the
            // visible page — disagreeing with the header's TODAY'S ANALYTICS
            // which covers the full ledger. To keep both panels in lock-step
            // we use `analytics` whenever it's populated, and fall back to
            // local computation only when the canonical view is missing.
            const hasCanonical = (analytics?.total ?? 0) > 0
            const wins = hasCanonical
              ? Number(analytics.wins ?? 0)
              : trades.filter(t => t.pnl != null && t.pnl > 0).length
            const losses = hasCanonical
              ? Number(analytics.losses ?? 0)
              : trades.filter(t => t.pnl != null && t.pnl < 0).length
            const pnls = trades.map(t => t.pnl || 0)
            const winPnls = pnls.filter(p => p > 0)
            const lossPnls = pnls.filter(p => p < 0)
            const totalPnl = hasCanonical
              ? Number(analytics.gross_pnl ?? 0)
              : pnls.reduce((a, b) => a + b, 0)
            const avgWin = hasCanonical
              ? Number(analytics.avg_win ?? 0)
              : (winPnls.length > 0 ? winPnls.reduce((a, b) => a + b, 0) / winPnls.length : 0)
            const avgLoss = hasCanonical
              ? Number(analytics.avg_loss ?? 0)
              : (lossPnls.length > 0 ? lossPnls.reduce((a, b) => a + b, 0) / lossPnls.length : 0)
            const winRate = hasCanonical
              ? Number(analytics.win_rate ?? 0)
              : (trades.length > 0 ? (wins / trades.length) * 100 : 0)
            // Profit factor: gross_wins / |gross_losses|. When canonical is
            // available we still derive PF from (wins × avg_win)/(losses × avg_loss)
            // since the API doesn't ship gross_wins/gross_losses fields.
            const profitFactor = hasCanonical
              ? (losses > 0 && Math.abs(avgLoss) > 0
                  ? (wins * avgWin) / (losses * Math.abs(avgLoss))
                  : null)
              : (Math.abs(lossPnls.reduce((a, b) => a + b, 0)) > 0
                  ? winPnls.reduce((a, b) => a + b, 0) / Math.abs(lossPnls.reduce((a, b) => a + b, 0))
                  : null)


            return (
            <>
              <div style={{ display: 'flex', gap: 14 }}>
                {/* Table 65% */}
                <div style={{ flex: '0 0 65%', overflowX: 'auto' }}>
                  {/* Pagination header */}
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 12, marginBottom: 8 }}>
                    <span style={{ color: '#64748b', fontSize: '0.78rem', fontWeight: 600 }}>TRADE LOG ({trades.length})</span>
                    {totalPages > 1 && (
                      <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <button type="button" disabled={tradePage === 0} onClick={() => setTradePage(p => p - 1)}
                          style={{ padding: '3px 10px', borderRadius: 4, border: '1px solid #1e293b', background: tradePage === 0 ? 'transparent' : 'rgba(201,168,76,0.1)', color: tradePage === 0 ? '#475569' : '#c9a84c', cursor: tradePage === 0 ? 'default' : 'pointer', fontSize: '0.75rem', fontWeight: 600 }}>←</button>
                        <span style={{ color: '#a9b7d4', fontSize: '0.78rem', fontWeight: 600 }}>{tradePage + 1} / {totalPages}</span>
                        <button type="button" disabled={tradePage >= totalPages - 1} onClick={() => setTradePage(p => p + 1)}
                          style={{ padding: '3px 10px', borderRadius: 4, border: '1px solid #1e293b', background: tradePage >= totalPages - 1 ? 'transparent' : 'rgba(201,168,76,0.1)', color: tradePage >= totalPages - 1 ? '#475569' : '#c9a84c', cursor: tradePage >= totalPages - 1 ? 'default' : 'pointer', fontSize: '0.75rem', fontWeight: 600 }}>→</button>
                      </span>
                    )}
                  </div>
              <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '0.82rem' }}>
                <thead>
                  <tr style={{ borderBottom: '1px solid #1e293b' }}>
                    {['#', 'Contract', 'Strategy', 'Dir', 'Qty', 'Entry', 'Exit', 'P/L', '%', 'Entered', 'Held', 'Brk', '', '🧠'].map((h) => (
                      <th key={h} style={{ padding: '5px 6px', textAlign: 'left', color: '#475569', fontWeight: 600, fontSize: '0.7rem' }}>{h}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {pageTrades.map((t, i) => {
                    const isOpen = t.exit_price == null && (
                      t.outcome === 'sell_submitted' || t.outcome === 'buy_filled' ||
                      t.outcome === 'Selling' || t.outcome === 'Open' ||
                      t.outcome?.toLowerCase().includes('submitted') ||
                      t.outcome?.toLowerCase().includes('filled') ||
                      t.outcome?.toLowerCase().includes('stop') ||
                      t.outcome?.toLowerCase().includes('target') ||
                      t.outcome?.toLowerCase().includes('intervention') ||
                      t.outcome?.toLowerCase().includes('emergency')
                    )
                    return (
                    <tr key={t.trade_id || i} style={{
                      borderBottom: '1px solid #1e293b15',
                      background: isOpen ? 'rgba(201,168,76,0.04)' : undefined,
                      borderLeft: isOpen ? '2px solid rgba(201,168,76,0.5)' : '2px solid transparent',
                    }}>
                      <td style={{ padding: '5px 6px', whiteSpace: 'nowrap' }}>
                        <TradeRefBadge tradeId={t.trade_id} sessionTradeNum={t.session_trade_num ?? t.num} environment={t.environment} compact />
                      </td>
                      <td style={{ padding: '5px 6px', color: '#7dd3fc', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>
                        {t.contract || '—'}
                        {isOpen && <span style={{ marginLeft: 5, fontSize: '0.65rem', color: '#c9a84c', fontWeight: 700, background: 'rgba(201,168,76,0.12)', borderRadius: 3, padding: '1px 4px' }}>OPEN</span>}
                      </td>
                      <td style={{ padding: '5px 6px', color: '#94a3b8', fontSize: '0.7rem', maxWidth: 120, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {t.strategy || '—'}
                      </td>
                      <td style={{ padding: '5px 6px', color: t.direction === 'CALL' ? '#22c55e' : t.direction === 'PUT' ? '#ef4444' : '#a9b7d4' }}>{t.direction || '—'}</td>
                      <td style={{ padding: '5px 6px', color: '#a9b7d4' }}>{t.qty ?? '—'}</td>
                      <td style={{ padding: '5px 6px', color: '#a9b7d4', fontFamily: 'ui-monospace, monospace' }}>{t.entry_price != null ? t.entry_price.toFixed(2) : '—'}</td>
                      <td style={{ padding: '5px 6px', color: '#a9b7d4', fontFamily: 'ui-monospace, monospace' }}>
                        {t.exit_price != null ? t.exit_price.toFixed(2) : isOpen ? <span style={{ color: '#c9a84c', fontSize: '0.7rem' }}>⏳ pending</span> : '—'}
                      </td>
                      <td style={{ padding: '5px 6px', color: pnlColor(t.pnl), fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>
                        {t.pnl != null ? fmtMoney(t.pnl, true) : '—'}
                      </td>
                      <td style={{ padding: '5px 6px', color: pnlColor(t.pct) }}>
                        {(() => {
                          // Use stored pct if valid; recompute from entry/exit when stored as 0 but pnl is non-zero
                          const displayPct = (t.pct != null && (t.pct !== 0 || (t.pnl == null || t.pnl === 0)))
                            ? t.pct
                            : (t.entry_price != null && t.exit_price != null && t.entry_price > 0)
                              ? ((t.exit_price - t.entry_price) / t.entry_price) * 100
                              : null
                          return displayPct != null
                            ? `${displayPct > 0 ? '+' : ''}${displayPct.toFixed(1)}%`
                            : '—'
                        })()}
                      </td>
                      <td style={{ padding: '5px 6px', color: '#64748b', fontSize: '0.75rem' }}>{fmtTime(t.entry_time)}</td>
                      <td style={{ padding: '5px 6px', color: '#64748b', fontSize: '0.75rem' }}>{fmtHold(t.hold_seconds)}</td>
                      <td style={{ padding: '5px 6px', color: '#c9a84c', fontWeight: 700, fontSize: '0.65rem', letterSpacing: '0.3px' }}>{brokerBadge(t.broker)}</td>
                      <td style={{ padding: '5px 6px' }}>{outcomeIcon(t.outcome, t.pnl)}</td>
                      <td style={{ padding: '5px 6px', textAlign: 'center' }}>
                        {t.trade_id ? (
                          <button
                            title="AI Postmortem"
                            onClick={() => setPostmortemTrade({
                              tradeId: t.trade_id!,
                              label: `${t.trade_id}${t.session_trade_num != null ? ` · #${t.session_trade_num}` : ''} · ${t.direction || ''}`.trim(),
                            })}
                            style={{
                              background: 'rgba(201,168,76,0.08)',
                              border: '1px solid rgba(201,168,76,0.3)',
                              borderRadius: 5, color: '#c9a84c',
                              padding: '2px 7px', fontSize: 12,
                              cursor: 'pointer', fontWeight: 700, lineHeight: 1.4,
                            }}
                          >
                            🧠
                          </button>
                        ) : <span style={{ color: '#475569', fontSize: 11 }}>—</span>}
                      </td>
                    </tr>
                    )
                  })}
                </tbody>
              </table>
                </div>

                {/* Stats sidebar 35% */}
                <div style={{
                  flex: '0 0 33%', display: 'flex', flexDirection: 'column', gap: 12,
                  background: 'linear-gradient(135deg, #0c1220 0%, #0f172a 100%)',
                  border: '1px solid #1e293b', borderRadius: 10, padding: '12px 10px',
                }}>
                  {/* Account Growth Chart — shared component, env-aware seed */}
                  <AccountGrowthChart
                    trades={trades}
                    startingBalance={
                      typeof account.wealth_seed === 'number' && account.wealth_seed > 0
                        ? account.wealth_seed
                        // Back-calculate from net_liq minus only closed-trade P/L
                        // (open trades have no realized P/L yet, so exclude them)
                        : (account.net_liq || 0) - trades
                            .filter(t => t.exit_price != null && t.pnl != null)
                            .reduce((a, b) => a + (b.pnl || 0), 0)
                    }
                    title="ACCOUNT GROWTH"
                    height={90}
                    showStartingBalance={true}
                  />

                  {/* Reconciliation drift indicator (paper only). When the
                      wealth_state ladder has drifted from the lifecycle
                      ledger by more than $1, surface it transparently
                      rather than absorb the diff silently. */}
                  {typeof (account as any).reconcile_drift === 'number' &&
                   Math.abs((account as any).reconcile_drift) >= 1 && (
                    <div style={{
                      fontSize: '0.6rem', color: '#fbbf24',
                      background: 'rgba(251,191,36,0.08)',
                      border: '1px solid rgba(251,191,36,0.25)',
                      borderRadius: 4, padding: '3px 6px',
                      lineHeight: 1.4, textAlign: 'center',
                    }}>
                      ⚠ Ladder drift {fmtMoney((account as any).reconcile_drift, true)} —
                      chart shows reconciled total from trade ledger
                    </div>
                  )}

                  {/* Quick Stats */}
                  <div>
                    <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 6, textAlign: 'center' }}>TRADE STATS</div>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 3, fontSize: '0.72rem' }}>
                      {[
                        { label: 'Win Rate', value: `${winRate.toFixed(1)}%`, color: winRate >= 50 ? '#22c55e' : '#ef4444' },
                        { label: 'Profit Factor', value: profitFactor != null ? profitFactor.toFixed(2) : '∞', color: profitFactor != null && profitFactor >= 1 ? '#22c55e' : '#ef4444' },
                        { label: 'Wins / Losses', value: `${wins} / ${losses}`, color: '#a9b7d4' },
                        { label: 'Avg Winner', value: fmtMoney(avgWin, true), color: '#22c55e' },
                        { label: 'Avg Loser', value: fmtMoney(avgLoss, true), color: '#ef4444' },
                        { label: 'Total P/L', value: fmtMoney(totalPnl, true), color: pnlColor(totalPnl) },
                      ].map((row, i) => (
                        <div key={i} style={{ display: 'flex', justifyContent: 'space-between', padding: '2px 4px' }}>
                          <span style={{ color: '#64748b' }}>{row.label}</span>
                          <span style={{ color: row.color, fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{row.value}</span>
                        </div>
                      ))}
                    </div>
                  </div>

                  {/* Win/Loss mini bar */}
                  <div>
                    <div style={{ display: 'flex', height: 14, borderRadius: 4, overflow: 'hidden' }}>
                      <div style={{ width: `${winRate}%`, background: '#22c55e', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                        {winRate > 15 && <span style={{ color: '#fff', fontSize: '0.6rem', fontWeight: 700 }}>{wins}W</span>}
                      </div>
                      <div style={{ width: `${100 - winRate}%`, background: '#ef4444', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                        {(100 - winRate) > 15 && <span style={{ color: '#fff', fontSize: '0.6rem', fontWeight: 700 }}>{losses}L</span>}
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            </>
            )
          })()}
        </SectionCard>

        <button
          type="button"
          className="page-export-btn"
          onClick={() => {
            // Temporarily show all trades for export
            const prevPage = tradePage
            setTradePage(-1) // -1 = show all
            setTimeout(() => {
              const clone = document.documentElement.cloneNode(true) as HTMLElement
              clone.querySelectorAll('.page-export-btn').forEach((n) => n.remove())
              const now = new Date()
              const stamp = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}${String(now.getDate()).padStart(2, '0')}_${String(now.getHours()).padStart(2, '0')}${String(now.getMinutes()).padStart(2, '0')}`
              const blob = new Blob([`<!DOCTYPE html>${clone.outerHTML}`], { type: 'text/html' })
              const url = URL.createObjectURL(blob)
              const a = document.createElement('a')
              a.href = url
              a.download = `portfolio_${stamp}.html`
              a.click()
              URL.revokeObjectURL(url)
              setTradePage(prevPage) // restore
            }, 100)
          }}
          style={{
            display: 'block', position: 'fixed', bottom: 16, right: 24, padding: '6px 18px',
            background: 'rgba(201,168,76,0.1)', border: '1px solid #c9a84c44',
            borderRadius: 8, color: '#c9a84c', fontWeight: 600, fontSize: '0.82rem',
            cursor: 'pointer',
          }}
        >
          Export HTML
        </button>
      </div>

      {postmortemTrade && (
        <AiPostmortemModal
          tradeId={postmortemTrade.tradeId}
          tradeLabel={postmortemTrade.label}
          onClose={() => setPostmortemTrade(null)}
        />
      )}
    </div>
  )
}
