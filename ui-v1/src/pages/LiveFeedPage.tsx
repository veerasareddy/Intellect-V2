/**
 * LiveFeedPage — Elite-grade trade pipeline visualization.
 *
 * Each trade is one row. Columns: Scanner | Strategy | Hunter | Pre-Trade | Orders
 * Each column is a specialized panel with stage-specific rendering:
 *   • Scanner: time + conditions met
 *   • Strategy: rule-by-rule pass/fail breakdown
 *   • Hunter: Bypass/Confirm/Waiting state + engine details
 *   • Pre-Trade: mathematical position sizing breakdown
 *   • Orders: fill facts, P&L, timeline
 *
 * Uses /api/views/live-feed with 5s polling.
 */

import { memo, useMemo, useState } from 'react'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { RuleChecklist, parseRuleStrings } from '../components/trading/RuleChecklist'
import { useApi } from '../hooks/useApi'

interface FeedItem {
  id: string
  trade_id: string
  session_trade_num?: number | null
  bucket: string
  stage: string
  title: string
  timestamp: string
  details: string[]
  direction?: string
  symbol?: string
  strategy?: string
}

interface TradeOutcome {
  pnl: number
  pnl_pct: number | null
  entry_price: number | null
  exit_price: number | null
  close_reason: string
  is_win: boolean
  hold_seconds?: number | null
}

interface FeedResponse {
  status: string
  data: {
    system: { running: boolean; broker_connected: boolean; environment: string }
    items: FeedItem[]
    bucket_counts: Record<string, number>
    total: number
    trade_outcomes?: Record<string, TradeOutcome>
  }
}

const COLS = ['SCANNER', 'STRATEGY', 'GATEWAY', 'PRETRADE', 'ORDER'] as const
const COL_META: Record<string, { label: string; color: string; icon: string; subtitle: string }> = {
  SCANNER:  { label: 'Scanner',          color: '#a78bfa', icon: '📡', subtitle: 'Signal Detection' },
  STRATEGY: { label: 'Strategy',         color: '#8b5cf6', icon: '🧠', subtitle: 'Rule Engine' },
  GATEWAY:  { label: 'Veera Option Gate',   color: '#06b6d4', icon: '🎯', subtitle: 'Chart Confirmation' },
  PRETRADE: { label: 'Pre-Trade',        color: '#22d3ee', icon: '📐', subtitle: 'Mathematics' },
  ORDER:    { label: 'Orders',           color: '#c9a84c', icon: '⚡', subtitle: 'Execution' },
}

function fmtTime(ts: string): string {
  try { return new Date(ts).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }) }
  catch { return '' }
}

function fmtFullTimestamp(ts: string): string {
  try {
    const d = new Date(ts)
    const date = d.toLocaleDateString([], { month: 'short', day: '2-digit' })
    const time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: true })
    return `${date} ${time}`
  }
  catch { return '' }
}

function fmtHoldTime(seconds: number | null | undefined): string {
  if (seconds == null || seconds < 0) return ''
  const total = Math.round(seconds)
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  if (h > 0) return `${h}h ${m}m ${s}s`
  return `${m}m ${s}s`
}

// ── Helpers ──

function extractKV(details: string[]): Array<{ label: string; value: string; raw: string }> {
  return details.map(d => {
    const match = d.match(/^([A-Za-z\s/]+):\s*(.+)$/)
    return { label: match ? match[1].trim() : '', value: match ? match[2].trim() : d, raw: d }
  })
}

function getDetail(details: string[], key: string): string | null {
  for (const d of details) {
    if (d.toLowerCase().startsWith(key.toLowerCase() + ':')) {
      return d.substring(key.length + 1).trim()
    }
  }
  return null
}

// ── Outcome Badge: compact P&L in the trade identity column ──

function OutcomeBadge({ outcome }: { outcome: TradeOutcome }) {
  const w = outcome.is_win
  const pnlStr = `${w ? '+' : '-'}$${Math.abs(outcome.pnl).toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 0 })}`

  return (
    <div style={{
      marginTop: 8,
      background: w
        ? 'linear-gradient(135deg, rgba(34,197,94,0.20) 0%, rgba(34,197,94,0.06) 100%)'
        : 'linear-gradient(135deg, rgba(239,68,68,0.20) 0%, rgba(239,68,68,0.06) 100%)',
      border: `1px solid ${w ? 'rgba(34,197,94,0.45)' : 'rgba(239,68,68,0.45)'}`,
      borderRadius: 10,
      padding: '6px 10px',
      textAlign: 'center',
      boxShadow: w
        ? '0 4px 16px rgba(34,197,94,0.12)'
        : '0 4px 16px rgba(239,68,68,0.12)',
    }}>
      <div style={{ fontSize: 7, fontWeight: 800, color: '#64748b', letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 3 }}>
        RETURN
      </div>
      <div style={{
        color: w ? '#4ade80' : '#f87171',
        fontSize: 16,
        fontWeight: 900,
        fontFamily: "'SF Mono', 'Fira Code', monospace",
        letterSpacing: '-0.5px',
        textShadow: w ? '0 0 12px rgba(74,222,128,0.4)' : '0 0 12px rgba(248,113,113,0.4)',
      }}>
        {pnlStr}
      </div>
      {outcome.pnl_pct != null && (
        <div style={{
          color: w ? '#4ade80' : '#f87171',
          fontSize: 9,
          fontWeight: 700,
          opacity: 0.8,
          marginTop: 2,
        }}>
          {w ? '+' : ''}{outcome.pnl_pct}%
        </div>
      )}
    </div>
  )
}

// ── Return Banner: prominent P&L strip at top of ORDER column ──

function ReturnBanner({ outcome, tradeData }: { outcome: TradeOutcome; tradeData?: { buy_filled_ts?: string; sell_filled_ts?: string } }) {
  const w = outcome.is_win
  const pnlStr = `${w ? '+' : '-'}$${Math.abs(outcome.pnl).toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 0 })}`
  const reasonLabel =
    outcome.close_reason === 'target_price_hit' ? '🎯 Target Hit' :
    outcome.close_reason === 'stop_price_hit' ? '🛑 Stop Loss' :
    outcome.close_reason === 'loss_protection_close' ? '🛡 LP Exit' :
    outcome.close_reason === 'rapid_shield_close' ? '⚡ Rapid Shield' :
    outcome.close_reason === 'day_shield_close' ? '🛡 Day Shield' :
    outcome.close_reason === 'watchdog_breakeven' ? '🔄 Watchdog BE' :
    outcome.close_reason === 'eod_close' ? '🕐 EOD Close' :
    outcome.close_reason === 'eod_330_force_close' ? '🕐 3:30 PM Close' :
    outcome.close_reason === 'operator_close' || outcome.close_reason === 'operator_emergency' ? '👤 Manual Exit' :
    outcome.close_reason === 'position_closed' ? '🔸 Manual Close' :
    outcome.close_reason === 'kill_switch' ? '🔴 Kill Switch' :
    outcome.close_reason === 'system_error' ? '⚠️ System Error' :
    '🏁 Closed'

  return (
    <div style={{
      marginBottom: 10,
      background: w
        ? 'linear-gradient(135deg, rgba(34,197,94,0.14) 0%, rgba(34,197,94,0.04) 100%)'
        : 'linear-gradient(135deg, rgba(239,68,68,0.14) 0%, rgba(239,68,68,0.04) 100%)',
      border: `1px solid ${w ? 'rgba(34,197,94,0.30)' : 'rgba(239,68,68,0.30)'}`,
      borderRadius: 10,
      padding: '10px 12px',
      display: 'flex',
      flexDirection: 'column',
      gap: 8,
      boxShadow: w
        ? '0 0 20px rgba(34,197,94,0.08), inset 0 1px 0 rgba(74,222,128,0.06)'
        : '0 0 20px rgba(239,68,68,0.08), inset 0 1px 0 rgba(248,113,113,0.06)',
    }}>
      {/* Top row: P&L + reason */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <div style={{
            background: w ? 'rgba(34,197,94,0.15)' : 'rgba(239,68,68,0.15)',
            borderRadius: 6, padding: '2px 8px',
            fontSize: 9, fontWeight: 800, color: w ? '#4ade80' : '#f87171',
            letterSpacing: '0.8px', textTransform: 'uppercase',
          }}>
            {w ? 'Profit' : 'Loss'}
          </div>
          <span style={{
            color: w ? '#4ade80' : '#f87171',
            fontSize: 18, fontWeight: 900,
            fontFamily: "'SF Mono', 'Fira Code', monospace",
            letterSpacing: '-0.5px',
            textShadow: w ? '0 0 12px rgba(74,222,128,0.35)' : '0 0 12px rgba(248,113,113,0.35)',
          }}>
            {pnlStr}
          </span>
          {outcome.pnl_pct != null && (
            <span style={{
              color: w ? '#4ade80' : '#f87171', fontSize: 11, fontWeight: 700, opacity: 0.7,
              background: w ? 'rgba(34,197,94,0.10)' : 'rgba(239,68,68,0.10)',
              borderRadius: 4, padding: '1px 6px',
            }}>
              {w ? '+' : ''}{outcome.pnl_pct}%
            </span>
          )}
        </div>
        <div style={{ textAlign: 'right' }}>
          <div style={{ fontSize: 10, fontWeight: 700, color: '#94a3b8' }}>{reasonLabel}</div>
          {outcome.entry_price != null && outcome.exit_price != null && (
            <div style={{ fontSize: 9, color: '#64748b', marginTop: 2, fontFamily: "'SF Mono', monospace" }}>
              ${outcome.entry_price.toFixed(2)} → ${outcome.exit_price.toFixed(2)}
            </div>
          )}
        </div>
      </div>

      {/* Bottom row: Entry/Exit timestamps + Hold time */}
      {(tradeData?.buy_filled_ts || tradeData?.sell_filled_ts) && (
        <div style={{
          display: 'flex', alignItems: 'center', gap: 16, paddingTop: 6,
          borderTop: `1px solid ${w ? 'rgba(34,197,94,0.15)' : 'rgba(239,68,68,0.15)'}`,
          flexWrap: 'wrap',
        }}>
          {tradeData?.buy_filled_ts && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
              <span style={{ fontSize: 8, fontWeight: 700, color: '#94a3b8', letterSpacing: '0.5px' }}>📥 ENTRY</span>
              <span style={{ fontSize: 9, color: '#22c55e', fontFamily: "'SF Mono', monospace", fontWeight: 600 }}>
                {fmtFullTimestamp(tradeData.buy_filled_ts)}
              </span>
            </div>
          )}
          {tradeData?.sell_filled_ts && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
              <span style={{ fontSize: 8, fontWeight: 700, color: '#94a3b8', letterSpacing: '0.5px' }}>📤 EXIT</span>
              <span style={{ fontSize: 9, color: '#ef4444', fontFamily: "'SF Mono', monospace", fontWeight: 600 }}>
                {fmtFullTimestamp(tradeData.sell_filled_ts)}
              </span>
            </div>
          )}
          {outcome.hold_seconds != null && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
              <span style={{ fontSize: 8, fontWeight: 700, color: '#94a3b8', letterSpacing: '0.5px' }}>⏱ HOLD</span>
              <span style={{ fontSize: 9, color: '#60a5fa', fontFamily: "'SF Mono', monospace", fontWeight: 600 }}>
                {fmtHoldTime(outcome.hold_seconds)}
              </span>
            </div>
          )}
        </div>
      )}
    </div>
  )
}

// ── Section Header within a stage cell ──

function SectionLabel({ icon, label, accent }: { icon: string; label: string; accent: string }) {
  return (
    <div style={{
      display: 'flex', alignItems: 'center', gap: 5, marginBottom: 6,
      paddingBottom: 4, borderBottom: `1px solid ${accent}22`,
    }}>
      <span style={{ fontSize: 10 }}>{icon}</span>
      <span style={{ fontSize: 9, fontWeight: 800, color: accent, letterSpacing: '1px', textTransform: 'uppercase' }}>
        {label}
      </span>
    </div>
  )
}

// ── Data Row within a stage cell ──

function DataRow({ label, value, labelColor = '#6b7fa3', valueColor = '#e2e8f0', mono = false }: {
  label: string; value: string; labelColor?: string; valueColor?: string; mono?: boolean
}) {
  return (
    <div style={{ display: 'flex', alignItems: 'baseline', gap: 8, padding: '2px 0', lineHeight: 1.5 }}>
      <span style={{ color: labelColor, fontSize: 10, fontWeight: 700, whiteSpace: 'nowrap', minWidth: 70, letterSpacing: '0.3px' }}>
        {label}
      </span>
      <span style={{
        color: valueColor, fontSize: 11, fontWeight: 600,
        fontFamily: mono ? "'SF Mono', 'Fira Code', monospace" : 'inherit',
        wordBreak: 'break-word',
      }}>
        {value}
      </span>
    </div>
  )
}

// ── Status Pill ──

function StatusPill({ label, tone }: { label: string; tone: 'pass' | 'fail' | 'warn' | 'info' | 'neutral' }) {
  const colors = {
    pass: { bg: 'rgba(34,197,94,0.12)', border: 'rgba(34,197,94,0.35)', text: '#4ade80' },
    fail: { bg: 'rgba(239,68,68,0.12)', border: 'rgba(239,68,68,0.35)', text: '#f87171' },
    warn: { bg: 'rgba(251,191,36,0.12)', border: 'rgba(251,191,36,0.35)', text: '#fbbf24' },
    info: { bg: 'rgba(96,165,250,0.12)', border: 'rgba(96,165,250,0.35)', text: '#60a5fa' },
    neutral: { bg: 'rgba(148,163,184,0.08)', border: 'rgba(148,163,184,0.25)', text: '#94a3b8' },
  }
  const c = colors[tone]
  return (
    <span style={{
      display: 'inline-flex', alignItems: 'center', gap: 4,
      background: c.bg, border: `1px solid ${c.border}`, borderRadius: 6,
      padding: '2px 8px', fontSize: 10, fontWeight: 800, color: c.text,
      letterSpacing: '0.5px',
    }}>
      {label}
    </span>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── SCANNER CELL — Time + Conditions Met
// ══════════════════════════════════════════════════════════════════════════

function ScannerCell({ items, color, isManual = false }: { items: FeedItem[]; color: string; isManual?: boolean }) {
  if (items.length === 0) return <EmptyCell isManual={isManual} />

  const item = items[0]
  const allDetails = items.flatMap(i => i.details).filter((d, idx, arr) => arr.indexOf(d) === idx)
  const strategy = getDetail(allDetails, 'Strategy') || item.strategy || ''
  const scanner = getDetail(allDetails, 'Scanner') || strategy
  const direction = getDetail(allDetails, 'Direction') || item.direction || ''
  const instrument = getDetail(allDetails, 'Instrument') || item.symbol || ''

  // Extract conditions (anything that's not a standard label)
  const standardKeys = ['strategy', 'scanner', 'direction', 'instrument', 'decision', 'symbol']
  const conditions = allDetails.filter(d => {
    const key = (d.split(':')[0] || '').trim().toLowerCase()
    return !standardKeys.includes(key)
  })

  return (
    <td style={{ padding: '4px 6px', verticalAlign: 'top' }}>
      <div style={{
        background: `linear-gradient(145deg, ${color}0a, ${color}03)`,
        borderRadius: 10,
        border: `1px solid ${color}20`,
        padding: '10px 12px',
        borderLeft: `3px solid ${color}88`,
        position: 'relative',
        overflow: 'hidden',
      }}>
        {/* Subtle glow */}
        <div style={{ position: 'absolute', top: 0, right: 0, width: 60, height: 60, background: `radial-gradient(circle, ${color}08, transparent)`, pointerEvents: 'none' }} />

        <SectionLabel icon="⏱" label="Signal Timestamp" accent={color} />
        <div style={{
          display: 'flex', alignItems: 'center', gap: 6, marginBottom: 8,
          background: 'rgba(0,0,0,0.25)', borderRadius: 6, padding: '5px 8px',
        }}>
          <span style={{ fontSize: 11, color: '#fbbf24', fontWeight: 900, fontFamily: "'SF Mono', monospace" }}>
            {fmtTime(item.timestamp)}
          </span>
          <span style={{ fontSize: 9, color: '#64748b' }}>
            {new Date(item.timestamp).toLocaleDateString([], { month: 'short', day: '2-digit' })}
          </span>
        </div>

        <SectionLabel icon="📡" label="Scanner" accent={color} />
        <div style={{ marginBottom: 8 }}>
          <div style={{ fontSize: 11, fontWeight: 800, color: '#c4b5fd', marginBottom: 3 }}>
            {scanner || 'System Scanner'}
          </div>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            {instrument && <StatusPill label={instrument} tone="info" />}
            {direction && <StatusPill label={direction} tone={direction === 'CALL' ? 'pass' : direction === 'PUT' ? 'fail' : 'neutral'} />}
          </div>
        </div>

        {conditions.length > 0 && (
          <>
            <SectionLabel icon="✓" label="Conditions Met" accent={color} />
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
              {conditions.map((c, i) => {
                const match = c.match(/^([A-Za-z\s/]+):\s*(.+)$/)
                const lab = match ? match[1].trim() : ''
                const val = match ? match[2].trim() : c
                return (
                  <div key={i} style={{
                    display: 'flex', alignItems: 'center', gap: 6, padding: '3px 6px',
                    background: i % 2 === 0 ? 'rgba(167,139,250,0.04)' : 'transparent',
                    borderRadius: 4,
                  }}>
                    <span style={{ color: '#4ade80', fontSize: 9, fontWeight: 900 }}>●</span>
                    {lab ? (
                      <>
                        <span style={{ color: '#8899b4', fontSize: 10, fontWeight: 700, minWidth: 55 }}>{lab}</span>
                        <span style={{ color: '#e2e8f0', fontSize: 10, fontWeight: 600, fontFamily: "'SF Mono', monospace" }}>{val}</span>
                      </>
                    ) : (
                      <span style={{ color: '#c8d6e8', fontSize: 10, fontWeight: 600 }}>{val}</span>
                    )}
                  </div>
                )
              })}
            </div>
          </>
        )}

        {conditions.length === 0 && (
          <div style={{ marginTop: 4, padding: '4px 8px', background: 'rgba(34,197,94,0.06)', borderRadius: 6, border: '1px solid rgba(34,197,94,0.15)' }}>
            <span style={{ fontSize: 10, color: '#4ade80', fontWeight: 700 }}>✓ Signal conditions satisfied</span>
          </div>
        )}
      </div>
    </td>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── STRATEGY CELL — Rule-by-Rule Decision Breakdown
// ══════════════════════════════════════════════════════════════════════════

function StrategyCell({ items, color, isManual = false }: { items: FeedItem[]; color: string; isManual?: boolean }) {
  if (items.length === 0) return <EmptyCell isManual={isManual} />

  const allDetails = items.flatMap(i => i.details).filter((d, idx, arr) => arr.indexOf(d) === idx)
  const { rules, other: regularDetails } = parseRuleStrings(allDetails)

  const strategy = getDetail(allDetails, 'Strategy') || items[0].strategy || ''
  const decision = getDetail(allDetails, 'Decision') || ''
  const direction = getDetail(allDetails, 'Direction') || items[0].direction || ''
  const reason = getDetail(allDetails, 'Reason') || ''
  const isPassed = decision.toUpperCase().includes('PASS') || items.some(i => i.stage === 'strategy_pass')
  const isFailed = decision.toUpperCase().includes('FAIL') || items.some(i => i.stage === 'strategy_fail')

  const passedCount = rules.filter(r => r.passed).length
  const failedCount = rules.filter(r => !r.passed).length

  return (
    <td style={{ padding: '4px 6px', verticalAlign: 'top' }}>
      <div style={{
        background: `linear-gradient(145deg, ${color}0a, ${color}03)`,
        borderRadius: 10,
        border: `1px solid ${isPassed ? 'rgba(34,197,94,0.20)' : isFailed ? 'rgba(239,68,68,0.20)' : `${color}20`}`,
        padding: '10px 12px',
        borderLeft: `3px solid ${isPassed ? 'rgba(34,197,94,0.70)' : isFailed ? 'rgba(239,68,68,0.70)' : `${color}88`}`,
      }}>
        {/* Strategy Name + Decision */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 6 }}>
          <div style={{ fontSize: 11, fontWeight: 800, color: '#c4b5fd', letterSpacing: '-0.3px' }}>
            {strategy || 'Strategy'}
          </div>
          <StatusPill
            label={isPassed ? '✓ PASS' : isFailed ? '✗ FAIL' : decision || '—'}
            tone={isPassed ? 'pass' : isFailed ? 'fail' : 'neutral'}
          />
        </div>

        {/* Direction badge */}
        {direction && (
          <div style={{ marginBottom: 6 }}>
            <StatusPill label={direction} tone={direction === 'CALL' ? 'pass' : direction === 'PUT' ? 'fail' : 'info'} />
          </div>
        )}

        {/* Rules Section with ✓/✗ */}
        {rules.length > 0 ? (
          <>
            {/* Summary bar */}
            <div style={{
              display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6,
              padding: '4px 8px', borderRadius: 6,
              background: isPassed ? 'rgba(34,197,94,0.06)' : 'rgba(239,68,68,0.06)',
              border: `1px solid ${isPassed ? 'rgba(34,197,94,0.15)' : 'rgba(239,68,68,0.15)'}`,
            }}>
              <span style={{ fontSize: 10, fontWeight: 800, color: isPassed ? '#4ade80' : '#f87171' }}>
                {passedCount}/{rules.length} rules met
              </span>
              {failedCount > 0 && (
                <span style={{ fontSize: 9, color: '#f87171', fontWeight: 700 }}>
                  ({failedCount} failed)
                </span>
              )}
            </div>
            <RuleChecklist rules={rules} />
          </>
        ) : (
          <div style={{
            marginTop: 4, padding: '8px 10px',
            background: isPassed ? 'rgba(34,197,94,0.04)' : isFailed ? 'rgba(239,68,68,0.04)' : 'rgba(148,163,184,0.06)',
            border: `1px solid ${isPassed ? 'rgba(34,197,94,0.12)' : isFailed ? 'rgba(239,68,68,0.12)' : 'rgba(148,163,184,0.15)'}`,
            borderRadius: 8,
          }}>
            <div style={{ fontSize: 9, fontWeight: 800, color: '#64748b', letterSpacing: '0.8px', textTransform: 'uppercase', marginBottom: 4 }}>
              Rule Evaluation
            </div>
            <div style={{ fontSize: 10, color: isPassed ? '#4ade80' : isFailed ? '#f87171' : '#94a3b8', fontWeight: 600 }}>
              {isPassed ? '✓ All strategy conditions met — rapid pass' :
               isFailed ? '✗ Strategy gate blocked — conditions not met' :
               'No rules evaluated for this entry'}
            </div>
          </div>
        )}

        {/* Failure reason */}
        {isFailed && reason && (
          <div style={{
            marginTop: 6, padding: '5px 8px',
            background: 'rgba(239,68,68,0.06)',
            border: '1px solid rgba(239,68,68,0.15)',
            borderRadius: 6,
          }}>
            <span style={{ fontSize: 9, fontWeight: 800, color: '#f87171', letterSpacing: '0.5px' }}>REASON: </span>
            <span style={{ fontSize: 10, color: '#fca5a5', fontWeight: 600 }}>{reason}</span>
          </div>
        )}

        {/* Additional info that's not rules */}
        {regularDetails.filter(d => !d.startsWith('Strategy:') && !d.startsWith('Decision:') && !d.startsWith('Direction:') && !d.startsWith('Reason:')).length > 0 && (
          <div style={{ marginTop: 6, paddingTop: 6, borderTop: '1px solid rgba(139,92,246,0.12)' }}>
            {regularDetails
              .filter(d => !d.startsWith('Strategy:') && !d.startsWith('Decision:') && !d.startsWith('Direction:') && !d.startsWith('Reason:'))
              .map((d, i) => {
                const match = d.match(/^([A-Za-z\s/]+):\s*(.+)$/)
                const lab = match ? match[1].trim() : ''
                const val = match ? match[2].trim() : d
                return (
                  <DataRow key={i} label={lab || '•'} value={val} valueColor="#a9b7d4" />
                )
              })}
          </div>
        )}
      </div>
    </td>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── VEERA OPTION GATE CELL — GO / NO_GO / BYPASSED / INSUFFICIENT_DATA
// ══════════════════════════════════════════════════════════════════════════

function OptionGatewayCell({ items, color, isManual = false }: { items: FeedItem[]; color: string; isManual?: boolean }) {
  if (items.length === 0) return <EmptyCell isManual={isManual} />

  const allDetails = items.flatMap(i => i.details).filter((d, idx, arr) => arr.indexOf(d) === idx)
  const { rules, other: regularDetails } = parseRuleStrings(allDetails)

  const isPass        = items.some(i => i.stage === 'option_gateway_pass')
  const isFail        = items.some(i => i.stage === 'option_gateway_fail')
  const isBypassed    = items.some(i => i.stage === 'option_gateway_bypassed')
  const isInsufficient = items.some(i => i.stage === 'option_gateway_insufficient_data')

  const outcome = isPass ? 'GO' : isFail ? 'NO_GO' : isBypassed ? 'BYPASSED' : isInsufficient ? 'INSUFFICIENT' : 'EVALUATING'
  const outcomeColor = isPass ? '#4ade80' : isFail ? '#f87171' : isBypassed ? '#94a3b8' : isInsufficient ? '#fbbf24' : color

  const reason = getDetail(allDetails, 'Reason') || getDetail(allDetails, 'reason') || ''
  const checks = getDetail(allDetails, 'Checks') || getDetail(allDetails, 'checks') || ''
  const bars   = getDetail(allDetails, 'Bars') || getDetail(allDetails, 'bars') || ''
  const direction = getDetail(allDetails, 'Direction') || items[0]?.direction || ''

  // Parse individual check results from reason string (e.g. "ema_8_vs_21_failed,moxy_mom_not_bull")
  const failedChecks = isFail && reason ? reason.split(',').map(s => s.trim()).filter(Boolean) : []

  return (
    <td style={{ padding: '4px 6px', verticalAlign: 'top' }}>
      <div style={{
        background: `linear-gradient(145deg, ${outcomeColor}0a, ${outcomeColor}03)`,
        borderRadius: 10,
        border: `1px solid ${outcomeColor}20`,
        padding: '10px 12px',
        borderLeft: `3px solid ${outcomeColor}88`,
      }}>
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 6 }}>
          <div style={{ fontSize: 10, fontWeight: 800, color, letterSpacing: '-0.2px' }}>
            🎯 Veera Option Gate
          </div>
          <StatusPill
            label={
              isPass ? '✓ GO' :
              isFail ? '✗ NO_GO' :
              isBypassed ? '⏭ BYPASSED' :
              isInsufficient ? '⚠ INSUFFICIENT' :
              'EVALUATING'
            }
            tone={isPass ? 'pass' : isFail ? 'fail' : 'warn'}
          />
        </div>

        {/* Bypass Banner */}
        {isBypassed && (
          <div style={{
            margin: '6px 0 8px',
            background: 'rgba(148,163,184,0.08)',
            border: '1px solid rgba(148,163,184,0.20)',
            borderRadius: 8,
            padding: '8px 10px',
            textAlign: 'center',
          }}>
            <div style={{ fontSize: 11, fontWeight: 900, color: '#94a3b8', letterSpacing: '0.5px' }}>⏭ BYPASSED</div>
            <div style={{ fontSize: 9, color: '#64748b', marginTop: 3, fontWeight: 600 }}>
              No gateway config — trade proceeds directly
            </div>
          </div>
        )}

        {/* Insufficient Data Banner */}
        {isInsufficient && (
          <div style={{
            margin: '6px 0 8px',
            background: 'rgba(251,191,36,0.08)',
            border: '1px solid rgba(251,191,36,0.20)',
            borderRadius: 8,
            padding: '8px 10px',
          }}>
            <div style={{ fontSize: 10, fontWeight: 800, color: '#fbbf24', marginBottom: 3 }}>⚠ INSUFFICIENT DATA</div>
            {reason && <div style={{ fontSize: 9, color: '#fbbf24cc', fontWeight: 600 }}>{reason}</div>}
            {bars && <DataRow label="Bars" value={bars} valueColor="#fbbf24" />}
            <div style={{ fontSize: 9, color: '#64748b', marginTop: 3 }}>Proceeding (insufficient_action=BYPASS)</div>
          </div>
        )}

        {/* GO: show what passed */}
        {isPass && (
          <div style={{
            margin: '6px 0 8px',
            background: 'rgba(34,197,94,0.06)',
            border: '1px solid rgba(34,197,94,0.18)',
            borderRadius: 8,
            padding: '8px 10px',
          }}>
            <div style={{ fontSize: 10, fontWeight: 800, color: '#4ade80', marginBottom: 4 }}>✅ All conditions met</div>
            {[
              { label: 'Price > SMA18', icon: '📊' },
              { label: 'EMA 8 > EMA 21', icon: '📈' },
              { label: 'Moxy MOM = BULL', icon: '🟢' },
              { label: 'HA bar bullish', icon: '🕯' },
            ].map(c => (
              <div key={c.label} style={{ fontSize: 9, color: '#86efac', fontWeight: 600, marginBottom: 2 }}>
                {c.icon} {c.label}
              </div>
            ))}
            {bars && <DataRow label="Bars" value={bars} valueColor="#4ade80" />}
          </div>
        )}

        {/* NO_GO: show which checks failed */}
        {isFail && (
          <div style={{
            margin: '6px 0 8px',
            background: 'rgba(239,68,68,0.06)',
            border: '1px solid rgba(239,68,68,0.20)',
            borderRadius: 8,
            padding: '8px 10px',
          }}>
            <div style={{ fontSize: 10, fontWeight: 800, color: '#f87171', marginBottom: 4 }}>🚫 Conditions not met</div>
            {failedChecks.length > 0
              ? failedChecks.map((fc, i) => (
                  <div key={i} style={{ fontSize: 9, color: '#fca5a5', fontWeight: 600, marginBottom: 2 }}>
                    ✗ {fc.replace(/_/g, ' ')}
                  </div>
                ))
              : reason && <div style={{ fontSize: 9, color: '#fca5a5', fontWeight: 600 }}>{reason}</div>
            }
            {bars && <DataRow label="Bars" value={bars} valueColor="#f87171" />}
          </div>
        )}

        {direction && <DataRow label="Direction" value={direction} valueColor={direction === 'CALL' ? '#4ade80' : '#f87171'} />}

        {/* Extra details */}
        {regularDetails.filter(d =>
          !d.startsWith('Reason:') && !d.startsWith('reason:') &&
          !d.startsWith('Bars:') && !d.startsWith('bars:') &&
          !d.startsWith('Direction:') && !d.startsWith('Checks:')
        ).map((d, i) => {
          const match = d.match(/^([A-Za-z\s/]+):\s*(.+)$/)
          return match ? <DataRow key={i} label={match[1].trim()} value={match[2].trim()} /> : null
        })}
      </div>
    </td>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── PRE-TRADE CELL — Mathematical Position Sizing
// ══════════════════════════════════════════════════════════════════════════

function PreTradeCell({ items, color, isManual = false }: { items: FeedItem[]; color: string; isManual?: boolean }) {
  if (items.length === 0) return <EmptyCell isManual={isManual} />

  const allDetails = items.flatMap(i => i.details).filter((d, idx, arr) => arr.indexOf(d) === idx)

  // Extract option data
  const symbol = getDetail(allDetails, 'Symbol') || ''
  const direction = getDetail(allDetails, 'Direction') || ''
  const strike = getDetail(allDetails, 'Strike') || ''
  const delta = getDetail(allDetails, 'Delta') || ''
  const contract = getDetail(allDetails, 'Contract') || ''
  const type = getDetail(allDetails, 'Type') || ''
  const expiry = getDetail(allDetails, 'Expiry') || ''
  const bid = getDetail(allDetails, 'Bid') || ''
  const ask = getDetail(allDetails, 'Ask') || ''
  const mid = getDetail(allDetails, 'Mid') || ''
  const spread = getDetail(allDetails, 'Spread') || ''
  const iv = getDetail(allDetails, 'IV') || ''
  const selection = getDetail(allDetails, 'Selection') || ''

  // Extract sizing data
  const quantity = getDetail(allDetails, 'Quantity') || ''
  const optionPrice = getDetail(allDetails, 'Option Price') || ''
  const costContract = getDetail(allDetails, 'Cost/Contract') || ''
  const totalCost = getDetail(allDetails, 'Total Cost') || ''
  const target = getDetail(allDetails, 'Target') || ''
  const projectedProfit = getDetail(allDetails, 'Projected Profit') || getDetail(allDetails, 'If Target') || ''
  const strategy = getDetail(allDetails, 'Strategy') || ''
  const discount = getDetail(allDetails, 'Discount') || ''
  const availableCapital = getDetail(allDetails, 'Available Capital') || ''
  const capitalAllocated = getDetail(allDetails, 'Capital Allocated') || ''
  const wealthModel = getDetail(allDetails, 'Wealth Model') || ''

  const hasOptionData = strike || delta || contract
  const hasSizingData = quantity || totalCost

  return (
    <td style={{ padding: '4px 6px', verticalAlign: 'top' }}>
      <div style={{
        background: `linear-gradient(145deg, ${color}0a, ${color}03)`,
        borderRadius: 10,
        border: `1px solid ${color}20`,
        padding: '10px 12px',
        borderLeft: `3px solid ${color}88`,
      }}>
        {/* Option Selection */}
        {hasOptionData && (
          <>
            <SectionLabel icon="🎯" label="Option Selection" accent={color} />
            <div style={{
              background: 'rgba(0,0,0,0.20)',
              borderRadius: 8,
              padding: '8px 10px',
              marginBottom: 8,
              border: '1px solid rgba(34,211,238,0.10)',
            }}>
              {/* Contract header */}
              {contract && (
                <div style={{ fontSize: 11, fontWeight: 900, color: '#22d3ee', marginBottom: 6, letterSpacing: '-0.3px' }}>
                  {contract}
                </div>
              )}

              {/* Strike + Delta in a compact grid */}
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '4px 12px' }}>
                {strike && (
                  <div>
                    <div style={{ fontSize: 8, fontWeight: 700, color: '#64748b', letterSpacing: '0.8px' }}>STRIKE</div>
                    <div style={{ fontSize: 12, fontWeight: 900, color: '#e2e8f0', fontFamily: "'SF Mono', monospace" }}>{strike}</div>
                  </div>
                )}
                {delta && (
                  <div>
                    <div style={{ fontSize: 8, fontWeight: 700, color: '#64748b', letterSpacing: '0.8px' }}>DELTA</div>
                    <div style={{ fontSize: 12, fontWeight: 900, color: '#fbbf24', fontFamily: "'SF Mono', monospace" }}>{delta}</div>
                  </div>
                )}
                {type && (
                  <div>
                    <div style={{ fontSize: 8, fontWeight: 700, color: '#64748b', letterSpacing: '0.8px' }}>TYPE</div>
                    <div style={{ fontSize: 11, fontWeight: 800, color: type.toUpperCase() === 'CALL' ? '#4ade80' : '#f87171' }}>{type}</div>
                  </div>
                )}
                {expiry && (
                  <div>
                    <div style={{ fontSize: 8, fontWeight: 700, color: '#64748b', letterSpacing: '0.8px' }}>EXPIRY</div>
                    <div style={{ fontSize: 11, fontWeight: 700, color: '#94a3b8' }}>{expiry}</div>
                  </div>
                )}
              </div>

              {/* Bid/Ask/Spread */}
              {(bid || ask) && (
                <div style={{ marginTop: 6, paddingTop: 6, borderTop: '1px solid rgba(34,211,238,0.10)', display: 'flex', gap: 12, flexWrap: 'wrap' }}>
                  {bid && (
                    <div>
                      <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700 }}>BID </span>
                      <span style={{ fontSize: 11, color: '#4ade80', fontWeight: 800, fontFamily: "'SF Mono', monospace" }}>{bid}</span>
                    </div>
                  )}
                  {ask && (
                    <div>
                      <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700 }}>ASK </span>
                      <span style={{ fontSize: 11, color: '#f87171', fontWeight: 800, fontFamily: "'SF Mono', monospace" }}>{ask}</span>
                    </div>
                  )}
                  {mid && (
                    <div>
                      <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700 }}>MID </span>
                      <span style={{ fontSize: 11, color: '#94a3b8', fontWeight: 800, fontFamily: "'SF Mono', monospace" }}>{mid}</span>
                    </div>
                  )}
                  {spread && (
                    <div>
                      <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700 }}>SPD </span>
                      <span style={{ fontSize: 11, color: '#94a3b8', fontWeight: 800, fontFamily: "'SF Mono', monospace" }}>{spread}</span>
                    </div>
                  )}
                </div>
              )}

              {iv && (
                <div style={{ marginTop: 4 }}>
                  <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700 }}>IV </span>
                  <span style={{ fontSize: 11, color: '#c4b5fd', fontWeight: 800, fontFamily: "'SF Mono', monospace" }}>{iv}</span>
                </div>
              )}

              {selection && (
                <div style={{ marginTop: 6, fontSize: 9, color: '#94a3b8', fontWeight: 600, fontStyle: 'italic' }}>
                  via {selection}
                </div>
              )}
            </div>
          </>
        )}

        {/* Position Sizing Math */}
        {hasSizingData && (
          <>
            <SectionLabel icon="🧮" label="Position Sizing" accent="#c9a84c" />
            <div style={{
              background: 'rgba(201,168,76,0.04)',
              borderRadius: 8,
              padding: '8px 10px',
              border: '1px solid rgba(201,168,76,0.12)',
            }}>
              {strategy && (
                <div style={{ fontSize: 10, fontWeight: 700, color: '#c4b5fd', marginBottom: 4 }}>{strategy}</div>
              )}
              {wealthModel && (
                <div style={{ fontSize: 9, fontWeight: 700, color: '#94a3b8', marginBottom: 4 }}>
                  Model: <span style={{ color: '#60a5fa' }}>{wealthModel}</span>
                </div>
              )}
              {quantity && (
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 4 }}>
                  <span style={{ fontSize: 8, fontWeight: 700, color: '#64748b', letterSpacing: '0.8px' }}>QTY</span>
                  <span style={{ fontSize: 14, fontWeight: 900, color: '#22d3ee', fontFamily: "'SF Mono', monospace" }}>{quantity}</span>
                </div>
              )}
              {optionPrice && <DataRow label="Entry Price" value={optionPrice} valueColor="#c9a84c" mono />}

              {/* Discount banner */}
              {discount && (
                <div style={{
                  marginTop: 4, padding: '4px 8px',
                  background: 'rgba(251,191,36,0.08)',
                  borderRadius: 6,
                  border: '1px solid rgba(251,191,36,0.20)',
                  display: 'flex', alignItems: 'center', gap: 6,
                }}>
                  <span style={{ fontSize: 10 }}>🏷️</span>
                  <span style={{ fontSize: 10, fontWeight: 800, color: '#fbbf24', fontFamily: "'SF Mono', monospace" }}>
                    {discount}
                  </span>
                </div>
              )}

              {costContract && (
                <div style={{ padding: '3px 0' }}>
                  <span style={{ fontSize: 9, color: '#6b7fa3', fontWeight: 700 }}>Cost/Contract </span>
                  <span style={{ fontSize: 10, color: '#e2e8f0', fontWeight: 700, fontFamily: "'SF Mono', monospace" }}>{costContract}</span>
                </div>
              )}
              {totalCost && (
                <div style={{
                  marginTop: 4, padding: '5px 8px',
                  background: 'rgba(201,168,76,0.08)',
                  borderRadius: 6,
                  border: '1px solid rgba(201,168,76,0.18)',
                }}>
                  <span style={{ fontSize: 8, fontWeight: 700, color: '#64748b', letterSpacing: '0.8px' }}>TOTAL COST </span>
                  <span style={{ fontSize: 12, fontWeight: 900, color: '#c9a84c', fontFamily: "'SF Mono', monospace" }}>{totalCost}</span>
                </div>
              )}

              {/* Capital info */}
              {(availableCapital || capitalAllocated) && (
                <div style={{ marginTop: 4, display: 'flex', gap: 10, flexWrap: 'wrap' }}>
                  {availableCapital && (
                    <div>
                      <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700 }}>AVAIL </span>
                      <span style={{ fontSize: 10, color: '#94a3b8', fontWeight: 700, fontFamily: "'SF Mono', monospace" }}>{availableCapital}</span>
                    </div>
                  )}
                  {capitalAllocated && (
                    <div>
                      <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700 }}>ALLOC </span>
                      <span style={{ fontSize: 10, color: '#60a5fa', fontWeight: 700, fontFamily: "'SF Mono', monospace" }}>{capitalAllocated}</span>
                    </div>
                  )}
                </div>
              )}

              {/* Target + Projected Profit */}
              {(target || projectedProfit) && (
                <div style={{
                  marginTop: 6, paddingTop: 6, borderTop: '1px solid rgba(34,197,94,0.12)',
                  background: 'rgba(34,197,94,0.04)',
                  borderRadius: 6,
                  padding: '6px 8px',
                }}>
                  {target && <DataRow label="🎯 Target" value={target} valueColor="#4ade80" mono />}
                  {projectedProfit && (
                    <div style={{ marginTop: 3, display: 'flex', alignItems: 'center', gap: 6 }}>
                      <span style={{ fontSize: 9, color: '#6b7fa3', fontWeight: 700 }}>💰 If Hit</span>
                      <span style={{ fontSize: 11, fontWeight: 900, color: '#4ade80', fontFamily: "'SF Mono', monospace", textShadow: '0 0 8px rgba(74,222,128,0.3)' }}>
                        {projectedProfit}
                      </span>
                    </div>
                  )}
                </div>
              )}
            </div>
          </>
        )}
      </div>
    </td>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── ORDER CELL — Execution Facts, P&L, Timeline
// ══════════════════════════════════════════════════════════════════════════

function OrderCell({ items, color, outcome, tradeData }: {
  items: FeedItem[]; color: string; outcome?: TradeOutcome; tradeData?: { buy_filled_ts?: string; sell_filled_ts?: string }
}) {
  if (items.length === 0) return <EmptyCell />

  const allDetails = items.flatMap(i => i.details).filter((d, idx, arr) => arr.indexOf(d) === idx)

  // Group order events by stage
  const buySubmitted = items.find(i => i.stage === 'buy_submitted')
  const buyFilled = items.find(i => i.stage === 'buy_filled')
  const sellFilled = items.find(i => i.stage === 'sell_filled')
  const sellSubmitted = items.find(i => i.stage === 'sell_submitted')

  return (
    <td style={{ padding: '4px 6px', verticalAlign: 'top' }}>
      <div style={{
        background: `linear-gradient(145deg, ${color}0a, ${color}03)`,
        borderRadius: 10,
        border: `1px solid ${color}20`,
        padding: '10px 12px',
        borderLeft: `3px solid ${color}88`,
      }}>
        {/* P&L Banner */}
        {outcome && <ReturnBanner outcome={outcome} tradeData={tradeData} />}

        {/* Order Timeline */}
        <SectionLabel icon="📋" label="Execution Log" accent={color} />

        {/* BUY stage */}
        {(buySubmitted || buyFilled) && (
          <div style={{
            marginBottom: 6, padding: '6px 8px',
            background: 'rgba(34,197,94,0.04)',
            borderRadius: 6,
            borderLeft: '2px solid rgba(34,197,94,0.40)',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 3 }}>
              <span style={{ fontSize: 9, fontWeight: 900, color: '#4ade80', letterSpacing: '0.5px' }}>
                {buyFilled ? '✓ BUY FILLED' : '→ BUY SUBMITTED'}
              </span>
              {buyFilled && (
                <span style={{ fontSize: 9, color: '#64748b', fontFamily: "'SF Mono', monospace" }}>
                  {fmtTime(buyFilled.timestamp)}
                </span>
              )}
            </div>
            {buyFilled?.details.map((d, i) => {
              const match = d.match(/^([A-Za-z\s/]+):\s*(.+)$/)
              if (!match) return null
              const lab = match[1].trim()
              const val = match[2].trim()
              if (lab === 'Action') return null
              const isPrice = lab.includes('Price') || lab.includes('Fill') || lab.includes('Cost')
              return (
                <DataRow key={i} label={lab} value={val} valueColor={isPrice ? '#c9a84c' : '#e2e8f0'} mono={isPrice} />
              )
            })}
            {!buyFilled && buySubmitted?.details.map((d, i) => {
              const match = d.match(/^([A-Za-z\s/]+):\s*(.+)$/)
              if (!match) return null
              const lab = match[1].trim()
              const val = match[2].trim()
              if (lab === 'Action') return null
              return <DataRow key={i} label={lab} value={val} valueColor="#e2e8f0" />
            })}
          </div>
        )}

        {/* SELL stage */}
        {(sellSubmitted || sellFilled) && (
          <div style={{
            marginBottom: 6, padding: '6px 8px',
            background: 'rgba(239,68,68,0.04)',
            borderRadius: 6,
            borderLeft: '2px solid rgba(239,68,68,0.40)',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 3 }}>
              <span style={{ fontSize: 9, fontWeight: 900, color: '#f87171', letterSpacing: '0.5px' }}>
                {sellFilled ? '✓ SELL FILLED' : '→ SELL SUBMITTED'}
              </span>
              {sellFilled && (
                <span style={{ fontSize: 9, color: '#64748b', fontFamily: "'SF Mono', monospace" }}>
                  {fmtTime(sellFilled.timestamp)}
                </span>
              )}
            </div>
            {sellFilled?.details.map((d, i) => {
              const match = d.match(/^([A-Za-z\s/]+):\s*(.+)$/)
              if (!match) return null
              const lab = match[1].trim()
              const val = match[2].trim()
              if (lab === 'Action') return null
              const isPrice = lab.includes('Price') || lab.includes('Fill') || lab.includes('Cost')
              return (
                <DataRow key={i} label={lab} value={val} valueColor={isPrice ? '#c9a84c' : '#e2e8f0'} mono={isPrice} />
              )
            })}
          </div>
        )}

        {/* Additional order events (stop stages, target, etc) */}
        {items.filter(i => !['buy_submitted', 'buy_filled', 'sell_submitted', 'sell_filled', 'closed'].includes(i.stage)).map((item, idx) => (
          <div key={idx} style={{
            marginBottom: 4, padding: '4px 8px',
            background: 'rgba(148,163,184,0.04)',
            borderRadius: 4,
            borderLeft: '2px solid rgba(148,163,184,0.25)',
          }}>
            <div style={{ fontSize: 9, fontWeight: 700, color: '#94a3b8' }}>
              {item.title}
            </div>
            <div style={{ fontSize: 8, color: '#64748b', fontFamily: "'SF Mono', monospace" }}>
              {fmtTime(item.timestamp)}
            </div>
          </div>
        ))}
      </div>
    </td>
  )
}

// ── Empty Cell ──

function EmptyCell({ isManual = false }: { isManual?: boolean }) {
  return (
    <td style={{ padding: '4px 6px', verticalAlign: 'top' }}>
      <div style={{
        background: '#0d1525',
        borderRadius: 10,
        border: `1px solid ${isManual ? 'rgba(148,163,184,0.12)' : '#1e293b22'}`,
        padding: '12px 10px',
        minHeight: 50,
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 4,
      }}>
        {isManual ? (
          <>
            <span style={{ fontSize: 12 }}>👤</span>
            <span style={{ color: '#475569', fontSize: 9, fontWeight: 700, letterSpacing: '0.5px' }}>MANUAL</span>
            <span style={{ color: '#334155', fontSize: 8, fontWeight: 600 }}>Operator entry</span>
          </>
        ) : (
          <span style={{ color: '#1e293b', fontSize: 14 }}>—</span>
        )}
      </div>
    </td>
  )
}

// ── Grouping + Trade Row ──

type TradeMeta = { stn?: number | null; dir?: string; symbol?: string; ts?: string }
type TradeTimestamps = { buy_filled_ts?: string; sell_filled_ts?: string }

const EMPTY_ITEMS: FeedItem[] = []

/** Group feed items by trade_id, in first-seen order, with per-column counts. */
function groupFeedItems(items: FeedItem[]) {
  const tradeOrder: string[] = []
  const byTrade: Record<string, Record<string, FeedItem[]>> = {}
  const tradeMeta: Record<string, TradeMeta> = {}
  const tradeTimestamps: Record<string, TradeTimestamps> = {}
  const colCounts: Record<string, number> = { SCANNER: 0, STRATEGY: 0, GATEWAY: 0, PRETRADE: 0, ORDER: 0 }

  for (const item of items) {
    const tid = item.trade_id
    if (!byTrade[tid]) {
      byTrade[tid] = { SCANNER: [], STRATEGY: [], GATEWAY: [], PRETRADE: [], ORDER: [] }
      tradeOrder.push(tid)
      tradeMeta[tid] = { stn: item.session_trade_num, dir: item.direction, symbol: item.symbol, ts: item.timestamp }
      tradeTimestamps[tid] = {}
    }
    const bucket = item.bucket as string
    if (byTrade[tid][bucket]) byTrade[tid][bucket].push(item)
    if (bucket in colCounts) colCounts[bucket] += 1

    if (item.stage === 'buy_filled') tradeTimestamps[tid].buy_filled_ts = item.timestamp
    if (item.stage === 'sell_filled') tradeTimestamps[tid].sell_filled_ts = item.timestamp
  }
  return { tradeOrder, byTrade, tradeMeta, tradeTimestamps, colCounts }
}

interface TradeRowProps {
  tid: string
  rowIdx: number
  meta: TradeMeta
  buckets: Record<string, FeedItem[]>
  outcome?: TradeOutcome
  tradeData: TradeTimestamps
}

function sameItems(a: FeedItem[] | undefined, b: FeedItem[] | undefined): boolean {
  if (a === b) return true
  if (!a || !b || a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false
  return true
}

/**
 * Re-render a row only when its own trade changed. Grouping builds new bucket
 * arrays and meta objects on every poll, so compare their contents: items by
 * reference (structural sharing keeps unchanged ones), meta/timestamps by field.
 */
function tradeRowPropsEqual(prev: TradeRowProps, next: TradeRowProps): boolean {
  if (prev.tid !== next.tid || prev.rowIdx !== next.rowIdx || prev.outcome !== next.outcome) return false
  const pm = prev.meta, nm = next.meta
  if (pm.stn !== nm.stn || pm.dir !== nm.dir || pm.symbol !== nm.symbol || pm.ts !== nm.ts) return false
  const pt = prev.tradeData, nt = next.tradeData
  if (pt.buy_filled_ts !== nt.buy_filled_ts || pt.sell_filled_ts !== nt.sell_filled_ts) return false
  for (const col of COLS) if (!sameItems(prev.buckets[col], next.buckets[col])) return false
  return true
}

const TradeRow = memo(function TradeRow({ tid, rowIdx, meta, buckets, outcome, tradeData }: TradeRowProps) {
  return (
    <tr
      style={{
        background: rowIdx % 2 === 0 ? '#0b1120' : '#0d1525',
        cursor: 'pointer',
        transition: 'all 0.15s ease',
      }}
      onClick={() => {
        const ref = meta.stn ? String(meta.stn) : tid
        window.location.hash = `#trade-center?tab=story&trade=${encodeURIComponent(ref)}`
      }}
      onMouseEnter={(e) => {
        (e.currentTarget as HTMLElement).style.background = '#131a2b';
        (e.currentTarget as HTMLElement).style.boxShadow = '0 0 20px rgba(201,168,76,0.06)'
      }}
      onMouseLeave={(e) => {
        (e.currentTarget as HTMLElement).style.background = rowIdx % 2 === 0 ? '#0b1120' : '#0d1525';
        (e.currentTarget as HTMLElement).style.boxShadow = 'none'
      }}
    >
      {/* Trade Identity Column */}
      <td style={{ padding: '10px 14px', verticalAlign: 'top', background: '#0a0f1a', borderRadius: '8px 0 0 8px' }}>
        <div style={{ color: '#c9a84c', fontSize: 18, fontWeight: 900, letterSpacing: '-0.5px' }}>
          {meta.stn ? `#${meta.stn}` : '—'}
        </div>
        {tid && (
          <div style={{ color: '#475569', fontSize: 9, fontWeight: 600, marginTop: 2, fontFamily: 'ui-monospace, monospace' }}>
            ({tid})
          </div>
        )}
        {/* Contract symbol from PRETRADE */}
        {(() => {
          const optionStage = buckets['PRETRADE']?.find(item => item.stage === 'option_selected')
          const contractDetail = optionStage?.details?.find(d => d.startsWith('Contract:'))
          const contractSymbol = contractDetail ? contractDetail.replace('Contract:', '').trim() : null
          return contractSymbol ? (
            <div style={{ color: '#7dd3fc', fontSize: 9, fontWeight: 700, marginTop: 4, fontFamily: 'ui-monospace, monospace' }}>
              {contractSymbol}
            </div>
          ) : null
        })()}
        <div style={{
          marginTop: 6,
          color: meta.dir === 'CALL' ? '#4ade80' : meta.dir === 'PUT' ? '#f87171' : '#a9b7d4',
          fontSize: 12, fontWeight: 900,
          background: meta.dir === 'CALL' ? 'rgba(34,197,94,0.12)' : meta.dir === 'PUT' ? 'rgba(239,68,68,0.12)' : 'transparent',
          border: `1px solid ${meta.dir === 'CALL' ? 'rgba(34,197,94,0.30)' : meta.dir === 'PUT' ? 'rgba(239,68,68,0.30)' : 'transparent'}`,
          borderRadius: 5, padding: '3px 10px', display: 'inline-block',
        }}>{meta.dir || ''}</div>
        <div style={{ color: '#60a5fa', fontSize: 11, fontWeight: 800, marginTop: 4 }}>{meta.symbol}</div>
        <div style={{ color: '#475569', fontSize: 9, marginTop: 2, fontFamily: "'SF Mono', monospace" }}>{fmtTime(meta.ts || '')}</div>
        {outcome && <OutcomeBadge outcome={outcome} />}
      </td>

      {/* Specialized Stage Cells */}
      {(() => {
        // Detect manual trades — have ORDER events but no SCANNER/STRATEGY/GATEWAY
        const hasScanner  = (buckets['SCANNER']  || []).length > 0
        const hasStrategy = (buckets['STRATEGY'] || []).length > 0
        const hasGateway  = (buckets['GATEWAY']  || []).length > 0
        const hasOrder    = (buckets['ORDER']    || []).length > 0
        const isManual = hasOrder && !hasScanner && !hasStrategy && !hasGateway
        return (
          <>
            <ScannerCell        items={buckets['SCANNER']  || []} color={COL_META.SCANNER.color}  isManual={isManual} />
            <StrategyCell       items={buckets['STRATEGY'] || []} color={COL_META.STRATEGY.color} isManual={isManual} />
            <OptionGatewayCell  items={buckets['GATEWAY']  || []} color={COL_META.GATEWAY.color}  isManual={isManual} />
            <PreTradeCell       items={buckets['PRETRADE'] || []} color={COL_META.PRETRADE.color} isManual={isManual} />
            <OrderCell          items={buckets['ORDER']    || []} color={COL_META.ORDER.color}    outcome={outcome} tradeData={tradeData} />
          </>
        )
      })()}
    </tr>
  )
}, tradeRowPropsEqual)

// ══════════════════════════════════════════════════════════════════════════
// ── MAIN PAGE
// ══════════════════════════════════════════════════════════════════════════

export function LiveFeedPage() {
  const [searchInput, setSearchInput] = useState('')
  const [filterTrade, setFilterTrade] = useState<string | null>(null)

  const queryUrl = filterTrade
    ? `/api/views/live-feed?trade=${encodeURIComponent(filterTrade)}`
    : '/api/views/live-feed'

  const { data: json } = useApi<FeedResponse>(['live-feed', filterTrade], queryUrl, 5000)

  const items = json?.data?.items ?? EMPTY_ITEMS
  const status = json?.status ?? 'offline'
  const system = json?.data?.system ?? { running: false, broker_connected: false, environment: 'paper' }
  const total = json?.data?.total ?? 0
  const outcomes = json?.data?.trade_outcomes ?? {}

  // Group items by trade_id. Rebuilt only when the items array changes; React
  // Query's structural sharing keeps unchanged item references, which TradeRow
  // compares to skip rows whose trade did not change.
  const { tradeOrder, byTrade, tradeMeta, tradeTimestamps, colCounts } = useMemo(() => groupFeedItems(items), [items])

  const env = (system.environment || 'paper').toUpperCase()

  return (
    <div style={{ padding: '0', color: '#e2e8f0', fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace", fontSize: 13 }}>
      <AppPageHeader title="Live Feed" environment={env}>
        <PageHeaderChip tone={system.running ? 'live' : 'offline'}>
          {system.running ? 'Runtime Running' : 'Runtime Stopped'}
        </PageHeaderChip>
        <PageHeaderChip tone={system.broker_connected ? 'live' : 'offline'}>
          {system.broker_connected ? 'Broker Connected' : 'Broker Offline'}
        </PageHeaderChip>
        <PageHeaderChip tone={status === 'live' ? 'live' : 'offline'}>
          {tradeOrder.length} trades · {total} events
        </PageHeaderChip>
      </AppPageHeader>

      <div style={{ padding: '0 10px' }}>
        {/* Search */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10, justifyContent: 'center' }}>
          <form onSubmit={(e) => { e.preventDefault(); setFilterTrade(searchInput.trim() || null) }} style={{ display: 'flex', gap: 6 }}>
            <input type="text" value={searchInput} onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Trade# (e.g. 72)..."
              style={{ background: '#131a2b', border: '1px solid #1e293b', borderRadius: 6, padding: '5px 12px', color: '#e2e8f0', fontSize: '11px', fontFamily: 'inherit', width: 180, outline: 'none' }}
            />
            <button type="submit" style={{ background: '#c9a84c22', border: '1px solid #c9a84c44', borderRadius: 6, padding: '5px 12px', color: '#c9a84c', fontSize: '11px', cursor: 'pointer', fontWeight: 700 }}>
              Search
            </button>
          </form>
          {filterTrade && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, background: '#c9a84c15', border: '1px solid #c9a84c44', borderRadius: 8, padding: '4px 12px' }}>
              <span style={{ color: '#c9a84c', fontSize: '12px', fontWeight: 900 }}>#{filterTrade}</span>
              <button onClick={() => { setFilterTrade(null); setSearchInput('') }}
                style={{ background: '#ef444422', border: '1px solid #ef444444', borderRadius: 4, padding: '2px 8px', color: '#ef4444', fontSize: '9px', cursor: 'pointer', fontWeight: 700 }}>✕ Clear</button>
            </div>
          )}
        </div>

        {/* Table */}
        <div style={{ overflowX: 'auto' }}>
          <table style={{ width: '100%', borderCollapse: 'separate', borderSpacing: '0 6px', background: '#080e1a' }}>
            <thead>
              <tr>
                <th style={{ padding: '12px 14px', background: '#0d1525', fontSize: 11, fontWeight: 800, color: '#94a3b8', textAlign: 'left', width: 100, borderRadius: '10px 0 0 0' }}>
                  Trade
                </th>
                {COLS.map((col, ci) => (
                  <th key={col} style={{
                    padding: '12px 14px', background: '#0d1525',
                    fontSize: 11, fontWeight: 800, color: COL_META[col].color, textAlign: 'left',
                    borderBottom: `3px solid ${COL_META[col].color}`,
                    borderRadius: ci === COLS.length - 1 ? '0 10px 0 0' : undefined,
                  }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <span>{COL_META[col].icon}</span>
                      <div>
                        <div>{COL_META[col].label}</div>
                        <div style={{ fontSize: 8, fontWeight: 600, color: '#64748b', letterSpacing: '0.5px', marginTop: 1 }}>
                          {COL_META[col].subtitle}
                        </div>
                      </div>
                      <span style={{
                        marginLeft: 'auto',
                        background: `${COL_META[col].color}12`, border: `1px solid ${COL_META[col].color}30`,
                        borderRadius: 6, padding: '2px 8px', fontSize: 10, fontWeight: 800, color: COL_META[col].color,
                      }}>
                        {colCounts[col]}
                      </span>
                    </div>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {tradeOrder.map((tid, rowIdx) => (
                <TradeRow
                  key={tid}
                  tid={tid}
                  rowIdx={rowIdx}
                  meta={tradeMeta[tid]}
                  buckets={byTrade[tid]}
                  outcome={outcomes[tid]}
                  tradeData={tradeTimestamps[tid]}
                />
              ))}
            </tbody>
          </table>
        </div>

        {/* Empty state */}
        {tradeOrder.length === 0 && (
          <div style={{
            textAlign: 'center', padding: '60px 20px',
            background: '#0d1525', borderRadius: 12,
            border: '1px solid #1e293b44',
          }}>
            <div style={{ fontSize: 32, marginBottom: 12 }}>📡</div>
            <div style={{ fontSize: 14, fontWeight: 700, color: '#94a3b8', marginBottom: 4 }}>No Trade Activity</div>
            <div style={{ fontSize: 11, color: '#64748b' }}>Waiting for scanner signals...</div>
          </div>
        )}
      </div>
    </div>
  )
}
