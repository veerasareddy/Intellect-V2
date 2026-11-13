/**
 * AtmIvCard — Δ50 Implied Volatility display card.
 *
 * Single implementation shared by ManualOrdersPage (sm) and HealthPage (lg / inline).
 *
 * Color semantics (SPX / ES 0DTE context):
 *   < 40%          #64748b slate   — ultra-low, suppressed
 *   40–69%         #38bdf8 sky     — quiet session, thin premium
 *   70–90%         #e2e8f0 white   — typical 0DTE normal range
 *   90–120%        #fbbf24 amber   — elevated (CPI / FOMC level)
 *   > 120%         #f87171 red     — extreme macro event
 */

import React from 'react'
import type { AtmIvResult } from '../../hooks/useAtmIv'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

// ── IV colour helpers — Intellect theme palette ───────────────────────────────
// Theme: dark navy bg, gold accents (#c9a84c), sky blue (#7dd3fc), warm amber/yellow
// All colors blend with the existing Intellect dark theme.

function ivColor(iv: number | null): string {
  if (iv == null) return '#475569'
  const p = iv * 100
  if (p < 40)  return '#7dd3fc'   // sky blue  — suppressed (cheap options, calm market)
  if (p < 70)  return '#c9a84c'   // intellect gold — quiet, the signature color
  if (p < 90)  return '#fbbf24'   // warm amber — normal, active session
  if (p < 120) return '#fb923c'   // orange    — elevated, watch out
  return '#f87171'                // red       — extreme event
}

function ivBg(iv: number | null): string {
  if (iv == null) return 'rgba(71,85,105,0.08)'
  const p = iv * 100
  if (p < 40)  return 'rgba(125,211,252,0.09)'
  if (p < 70)  return 'rgba(201,168,76,0.10)'
  if (p < 90)  return 'rgba(251,191,36,0.10)'
  if (p < 120) return 'rgba(251,146,60,0.11)'
  return 'rgba(248,113,113,0.12)'
}

function ivBorder(iv: number | null): string {
  if (iv == null) return 'rgba(71,85,105,0.20)'
  const p = iv * 100
  if (p < 40)  return 'rgba(125,211,252,0.40)'
  if (p < 70)  return 'rgba(201,168,76,0.45)'
  if (p < 90)  return 'rgba(251,191,36,0.45)'
  if (p < 120) return 'rgba(251,146,60,0.48)'
  return 'rgba(248,113,113,0.52)'
}

function ivGlow(iv: number | null): string {
  if (iv == null) return 'transparent'
  const p = iv * 100
  if (p < 40)  return 'rgba(125,211,252,0.18)'
  if (p < 70)  return 'rgba(201,168,76,0.20)'
  if (p < 90)  return 'rgba(251,191,36,0.18)'
  if (p < 120) return 'rgba(251,146,60,0.20)'
  return 'rgba(248,113,113,0.22)'
}

function ivRegime(iv: number | null): string {
  if (iv == null) return '—'
  const p = iv * 100
  if (p < 40)  return 'SUPPRESSED'
  if (p < 70)  return 'QUIET'
  if (p < 90)  return 'NORMAL'
  if (p < 120) return 'ELEVATED'
  return 'EXTREME'
}

// ── Glow bar ─────────────────────────────────────────────────────────────────

function IvGlowBar({ iv, color }: { iv: number | null; color: string }) {
  const pct = iv != null ? Math.min(iv * 100, 150) / 150 : 0
  return (
    <div style={{
      position: 'relative', height: 3, borderRadius: 2,
      background: 'rgba(255,255,255,0.05)', overflow: 'hidden', marginTop: 4,
    }}>
      <div style={{
        position: 'absolute', left: 0, top: 0, bottom: 0,
        width: `${pct * 100}%`, background: color, borderRadius: 2,
        transition: 'width 0.6s ease',
        boxShadow: `0 0 8px ${color}90`,
      }} />
    </div>
  )
}

// ── Compact (sm) — pill pair in Manual Orders top bar ────────────────────────

function SmCard({ callIv, putIv, ageMs, stale }: Omit<AtmIvResult, 'loading'>) {
  const cColor = stale ? '#475569' : ivColor(callIv)
  const pColor = stale ? '#475569' : ivColor(putIv)
  const cStr   = callIv != null ? `${(callIv * 100).toFixed(1)}%` : '—'
  const pStr   = putIv  != null ? `${(putIv  * 100).toFixed(1)}%` : '—'
  const dotColor = ageMs == null ? '#475569' : ageMs < 2000 ? '#4ade80' : ageMs < 8000 ? '#fbbf24' : '#f87171'

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontFamily: MONO }}>
      {/* Label + dot */}
      <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2 }}>
        <span style={{ fontSize: 7, color: '#475569', fontWeight: 700, letterSpacing: '0.8px' }}>ATM IV</span>
        <span style={{
          width: 5, height: 5, borderRadius: '50%', background: dotColor, display: 'inline-block',
          animation: dotColor === '#4ade80' ? 'tick-pulse 1.2s ease-in-out infinite' : 'none',
        }} />
      </div>

      {/* Call pill */}
      <div style={{
        display: 'flex', flexDirection: 'column', alignItems: 'center',
        background: ivBg(callIv), border: `1px solid ${ivBorder(callIv)}`,
        borderRadius: 5, padding: '3px 8px', minWidth: 52,
        opacity: stale ? 0.5 : 1,
        boxShadow: stale ? 'none' : `0 0 8px ${ivGlow(callIv)}`,
      }}>
        <span style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '0.5px', lineHeight: 1 }}>C Δ50</span>
        <span style={{ fontSize: 13, fontWeight: 900, color: cColor, lineHeight: 1.2 }}>{cStr}</span>
      </div>

      {/* Put pill */}
      <div style={{
        display: 'flex', flexDirection: 'column', alignItems: 'center',
        background: ivBg(putIv), border: `1px solid ${ivBorder(putIv)}`,
        borderRadius: 5, padding: '3px 8px', minWidth: 52,
        opacity: stale ? 0.5 : 1,
        boxShadow: stale ? 'none' : `0 0 8px ${ivGlow(putIv)}`,
      }}>
        <span style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '0.5px', lineHeight: 1 }}>P Δ50</span>
        <span style={{ fontSize: 13, fontWeight: 900, color: pColor, lineHeight: 1.2 }}>{pStr}</span>
      </div>
    </div>
  )
}

// ── Full (lg) — horizontal strip for HealthPage ──────────────────────────────

function LgCard({ callIv, putIv, ageMs, stale }: Omit<AtmIvResult, 'loading'>) {
  const cColor  = stale ? '#475569' : ivColor(callIv)
  const pColor  = stale ? '#475569' : ivColor(putIv)
  const cStr    = callIv != null ? `${(callIv * 100).toFixed(1)}%` : '—'
  const pStr    = putIv  != null ? `${(putIv  * 100).toFixed(1)}%` : '—'
  const cRegime = stale ? 'STALE' : ivRegime(callIv)
  const pRegime = stale ? 'STALE' : ivRegime(putIv)

  const dotColor = ageMs == null ? '#475569' : ageMs < 2000 ? '#4ade80' : ageMs < 8000 ? '#fbbf24' : '#f87171'
  const ageLabel = ageMs == null ? 'loading' : ageMs < 2000 ? 'LIVE' : ageMs < 10000 ? `${(ageMs / 1000).toFixed(1)}s` : `${Math.round(ageMs / 1000)}s`
  const skewPp   = callIv != null && putIv != null ? Math.abs(callIv - putIv) * 100 : 0

  return (
    <div style={{ display: 'flex', alignItems: 'stretch', gap: 0, width: '100%', fontFamily: MONO }}>

      {/* ── CALL side ── */}
      <div style={{
        flex: 1, display: 'flex', flexDirection: 'column',
        background: ivBg(callIv), border: `1px solid ${ivBorder(callIv)}`,
        borderRight: 'none', borderRadius: '6px 0 0 6px',
        padding: '8px 14px', opacity: stale ? 0.55 : 1, transition: 'all 0.4s',
        boxShadow: stale ? 'none' : `inset 0 0 16px ${ivGlow(callIv)}`,
      }}>
        <div style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '1px', marginBottom: 2 }}>CALL Δ50</div>
        <div style={{ fontSize: 24, fontWeight: 900, color: cColor, lineHeight: 1, letterSpacing: '-0.5px' }}>{cStr}</div>
        <IvGlowBar iv={callIv} color={cColor} />
        <div style={{ fontSize: 7, fontWeight: 800, color: cColor, letterSpacing: '1px', marginTop: 4, opacity: 0.85 }}>{cRegime}</div>
      </div>

      {/* ── Centre meta strip ── */}
      <div style={{
        display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center',
        padding: '4px 10px', background: 'rgba(255,255,255,0.02)',
        border: '1px solid rgba(255,255,255,0.07)', gap: 4, minWidth: 54, flexShrink: 0,
      }}>
        <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2 }}>
          <div style={{
            width: 7, height: 7, borderRadius: '50%', background: dotColor,
            animation: dotColor === '#4ade80' ? 'tick-pulse 1.2s ease-in-out infinite' : 'none',
            boxShadow: dotColor !== '#475569' ? `0 0 6px ${dotColor}` : 'none',
          }} />
          <span style={{ fontSize: 7, color: dotColor, fontWeight: 700 }}>{ageLabel}</span>
        </div>
        <span style={{ fontSize: 8, color: '#334155', fontWeight: 800, letterSpacing: '0.5px' }}>IV</span>
        {skewPp > 2 && (
          <div style={{
            fontSize: 7, fontWeight: 800, color: '#fbbf24',
            background: 'rgba(251,191,36,0.10)', border: '1px solid rgba(251,191,36,0.28)',
            borderRadius: 3, padding: '1px 4px', letterSpacing: '0.3px', textAlign: 'center' as const,
          }}>
            {callIv! > putIv! ? 'C>' : 'P>'}{skewPp.toFixed(1)}
          </div>
        )}
      </div>

      {/* ── PUT side ── */}
      <div style={{
        flex: 1, display: 'flex', flexDirection: 'column',
        background: ivBg(putIv), border: `1px solid ${ivBorder(putIv)}`,
        borderLeft: 'none', borderRadius: '0 6px 6px 0',
        padding: '8px 14px', alignItems: 'flex-end',
        opacity: stale ? 0.55 : 1, transition: 'all 0.4s',
        boxShadow: stale ? 'none' : `inset 0 0 16px ${ivGlow(putIv)}`,
      }}>
        <div style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '1px', marginBottom: 2 }}>PUT Δ50</div>
        <div style={{ fontSize: 24, fontWeight: 900, color: pColor, lineHeight: 1, letterSpacing: '-0.5px' }}>{pStr}</div>
        <IvGlowBar iv={putIv} color={pColor} />
        <div style={{ fontSize: 7, fontWeight: 800, color: pColor, letterSpacing: '1px', marginTop: 4, opacity: 0.85 }}>{pRegime}</div>
      </div>
    </div>
  )
}

// ── Inline — rich compact card for HealthPage instrument column ───────────────

function InlineCard({ callIv, putIv, ageMs, stale }: Omit<AtmIvResult, 'loading'>) {
  const cColor = stale ? '#475569' : ivColor(callIv)
  const pColor = stale ? '#475569' : ivColor(putIv)
  const cStr   = callIv != null ? `${(callIv * 100).toFixed(1)}%` : '—'
  const pStr   = putIv  != null ? `${(putIv  * 100).toFixed(1)}%` : '—'
  const cRegime = stale ? 'STALE' : ivRegime(callIv)
  const pRegime = stale ? 'STALE' : ivRegime(putIv)
  const dotColor = ageMs == null ? '#475569' : ageMs < 2000 ? '#4ade80' : ageMs < 8000 ? '#fbbf24' : '#f87171'
  const skewPp = callIv != null && putIv != null ? Math.abs(callIv - putIv) * 100 : 0

  // Use the average IV for overall card glow
  const avgIv = callIv != null && putIv != null ? (callIv + putIv) / 2 : callIv ?? putIv

  return (
    <div style={{
      marginTop: 8,
      borderRadius: 8,
      border: `1px solid ${ivBorder(avgIv)}`,
      background: ivBg(avgIv),
      overflow: 'hidden',
      fontFamily: MONO,
      opacity: stale ? 0.6 : 1,
      boxShadow: stale ? 'none' : `0 0 20px ${ivGlow(avgIv)}`,
      transition: 'all 0.4s',
    }}>
      {/* Header row */}
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'space-between',
        padding: '5px 10px',
        borderBottom: '1px solid rgba(255,255,255,0.05)',
        background: 'rgba(0,0,0,0.15)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
          <div style={{
            width: 6, height: 6, borderRadius: '50%', background: dotColor,
            animation: dotColor === '#4ade80' ? 'tick-pulse 1.2s ease-in-out infinite' : 'none',
            boxShadow: dotColor !== '#475569' ? `0 0 5px ${dotColor}` : 'none',
          }} />
          <span style={{ fontSize: 8, color: '#94a3b8', fontWeight: 800, letterSpacing: '1px' }}>ATM IV</span>
        </div>
        {skewPp > 2 && (
          <span style={{
            fontSize: 7, fontWeight: 800, color: '#fbbf24',
            background: 'rgba(251,191,36,0.12)', border: '1px solid rgba(251,191,36,0.3)',
            borderRadius: 3, padding: '1px 5px',
          }}>
            SKEW {skewPp.toFixed(1)}%
          </span>
        )}
      </div>

      {/* Call + Put rows */}
      <div style={{ padding: '6px 10px', display: 'flex', flexDirection: 'column', gap: 5 }}>

        {/* CALL */}
        <div style={{
          display: 'flex', alignItems: 'center', justifyContent: 'space-between',
          padding: '4px 8px', borderRadius: 5,
          background: ivBg(callIv), border: `1px solid ${ivBorder(callIv)}`,
          boxShadow: `0 0 8px ${ivGlow(callIv)}`,
        }}>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            <span style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '0.5px' }}>CALL Δ50</span>
            <span style={{ fontSize: 7, color: cColor, fontWeight: 700, opacity: 0.8, letterSpacing: '0.8px' }}>{cRegime}</span>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 1 }}>
            <span style={{ fontSize: 18, fontWeight: 900, color: cColor, lineHeight: 1, letterSpacing: '-0.3px' }}>{cStr}</span>
            <IvGlowBar iv={callIv} color={cColor} />
          </div>
        </div>

        {/* PUT */}
        <div style={{
          display: 'flex', alignItems: 'center', justifyContent: 'space-between',
          padding: '4px 8px', borderRadius: 5,
          background: ivBg(putIv), border: `1px solid ${ivBorder(putIv)}`,
          boxShadow: `0 0 8px ${ivGlow(putIv)}`,
        }}>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            <span style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '0.5px' }}>PUT Δ50</span>
            <span style={{ fontSize: 7, color: pColor, fontWeight: 700, opacity: 0.8, letterSpacing: '0.8px' }}>{pRegime}</span>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 1 }}>
            <span style={{ fontSize: 18, fontWeight: 900, color: pColor, lineHeight: 1, letterSpacing: '-0.3px' }}>{pStr}</span>
            <IvGlowBar iv={putIv} color={pColor} />
          </div>
        </div>

      </div>
    </div>
  )
}

// ── Public component ──────────────────────────────────────────────────────────

export interface AtmIvCardProps {
  iv: AtmIvResult
  /** 'sm' = compact inline bar (ManualOrdersPage),  'lg' = full strip (HealthPage),  'inline' = 140px left column (HealthPage InstrumentPanel) */
  size?: 'sm' | 'lg' | 'inline'
}

export function AtmIvCard({ iv, size = 'sm' }: AtmIvCardProps) {
  const { callIv, putIv, ageMs, stale, loading } = iv

  if (loading && callIv == null && putIv == null) {
    return (
      <div style={{
        display: 'flex', alignItems: 'center',
        padding: size === 'lg' ? '8px 12px' : '3px 8px',
        borderRadius: 5,
        background: 'rgba(255,255,255,0.02)',
        border: '1px solid rgba(255,255,255,0.05)',
        opacity: 0.5, fontFamily: MONO,
        width: size === 'lg' ? '100%' : undefined,
      }}>
        <span style={{ fontSize: 8, color: '#475569' }}>
          {size === 'lg' ? 'ATM IV  loading…' : 'IV…'}
        </span>
      </div>
    )
  }

  if (size === 'lg')     return <LgCard     callIv={callIv} putIv={putIv} ageMs={ageMs} stale={stale} />
  if (size === 'inline') return <InlineCard callIv={callIv} putIv={putIv} ageMs={ageMs} stale={stale} />
  return                        <SmCard     callIv={callIv} putIv={putIv} ageMs={ageMs} stale={stale} />
}
