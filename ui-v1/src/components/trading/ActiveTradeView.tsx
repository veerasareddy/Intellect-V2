/**
 * ActiveTradeView — real-time active trade monitoring.
 *
 * Elite-grade dark terminal aesthetic:
 *   - Live stage pipeline with animated pulse on active node
 *   - Elapsed timer with color escalation (green → yellow → red)
 *   - Unrealized P&L with live tick animation
 *   - When idle: full market intelligence panel with session context,
 *     last completed trade preview, and readiness indicators
 *   - 2-second polling with smooth transitions
 */
import { useEffect, useState, useRef, useCallback } from 'react'
import { formatContract } from '../../utils/formatContract'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
const SANS = "'Inter', -apple-system, BlinkMacSystemFont, sans-serif"

// ── Design tokens ──────────────────────────────────────────────────────────
const C = {
  gold:     '#c9a84c',
  goldDim:  'rgba(201,168,76,0.15)',
  goldBdr:  'rgba(201,168,76,0.25)',
  green:    '#4ade80',
  greenDim: 'rgba(74,222,128,0.08)',
  red:      '#f87171',
  redDim:   'rgba(248,113,113,0.08)',
  yellow:   '#facc15',
  cyan:     '#7dd3fc',
  purple:   '#c084fc',
  bg0:      '#0b1120',
  bg1:      'rgba(15,23,42,0.95)',
  bg2:      'rgba(30,41,59,0.7)',
  border:   'rgba(148,163,184,0.08)',
  muted:    '#64748b',
  dimText:  '#475569',
  subText:  '#94a3b8',
}

// ── Pipeline stages ────────────────────────────────────────────────────────
const PIPELINE: { key: string; label: string; icon: string }[] = [
  { key: 'scanner_signal',    label: 'Signal',   icon: '📡' },
  { key: 'strategy_pass',     label: 'Strategy', icon: '✅' },
  { key: 'strategy_confirmed',  label: 'Confirmed', icon: '✅' },
  { key: 'hunter_confirmed',  label: 'Confirmed (Legacy)',   icon: '✅' },  // legacy
  { key: 'option_selected',   label: 'Option',   icon: '🎯' },
  { key: 'wealth_sized',      label: 'Sizing',   icon: '💰' },
  { key: 'buy_submitted',     label: 'Buying',   icon: '📋' },
  { key: 'buy_filled',        label: 'Active',   icon: '📈' },
  { key: 'monitoring',        label: 'Monitor',  icon: '👁'  },
  { key: 'sell_submitted',    label: 'Exiting',  icon: '📤' },
  { key: 'sell_filled',       label: 'Filled',   icon: '💵' },
  { key: 'closed',            label: 'Closed',   icon: '✅' },
]

interface ActiveTrade {
  trade_id: string
  direction: string
  underlying_symbol: string
  strategy_name: string
  scanner_name: string
  current_stage: string
  created_at: string
  entry_price: number | null
  realized_pnl: number | null
  is_terminal: boolean
  is_active_position: boolean
  session_trade_num?: number | null
  contract_symbol?: string | null
}

interface RecentTrade {
  trade_id: string
  direction: string
  underlying_symbol: string
  strategy_name: string
  session_date: string
  current_stage: string
  entry_price: number | null
  exit_price: number | null
  realized_pnl: number | null
  session_trade_num?: number | null
  created_at: string
}

interface CompletionNotice {
  tradeId: string
  shortId: string
  pnl: number | null
  ts: number
}

// ── Helpers ────────────────────────────────────────────────────────────────

function elapsedMs(isoDate: string): number {
  return Math.max(0, Date.now() - new Date(isoDate).getTime())
}

function fmtElapsed(ms: number): string {
  const totalSec = Math.floor(ms / 1000)
  if (totalSec < 60) return `${totalSec}s`
  const m = Math.floor(totalSec / 60)
  const s = totalSec % 60
  if (m < 60) return `${m}m ${s.toString().padStart(2, '0')}s`
  const h = Math.floor(m / 60)
  return `${h}h ${(m % 60).toString().padStart(2, '0')}m`
}

function elapsedColor(ms: number): string {
  if (ms < 60_000) return C.green
  if (ms < 300_000) return C.yellow
  return C.red
}

function stageIndex(stage: string): number {
  return PIPELINE.findIndex(p => p.key === stage.toLowerCase())
}

function timeAgo(isoDate: string): string {
  const ms = Date.now() - new Date(isoDate).getTime()
  if (ms < 0) return 'just now'
  const sec = Math.floor(ms / 1000)
  if (sec < 60) return `${sec}s ago`
  const min = Math.floor(sec / 60)
  if (min < 60) return `${min}m ago`
  const hr = Math.floor(min / 60)
  if (hr < 24) return `${hr}h ago`
  const days = Math.floor(hr / 24)
  return days === 1 ? 'yesterday' : `${days}d ago`
}

function nowStr(): string {
  return new Date().toLocaleTimeString('en-US', {
    hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false,
  })
}

// ── Pipeline progress bar ──────────────────────────────────────────────────

function PipelineTrack({ stage }: { stage: string }) {
  const activeIdx = stageIndex(stage)

  return (
    <div style={{
      display: 'flex', alignItems: 'center', gap: 0,
      padding: '14px 0 10px',
      overflowX: 'auto',
    }}>
      <style>{`
        @keyframes activePulse {
          0%, 100% { box-shadow: 0 0 0 0 rgba(201,168,76,0.5); }
          50%       { box-shadow: 0 0 0 6px rgba(201,168,76,0); }
        }
        @keyframes activeBeat {
          0%, 100% { opacity: 1; }
          50%       { opacity: 0.5; }
        }
      `}</style>
      {PIPELINE.map((p, i) => {
        const done    = i < activeIdx
        const current = i === activeIdx
        const pending = i > activeIdx

        const nodeColor  = done ? C.green : current ? C.gold : C.dimText
        const dotBg      = done
          ? 'linear-gradient(135deg, rgba(74,222,128,0.3), rgba(74,222,128,0.1))'
          : current
            ? 'linear-gradient(135deg, rgba(201,168,76,0.4), rgba(201,168,76,0.15))'
            : 'rgba(148,163,184,0.06)'
        const dotBorder  = done
          ? '1.5px solid rgba(74,222,128,0.5)'
          : current
            ? '1.5px solid rgba(201,168,76,0.7)'
            : '1.5px solid rgba(148,163,184,0.12)'

        return (
          <div key={p.key} style={{ display: 'flex', alignItems: 'center', flexShrink: 0 }}>
            {/* Node */}
            <div style={{
              display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 3,
              minWidth: 52,
            }}>
              <div style={{
                width: 32, height: 32, borderRadius: '50%',
                background: dotBg,
                border: dotBorder,
                display: 'flex', alignItems: 'center', justifyContent: 'center',
                fontSize: 13,
                animation: current ? 'activePulse 2s ease-in-out infinite' : 'none',
                position: 'relative',
              }}>
                {done
                  ? <span style={{ color: C.green, fontSize: 12, fontWeight: 800 }}>✓</span>
                  : <span style={{ opacity: pending ? 0.3 : 1, animation: current ? 'activeBeat 1.5s ease-in-out infinite' : 'none' }}>{p.icon}</span>
                }
                {current && (
                  <span style={{
                    position: 'absolute', top: -3, right: -3,
                    width: 8, height: 8, borderRadius: '50%',
                    background: C.gold,
                    boxShadow: `0 0 6px ${C.gold}`,
                    animation: 'activePulse 1.5s ease-in-out infinite',
                  }} />
                )}
              </div>
              <span style={{
                fontSize: 8, fontWeight: current ? 800 : 500,
                color: nodeColor,
                letterSpacing: '0.2px', whiteSpace: 'nowrap',
                fontFamily: SANS,
              }}>
                {p.label}
              </span>
            </div>

            {/* Connector line */}
            {i < PIPELINE.length - 1 && (
              <div style={{
                width: 20, height: 2, flexShrink: 0,
                background: i < activeIdx
                  ? `linear-gradient(90deg, ${C.green}, rgba(74,222,128,0.4))`
                  : i === activeIdx
                    ? `linear-gradient(90deg, ${C.gold}, rgba(201,168,76,0.15))`
                    : 'rgba(148,163,184,0.08)',
                borderRadius: 1,
                marginBottom: 14,
              }} />
            )}
          </div>
        )
      })}
    </div>
  )
}

// ── Active trade card ──────────────────────────────────────────────────────

function ActiveTradeCard({ trade }: { trade: ActiveTrade }) {
  const [elapsed, setElapsed] = useState(elapsedMs(trade.created_at))
  const dirIsCall = trade.direction.toUpperCase() === 'CALL'
  const dirColor  = dirIsCall ? C.green : C.red

  useEffect(() => {
    const iv = setInterval(() => setElapsed(elapsedMs(trade.created_at)), 1000)
    return () => clearInterval(iv)
  }, [trade.created_at])

  const elColor = elapsedColor(elapsed)
  const pct     = Math.max(0, Math.min(100, ((stageIndex(trade.current_stage) + 1) / PIPELINE.length) * 100))

  return (
    <div style={{
      borderRadius: 14,
      background: 'linear-gradient(145deg, rgba(15,23,42,0.98) 0%, rgba(30,41,59,0.8) 100%)',
      border: `1px solid ${dirIsCall ? 'rgba(74,222,128,0.2)' : 'rgba(248,113,113,0.2)'}`,
      overflow: 'hidden',
      marginBottom: 10,
      boxShadow: dirIsCall
        ? '0 4px 24px rgba(74,222,128,0.06)'
        : '0 4px 24px rgba(248,113,113,0.06)',
    }}>
      {/* Top accent bar */}
      <div style={{
        height: 2,
        background: dirIsCall
          ? 'linear-gradient(90deg, transparent, #4ade80, transparent)'
          : 'linear-gradient(90deg, transparent, #f87171, transparent)',
        opacity: 0.8,
      }} />

      <div style={{ padding: '16px 20px' }}>
        {/* Header row */}
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', marginBottom: 12 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            {/* Trade number */}
            <div style={{
              padding: '4px 10px', borderRadius: 6,
              background: 'rgba(201,168,76,0.1)',
              border: '1px solid rgba(201,168,76,0.2)',
            }}>
              <span style={{ color: C.gold, fontSize: 14, fontWeight: 800, fontFamily: MONO }}>
                #{trade.session_trade_num ?? trade.trade_id.slice(-6)}
              </span>
            </div>

            {/* Direction chip */}
            <div style={{
              padding: '4px 10px', borderRadius: 6,
              background: dirIsCall ? C.greenDim : C.redDim,
              border: `1px solid ${dirIsCall ? 'rgba(74,222,128,0.25)' : 'rgba(248,113,113,0.25)'}`,
            }}>
              <span style={{ color: dirColor, fontSize: 11, fontWeight: 800, fontFamily: MONO, letterSpacing: '0.5px' }}>
                {dirIsCall ? '▲' : '▼'} {trade.direction.toUpperCase()}
              </span>
            </div>

            {/* Symbol */}
            <span style={{ color: C.cyan, fontSize: 15, fontWeight: 700, fontFamily: MONO }}>
              {trade.underlying_symbol}
            </span>
          </div>

          {/* Elapsed */}
          <div style={{
            display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 2,
          }}>
            <span style={{
              color: elColor, fontSize: 18, fontWeight: 800, fontFamily: MONO,
              letterSpacing: '-0.5px',
            }}>
              {fmtElapsed(elapsed)}
            </span>
            <span style={{ color: C.muted, fontSize: 9, fontFamily: SANS, letterSpacing: '0.5px' }}>
              ELAPSED
            </span>
          </div>
        </div>

        {/* Contract */}
        {trade.contract_symbol && (
          <div style={{
            display: 'inline-flex', alignItems: 'center',
            padding: '3px 10px', borderRadius: 5, marginBottom: 12,
            background: 'rgba(125,211,252,0.06)',
            border: '1px solid rgba(125,211,252,0.12)',
          }}>
            <span style={{ color: C.cyan, fontSize: 11, fontWeight: 700, fontFamily: MONO }}>
              {formatContract({ contract_symbol: trade.contract_symbol })}
            </span>
          </div>
        )}

        {/* Pipeline */}
        <PipelineTrack stage={trade.current_stage} />

        {/* Progress + stats row */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 14, marginTop: 6 }}>
          {/* Progress bar */}
          <div style={{ flex: 1, height: 4, background: 'rgba(148,163,184,0.08)', borderRadius: 2, overflow: 'hidden' }}>
            <div style={{
              width: pct + '%', height: '100%',
              background: `linear-gradient(90deg, ${C.gold}, rgba(201,168,76,0.6))`,
              borderRadius: 2,
              transition: 'width 0.5s ease',
            }} />
          </div>
          <span style={{ color: C.muted, fontSize: 10, fontFamily: MONO, whiteSpace: 'nowrap' }}>
            {Math.round(pct)}%
          </span>
        </div>

        {/* Meta row */}
        <div style={{
          display: 'flex', gap: 16, marginTop: 12,
          paddingTop: 10, borderTop: '1px solid rgba(148,163,184,0.06)',
          flexWrap: 'wrap',
        }}>
          {trade.entry_price != null && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <span style={{ fontSize: 9, color: C.muted, fontFamily: SANS, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Entry</span>
              <span style={{ color: C.subText, fontSize: 12, fontWeight: 700, fontFamily: MONO }}>
                ${trade.entry_price.toFixed(2)}
              </span>
            </div>
          )}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            <span style={{ fontSize: 9, color: C.muted, fontFamily: SANS, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Strategy</span>
            <span style={{ color: C.subText, fontSize: 11, fontWeight: 600, fontFamily: SANS }}>
              {trade.strategy_name}
            </span>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            <span style={{ fontSize: 9, color: C.muted, fontFamily: SANS, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Stage</span>
            <span style={{ color: C.gold, fontSize: 10, fontWeight: 700, fontFamily: MONO }}>
              {trade.current_stage.replace(/_/g, ' ').toUpperCase()}
            </span>
          </div>
        </div>
      </div>
    </div>
  )
}

// ── Completion toast ───────────────────────────────────────────────────────

function CompletionToast({ notice, onDismiss }: { notice: CompletionNotice; onDismiss: () => void }) {
  const isWin = (notice.pnl ?? 0) >= 0
  const color = isWin ? C.green : C.red

  return (
    <div
      onClick={onDismiss}
      style={{
        display: 'flex', alignItems: 'center', gap: 12,
        padding: '10px 16px', borderRadius: 10, marginBottom: 8,
        background: isWin ? 'rgba(74,222,128,0.06)' : 'rgba(248,113,113,0.06)',
        border: `1px solid ${isWin ? 'rgba(74,222,128,0.2)' : 'rgba(248,113,113,0.2)'}`,
        cursor: 'pointer',
        animation: 'slideIn 0.3s ease',
      }}
    >
      <style>{`@keyframes slideIn { from { transform: translateY(-8px); opacity: 0; } to { transform: translateY(0); opacity: 1; } }`}</style>
      <span style={{ fontSize: 18 }}>{isWin ? '💵' : '📉'}</span>
      <div>
        <span style={{ color, fontSize: 12, fontWeight: 700, fontFamily: MONO }}>
          Trade #{notice.shortId} completed
        </span>
        {notice.pnl != null && (
          <span style={{ color, fontSize: 12, fontFamily: MONO, marginLeft: 8 }}>
            {isWin ? '+' : ''}${notice.pnl.toFixed(2)}
          </span>
        )}
      </div>
      <span style={{ marginLeft: 'auto', color: C.dimText, fontSize: 10 }}>click to dismiss</span>
    </div>
  )
}

// ── Idle panel ─────────────────────────────────────────────────────────────

function IdlePanel({ recentTrades, onSelectTrade }: {
  recentTrades: RecentTrade[]
  onSelectTrade: (id: string) => void
}) {
  const [clock, setClock] = useState(nowStr())
  const now = new Date()
  const isWeekend = now.getDay() === 0 || now.getDay() === 6
  const hour = now.getHours()
  const isMarketHours = !isWeekend && hour >= 9 && hour < 16
  const dateStr = now.toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' })

  const lastCompleted = recentTrades.find(t =>
    t.current_stage === 'closed' || t.current_stage === 'sell_filled'
  )
  const todayStr = now.toISOString().slice(0, 10)
  const todayTrades = recentTrades.filter(t =>
    (t.current_stage === 'closed' || t.current_stage === 'sell_filled') &&
    t.session_date === todayStr
  )
  const todayPnl = todayTrades.reduce((s, t) => s + (t.realized_pnl ?? 0), 0)
  const todayWins = todayTrades.filter(t => (t.realized_pnl ?? 0) >= 0).length

  useEffect(() => {
    const iv = setInterval(() => setClock(nowStr()), 1000)
    return () => clearInterval(iv)
  }, [])

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
      <style>{`
        @keyframes idlePulse {
          0%, 100% { transform: scale(1);   opacity: 1;   }
          50%       { transform: scale(1.15); opacity: 0.7; }
        }
        @keyframes scanLine {
          0%   { transform: translateY(-100%); }
          100% { transform: translateY(400%);  }
        }
      `}</style>

      {/* ── Hero idle card ── */}
      <div style={{
        borderRadius: 16,
        background: 'linear-gradient(145deg, rgba(15,23,42,0.98) 0%, rgba(30,41,59,0.6) 100%)',
        border: '1px solid rgba(148,163,184,0.07)',
        overflow: 'hidden',
        position: 'relative',
      }}>
        {/* Scan-line animation */}
        <div style={{
          position: 'absolute', left: 0, right: 0, top: 0, height: '100%',
          overflow: 'hidden', pointerEvents: 'none',
        }}>
          <div style={{
            position: 'absolute', left: 0, right: 0, height: '25%',
            background: 'linear-gradient(180deg, transparent 0%, rgba(201,168,76,0.015) 50%, transparent 100%)',
            animation: 'scanLine 6s linear infinite',
          }} />
        </div>

        <div style={{ padding: '24px 28px' }}>
          {/* Status row */}
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 20 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <div style={{
                width: 10, height: 10, borderRadius: '50%',
                background: isMarketHours ? C.green : C.yellow,
                boxShadow: `0 0 10px ${isMarketHours ? C.green : C.yellow}`,
                animation: 'idlePulse 2.5s ease-in-out infinite',
              }} />
              <span style={{ color: isMarketHours ? C.green : C.yellow, fontSize: 11, fontWeight: 700, fontFamily: MONO, letterSpacing: '1px' }}>
                {isMarketHours ? 'MARKET OPEN · SCANNING' : isWeekend ? 'MARKET CLOSED · WEEKEND' : 'MARKET CLOSED'}
              </span>
            </div>
            <span style={{ color: C.muted, fontSize: 12, fontWeight: 700, fontFamily: MONO }}>
              {clock}
            </span>
          </div>

          {/* Idle message */}
          <div style={{ textAlign: 'center', padding: '20px 0 16px' }}>
            <div style={{
              fontSize: 48, marginBottom: 10,
              filter: 'drop-shadow(0 0 16px rgba(74,222,128,0.3))',
              animation: 'idlePulse 3s ease-in-out infinite',
            }}>🟢</div>
            <div style={{ fontSize: 16, fontWeight: 700, color: C.subText, fontFamily: SANS, marginBottom: 4 }}>
              No Active Trades
            </div>
            <div style={{ fontSize: 11, color: C.dimText, fontFamily: SANS }}>
              {isMarketHours
                ? 'System is running — waiting for next signal from scanner'
                : 'System is idle — market session ends'}
            </div>
          </div>

          {/* Date + session stats */}
          <div style={{
            display: 'flex', justifyContent: 'center', gap: 8,
            paddingTop: 16, borderTop: '1px solid rgba(148,163,184,0.06)',
            flexWrap: 'wrap',
          }}>
            <div style={{
              padding: '6px 14px', borderRadius: 8,
              background: 'rgba(148,163,184,0.04)',
              border: '1px solid rgba(148,163,184,0.08)',
            }}>
              <span style={{ color: C.dimText, fontSize: 10, fontFamily: SANS }}>{dateStr}</span>
            </div>
            {todayTrades.length > 0 && (
              <>
                <div style={{
                  padding: '6px 14px', borderRadius: 8,
                  background: todayPnl >= 0 ? C.greenDim : C.redDim,
                  border: `1px solid ${todayPnl >= 0 ? 'rgba(74,222,128,0.15)' : 'rgba(248,113,113,0.15)'}`,
                }}>
                  <span style={{ color: todayPnl >= 0 ? C.green : C.red, fontSize: 10, fontWeight: 700, fontFamily: MONO }}>
                    Today {todayPnl >= 0 ? '+' : ''}${todayPnl.toFixed(2)}
                  </span>
                </div>
                <div style={{
                  padding: '6px 14px', borderRadius: 8,
                  background: 'rgba(201,168,76,0.06)',
                  border: 'rgba(201,168,76,0.15)',
                }}>
                  <span style={{ color: C.gold, fontSize: 10, fontWeight: 700, fontFamily: MONO }}>
                    {todayWins}W · {todayTrades.length - todayWins}L · {todayTrades.length} trades
                  </span>
                </div>
              </>
            )}
          </div>
        </div>
      </div>

      {/* ── Pipeline legend ── */}
      <div style={{
        borderRadius: 12,
        background: 'rgba(15,23,42,0.6)',
        border: '1px solid rgba(148,163,184,0.06)',
        padding: '14px 18px',
      }}>
        <div style={{
          fontSize: 10, color: C.muted, fontWeight: 700,
          textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 12,
          fontFamily: SANS,
        }}>
          Execution Pipeline
        </div>
        <div style={{ display: 'flex', gap: 0, overflowX: 'auto', paddingBottom: 4 }}>
          {PIPELINE.map((p, i) => (
            <div key={p.key} style={{ display: 'flex', alignItems: 'center', flexShrink: 0 }}>
              <div style={{
                display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 3,
                minWidth: 52,
              }}>
                <div style={{
                  width: 26, height: 26, borderRadius: '50%',
                  background: 'rgba(148,163,184,0.06)',
                  border: '1px solid rgba(148,163,184,0.1)',
                  display: 'flex', alignItems: 'center', justifyContent: 'center',
                  fontSize: 11, opacity: 0.5,
                }}>
                  {p.icon}
                </div>
                <span style={{ fontSize: 7, color: C.dimText, fontFamily: SANS, whiteSpace: 'nowrap' }}>
                  {p.label}
                </span>
              </div>
              {i < PIPELINE.length - 1 && (
                <div style={{
                  width: 16, height: 1, flexShrink: 0,
                  background: 'rgba(148,163,184,0.08)',
                  marginBottom: 14,
                }} />
              )}
            </div>
          ))}
        </div>
        <div style={{ marginTop: 8, fontSize: 10, color: C.dimText, fontFamily: SANS }}>
          When a trade is executing, you'll see it animate through the pipeline above in real time.
        </div>
      </div>

      {/* ── Recent trades ── */}
      {recentTrades.length > 0 && (
        <div style={{
          borderRadius: 12,
          background: 'rgba(15,23,42,0.6)',
          border: '1px solid rgba(148,163,184,0.06)',
          overflow: 'hidden',
        }}>
          <div style={{
            padding: '12px 18px',
            borderBottom: '1px solid rgba(148,163,184,0.06)',
            background: 'rgba(15,23,42,0.4)',
          }}>
            <span style={{
              fontSize: 10, color: C.muted, fontWeight: 700,
              textTransform: 'uppercase', letterSpacing: '0.8px',
              fontFamily: SANS,
            }}>
              Recent Completed Trades
            </span>
          </div>
          <div style={{ padding: '8px 10px', display: 'flex', flexDirection: 'column', gap: 4 }}>
            {recentTrades.slice(0, 8).map(t => {
              const pnl = t.realized_pnl ?? 0
              const isWin = pnl >= 0
              const pnlColor = isWin ? C.green : C.red
              const dirColor = t.direction?.toUpperCase() === 'CALL' ? C.green : C.red
              const isCompleted = t.current_stage === 'closed' || t.current_stage === 'sell_filled'
              if (!isCompleted) return null
              return (
                <div
                  key={t.trade_id}
                  onClick={() => onSelectTrade(t.trade_id)}
                  style={{
                    display: 'flex', alignItems: 'center', gap: 10,
                    padding: '10px 14px', borderRadius: 8, cursor: 'pointer',
                    background: 'rgba(15,23,42,0.4)',
                    border: '1px solid rgba(148,163,184,0.04)',
                    transition: 'all 0.15s ease',
                  }}
                  onMouseEnter={e => {
                    const el = e.currentTarget as HTMLElement
                    el.style.background = 'linear-gradient(145deg, rgba(30,41,59,0.8), rgba(15,23,42,0.9))'
                    el.style.borderColor = 'rgba(201,168,76,0.2)'
                  }}
                  onMouseLeave={e => {
                    const el = e.currentTarget as HTMLElement
                    el.style.background = 'rgba(15,23,42,0.4)'
                    el.style.borderColor = 'rgba(148,163,184,0.04)'
                  }}
                >
                  <div style={{ width: 3, height: 28, borderRadius: 2, background: pnlColor, opacity: 0.7 }} />
                  <div style={{
                    padding: '2px 8px', borderRadius: 4,
                    background: 'rgba(201,168,76,0.08)',
                    border: '1px solid rgba(201,168,76,0.15)',
                  }}>
                    <span style={{ color: C.gold, fontSize: 11, fontWeight: 800, fontFamily: MONO }}>
                      #{t.session_trade_num ?? t.trade_id.slice(-6)}
                    </span>
                  </div>
                  <span style={{ color: dirColor, fontSize: 9, fontWeight: 800, fontFamily: MONO,
                    padding: '2px 5px', borderRadius: 3,
                    background: t.direction?.toUpperCase() === 'CALL' ? C.greenDim : C.redDim,
                  }}>
                    {t.direction?.toUpperCase() === 'CALL' ? '▲' : '▼'} {t.direction?.toUpperCase()}
                  </span>
                  <span style={{ color: C.cyan, fontSize: 12, fontWeight: 700, fontFamily: MONO }}>
                    {t.underlying_symbol}
                  </span>
                  <span style={{ fontSize: 9, color: C.dimText, fontFamily: SANS, flex: 1 }}>
                    {t.strategy_name}
                  </span>
                  <span style={{ fontSize: 9, color: C.dimText, fontFamily: SANS }}>
                    {timeAgo(t.created_at)}
                  </span>
                  <div style={{
                    padding: '3px 10px', borderRadius: 5,
                    background: isWin ? C.greenDim : C.redDim,
                    border: `1px solid ${isWin ? 'rgba(74,222,128,0.2)' : 'rgba(248,113,113,0.2)'}`,
                  }}>
                    <span style={{ color: pnlColor, fontSize: 12, fontWeight: 800, fontFamily: MONO }}>
                      {isWin ? '+' : ''}${pnl.toFixed(2)}
                    </span>
                  </div>
                </div>
              )
            })}
          </div>
        </div>
      )}
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════════
// Main component
// ══════════════════════════════════════════════════════════════════════════════

export function ActiveTradeView() {
  const [trades,        setTrades]       = useState<ActiveTrade[]>([])
  const [recentTrades,  setRecent]       = useState<RecentTrade[]>([])
  const [loading,       setLoading]      = useState(true)
  const [notices,       setNotices]      = useState<CompletionNotice[]>([])
  const prevIdsRef = useRef<Set<string>>(new Set())

  const fetchRecent = useCallback(async () => {
    try {
      // Fetch recent trades (general endpoint) and filter client-side for completed.
      // Stage-specific endpoints with large limits can timeout.
      const res = await fetch('/api/trades?limit=100&offset=0')
      if (!res.ok) return
      const json = await res.json()
      const all: RecentTrade[] = json.trades || []
      // Filter for completed trades only (closed/sell_filled with P&L)
      const completed = all.filter(t =>
        (t.current_stage === 'closed' || t.current_stage === 'sell_filled') &&
        t.entry_price != null
      )
      setRecent(completed.slice(0, 20))
    } catch { /* silent */ }
  }, [])

  const navigateToStory = useCallback((id: string) => {
    window.history.replaceState(null, '', `#trade-center?tab=story&trade=${encodeURIComponent(id)}`)
    window.dispatchEvent(new HashChangeEvent('hashchange'))
  }, [])

  useEffect(() => {
    let mounted = true

    const poll = async () => {
      try {
        const res = await fetch('/api/trades?is_active_position=true&limit=50')
        if (!res.ok) return
        const json = await res.json()
        const active: ActiveTrade[] = json.trades || []
        if (!mounted) return

        // Detect completions
        const currentIds = new Set(active.map(t => t.trade_id))
        for (const id of prevIdsRef.current) {
          if (!currentIds.has(id)) {
            const shortId = id.slice(-6)
            setNotices(prev => [...prev, { tradeId: id, shortId, pnl: null, ts: Date.now() }])
          }
        }
        prevIdsRef.current = currentIds

        setTrades(active)
        setLoading(false)
      } catch { /* keep stale data */ }
    }

    poll()
    const iv = setInterval(poll, 2000)
    return () => { mounted = false; clearInterval(iv) }
  }, [])

  // Fetch recent trades for idle panel
  useEffect(() => { fetchRecent() }, [fetchRecent])

  // Auto-dismiss notices after 6s
  useEffect(() => {
    if (!notices.length) return
    const iv = setInterval(() => {
      setNotices(prev => prev.filter(n => Date.now() - n.ts < 6000))
    }, 1000)
    return () => clearInterval(iv)
  }, [notices.length])

  if (loading) {
    return (
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        padding: 60, color: C.muted, fontSize: 11, fontFamily: SANS, gap: 10,
      }}>
        <div style={{
          width: 16, height: 16, borderRadius: '50%',
          border: `2px solid ${C.goldDim}`,
          borderTopColor: C.gold,
          animation: 'spin 0.7s linear infinite',
        }} />
        <style>{`@keyframes spin { to { transform: rotate(360deg) } }`}</style>
        Connecting to execution engine...
      </div>
    )
  }

  return (
    <div>
      {/* Completion toasts */}
      {notices.map(n => (
        <CompletionToast
          key={n.tradeId + n.ts}
          notice={n}
          onDismiss={() => setNotices(prev => prev.filter(x => x.tradeId !== n.tradeId || x.ts !== n.ts))}
        />
      ))}

      {trades.length > 0
        ? trades.map(t => <ActiveTradeCard key={t.trade_id} trade={t} />)
        : <IdlePanel recentTrades={recentTrades} onSelectTrade={navigateToStory} />
      }
    </div>
  )
}
