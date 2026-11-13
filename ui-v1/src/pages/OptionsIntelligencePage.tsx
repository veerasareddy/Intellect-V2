/**
 * OptionsIntelligencePage
 * ========================
 *
 * Visual standard: matches Portfolio & Risk / Wealth Milestone Tracker
 *   — deep navy gradients (#111d33 → #0c1525 → #0a1220)
 *   — gold (#c9a84c) as the single accent colour everywhere
 *   — monospace numbers, uppercase muted labels
 *   — SectionCard pattern with gold top-edge gradient
 *   — HeroMetric pattern for key numbers
 *
 * Data sources (all existing, no new subscriptions):
 *   - useDeltaLadderWS   → live spot, chain_expiry, per-strike delta/IV/greeks
 *   - useAtmIv           → ATM call/put IV + freshness (derived from snapshot)
 *   - useOptionsIntelligence → IV rank, HV (30s poll)
 *   - useAggregateMoxy   → Moxy across Δ10–70, full session bars (30s poll)
 *   - useOptionReadiness → bar readiness, VOG/Moxy thresholds (30s poll)
 *
 * Read-only. No orders. No lifecycle. No P&L. No broker calls.
 *
 * @author  Veera Sareddy
 * @product Intellect FinLab
 */

import React, { useMemo, useEffect, useState } from 'react'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { useAtmIv } from '../hooks/useAtmIv'
import { useDeltaLadderWS } from '../hooks/useDeltaLadderWS'
import { useOptionsIntelligence } from '../hooks/useOptionsIntelligence'
import { useAggregateMoxy } from '../hooks/useAggregateMoxy'
import type { AggMoxySide } from '../hooks/useAggregateMoxy'
import { useOptionReadiness } from '../hooks/useOptionReadiness'
import { useApi } from '../hooks/useApi'
import { moxyHistColorFromLabel } from '../utils/moxyColors'
import type { OptionReadinessResponse } from '../services/api'
import type { DeltaLadderSnapshot } from '../types/manual-orders'
import { syncTradingInstrument, PREFERRED_INSTRUMENT_KEY } from '../utils/tradingInstrument'

// ── Phase 2 data types ────────────────────────────────────────────────────────

interface PcRatioData {
  status: string
  ratio: number | null
  signal: 'BULL' | 'BEAR' | 'NEUTRAL'
  call_premium: number | null
  put_premium: number | null
  call_strikes: number
  put_strikes: number
}

interface GexBar { strike: number; gex: number }
interface GexData {
  status: string
  net_gex: number | null
  call_gex: number | null
  put_gex: number | null
  signal: 'BULL' | 'BEAR' | 'NEUTRAL'
  gex_wall_call: number | null
  gex_wall_put: number | null
  call_profile: GexBar[]
  put_profile: GexBar[]
  note: string
}

interface ZoneEntry { strike: number; gamma: number; delta: number }
interface ZonesData {
  status: string
  resistance_zones: ZoneEntry[]
  support_zones: ZoneEntry[]
  atm_gamma: number | null
  max_pain_approx: number | null
  underlying: number | null
}

interface Phase2Response {
  status: 'ok' | 'warming'
  symbol: string
  underlying: number | null
  chain_expiry: string
  put_call_ratio: PcRatioData
  gex_profile: GexData
  strike_zones: ZonesData
}

function usePhase2(symbol: string | null) {
  return useApi<Phase2Response>(
    ['phase2', symbol ?? '__none__'],
    symbol ? `/api/options/phase2/${encodeURIComponent(symbol)}` : '/api/options/phase2/__none__',
    30_000,
  )
}

// ── Instrument bootstrap ─────────────────────────────────────────────────────

function readCachedInstrument(): string {
  try {
    const cached = localStorage.getItem(PREFERRED_INSTRUMENT_KEY)
    if (cached && cached.length >= 1 && cached.length <= 10) return cached.toUpperCase()
  } catch { /* ignore */ }
  return 'SPX'
}

// ── Design tokens (matches Portfolio & Risk / Wealth pages) ──────────────────

const MONO = "'SF Mono','Fira Code','Consolas',monospace"

const PANEL = {
  background: 'linear-gradient(160deg, #111d33 0%, #0c1525 50%, #0a1220 100%)',
  border:     '1px solid #1e293b',
  borderRadius: 12,
  padding:    '18px 20px',
  boxShadow:  'inset 0 1px 0 rgba(255,255,255,0.03), 0 4px 16px rgba(0,0,0,0.25)',
} as const

const PANEL_GOLD = {
  ...PANEL,
  border:    '1px solid #c9a84c33',
  boxShadow: '0 0 20px rgba(201,168,76,0.06), inset 0 1px 0 rgba(201,168,76,0.1)',
} as const

function GoldEdge() {
  return (
    <div style={{
      position: 'absolute', top: 0, left: '10%', right: '10%', height: 1,
      background: 'linear-gradient(90deg, transparent, #c9a84c66, transparent)',
    }} />
  )
}

function SectionHeader({ title, right }: { title: string; right?: React.ReactNode }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 14 }}>
      <div style={{ width: 3, height: 16, borderRadius: 2, background: 'linear-gradient(180deg, #c9a84c, #d4af5a)', flexShrink: 0 }} />
      <span style={{ color: '#c9a84c', fontSize: '0.68rem', fontWeight: 800, letterSpacing: '1.2px', textTransform: 'uppercase' }}>
        {title}
      </span>
      <div style={{ flex: 1, height: 1, background: 'linear-gradient(90deg, #c9a84c22, transparent)' }} />
      {right}
    </div>
  )
}

// ── Signal types ──────────────────────────────────────────────────────────────

type SignalLevel = 'STRONG_BULL' | 'BULL' | 'NEUTRAL' | 'BEAR' | 'STRONG_BEAR' | 'VOLATILE' | 'EXTREME'

const SIGNAL_STYLE: Record<SignalLevel, { bg: string; border: string; text: string; icon: string }> = {
  STRONG_BULL: { bg: 'rgba(34,197,94,0.15)',   border: 'rgba(34,197,94,0.45)',   text: '#4ade80', icon: '↑' },
  BULL:        { bg: 'rgba(74,222,128,0.10)',   border: 'rgba(74,222,128,0.35)',  text: '#86efac', icon: '↗' },
  NEUTRAL:     { bg: 'rgba(100,116,139,0.10)',  border: 'rgba(100,116,139,0.30)', text: '#94a3b8', icon: '→' },
  BEAR:        { bg: 'rgba(251,191,36,0.10)',   border: 'rgba(251,191,36,0.35)',  text: '#fbbf24', icon: '↘' },
  STRONG_BEAR: { bg: 'rgba(239,68,68,0.12)',    border: 'rgba(239,68,68,0.40)',   text: '#f87171', icon: '↓' },
  VOLATILE:    { bg: 'rgba(167,139,250,0.12)',  border: 'rgba(167,139,250,0.40)', text: '#a78bfa', icon: '⚡' },
  EXTREME:     { bg: 'rgba(249,115,22,0.12)',   border: 'rgba(249,115,22,0.40)',  text: '#fb923c', icon: '🔥' },
}

function SignalBadge({ level, fullWidth }: { level: SignalLevel; fullWidth?: boolean }) {
  const s = SIGNAL_STYLE[level]
  return (
    <div style={{
      display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 6,
      background: s.bg, border: `1px solid ${s.border}`, borderRadius: 8,
      padding: '5px 14px', color: s.text,
      fontFamily: MONO, fontWeight: 800, fontSize: 10, letterSpacing: '0.8px',
      textTransform: 'uppercase', width: fullWidth ? '100%' : undefined,
    }}>
      {s.icon} {level.replace('_', ' ')}
    </div>
  )
}

// ── Pure signal computation ───────────────────────────────────────────────────

function ivRegimeSignal(ivRank: number | null, atmIv: number | null): SignalLevel {
  if (ivRank !== null) {
    if (ivRank < 15)  return 'BULL'
    if (ivRank < 60)  return 'NEUTRAL'
    if (ivRank < 80)  return 'BEAR'
    return 'STRONG_BEAR'
  }
  if (atmIv !== null) {
    const p = atmIv * 100
    if (p < 40)  return 'BULL'
    if (p < 90)  return 'NEUTRAL'
    if (p < 120) return 'BEAR'
    return 'STRONG_BEAR'
  }
  return 'NEUTRAL'
}

function ivRegimeName(ivRank: number | null, atmIv: number | null): string {
  if (ivRank !== null) {
    if (ivRank < 15)  return 'SUPPRESSED'
    if (ivRank < 30)  return 'QUIET'
    if (ivRank < 60)  return 'NORMAL'
    if (ivRank < 80)  return 'ELEVATED'
    return 'EXTREME'
  }
  if (atmIv !== null) {
    const p = atmIv * 100
    if (p < 40)  return 'SUPPRESSED'
    if (p < 70)  return 'QUIET'
    if (p < 90)  return 'NORMAL'
    if (p < 120) return 'ELEVATED'
    return 'EXTREME'
  }
  return 'NORMAL'
}

interface EM {
  dollar: number; pct: number; low: number; high: number; dte: number; expiry: string
}

function computeExpectedMove(atmIv: number, spot: number, chainExpiry: string | null | undefined): EM | null {
  if (!atmIv || !spot || !chainExpiry) return null
  const yr = parseInt(chainExpiry.slice(0, 4), 10)
  const mo = parseInt(chainExpiry.slice(4, 6), 10) - 1
  const dy = parseInt(chainExpiry.slice(6, 8), 10)
  const dte = Math.max(0, (new Date(yr, mo, dy, 16, 0, 0).getTime() - Date.now()) / 86_400_000)
  if (dte <= 0) return null
  const em_pct    = atmIv * Math.sqrt(dte / 365)
  const em_dollar = spot * em_pct
  return {
    dollar: em_dollar, pct: em_pct,
    low: spot - em_dollar, high: spot + em_dollar, dte,
    expiry: `${String(mo + 1).padStart(2, '0')}/${String(dy).padStart(2, '0')}`,
  }
}

function expectedMoveSignal(spot: number, low: number, high: number, emPct: number): SignalLevel {
  if (emPct > 0.015) return 'EXTREME'
  if (emPct < 0.002) return 'NEUTRAL'
  const pos = (spot - low) / Math.max(high - low, 0.01)
  if (pos > 0.75) return 'BEAR'
  if (pos < 0.25) return 'BULL'
  return 'NEUTRAL'
}

function masterSignal(signals: SignalLevel[]): { level: SignalLevel; score: number } {
  const scoreMap: Record<string, number> = { STRONG_BULL: 2, BULL: 1, NEUTRAL: 0, BEAR: -1, STRONG_BEAR: -2, EXTREME: 0, VOLATILE: 0 }
  if (signals.some(s => s === 'VOLATILE')) return { level: 'VOLATILE', score: 0 }
  const score = signals.reduce((sum, s) => sum + (scoreMap[s] ?? 0), 0)
  if (score >= 2)  return { level: 'BULL', score }
  if (score <= -2) return { level: 'BEAR', score }
  if (score <= -1) return { level: 'BEAR', score }
  if (score >= 1)  return { level: 'BULL', score }
  return { level: 'NEUTRAL', score }
}

// ── IV colour (matching AtmIvCard) ────────────────────────────────────────────

function ivColor(iv: number | null): string {
  if (iv == null) return '#475569'
  const p = iv * 100
  if (p < 40)  return '#475569'
  if (p < 70)  return '#7dd3fc'
  if (p < 90)  return '#e2e8f0'
  if (p < 120) return '#fbbf24'
  return '#f87171'
}
function ivBorder(iv: number | null): string {
  if (iv == null) return 'rgba(71,85,105,0.18)'
  const p = iv * 100
  if (p < 40)  return 'rgba(71,85,105,0.18)'
  if (p < 70)  return 'rgba(125,211,252,0.28)'
  if (p < 90)  return 'rgba(226,232,240,0.14)'
  if (p < 120) return 'rgba(251,191,36,0.38)'
  return 'rgba(248,113,113,0.42)'
}

// ── Text lookup ───────────────────────────────────────────────────────────────

const IV_TEXT: Record<string, { heading: string; body: string; action: string }> = {
  SUPPRESSED: { heading: "Options are extremely cheap",     body: "Debit spreads and directional plays are very favorably priced.", action: "→ Best conditions for debit entries. Credit spread edge is at minimum." },
  QUIET:      { heading: "Options are cheap",               body: "Low IV. Directional plays are inexpensive.",                     action: "→ Debit spreads are well-priced. Credit premiums are thin." },
  NORMAL:     { heading: "Normal volatility environment",   body: "Options are fairly priced. No edge for buyers or sellers.",      action: "→ Balanced conditions. Follow standard entry rules." },
  ELEVATED:   { heading: "Elevated fear in the market",     body: "Premium sellers have an edge right now.",                       action: "→ Credit spread conditions are ideal. System edge is elevated." },
  EXTREME:    { heading: "Extreme volatility — event pricing", body: "Abnormally high fear. Reduce size significantly.",            action: "→ Size down 50%+. Widen stops. Avoid tight spreads." },
}
const EM_TEXT: Record<string, { heading: string; action: string }> = {
  NEUTRAL:  { heading: "Spot is centered in range",     action: "→ No structural bias. Equal expected-move risk both sides." },
  BULL:     { heading: "Stretched to the downside",     action: "→ Call entries near spot have favorable expected-move positioning." },
  BEAR:     { heading: "Stretched to the upside",       action: "→ Call entries carry higher reversal risk. Wait for pullback." },
  EXTREME:  { heading: "Large move expected today",     action: "→ Size down. Avoid short-delta plays — tail risk is priced." },
}

// ── MetricRow (matches Portfolio & Risk) ─────────────────────────────────────

function MetricRow({ label, value, color, border }: { label: string; value: string; color?: string; border?: boolean }) {
  return (
    <div style={{
      display: 'flex', justifyContent: 'space-between', alignItems: 'center',
      padding: '5px 0', fontSize: '0.82rem',
      borderBottom: border !== false ? '1px solid rgba(30,41,59,0.4)' : 'none',
    }}>
      <span style={{ color: '#7a8ba8', fontWeight: 500 }}>{label}</span>
      <span style={{ color: color || '#edf3ff', fontWeight: 700, fontFamily: MONO, letterSpacing: '-0.2px' }}>{value}</span>
    </div>
  )
}

// ── HeroMetric (matches Portfolio & Risk HeroCard) ────────────────────────────

function HeroMetric({ label, value, color, accent, sub }: {
  label: string; value: string; color?: string; accent?: boolean; sub?: string
}) {
  return (
    <div style={{
      flex: '1 1 120px', position: 'relative',
      background: PANEL.background,
      border: accent ? '1px solid #c9a84c55' : PANEL.border,
      borderRadius: 10, padding: '13px 16px',
      boxShadow: accent ? '0 0 18px rgba(201,168,76,0.07), inset 0 1px 0 rgba(201,168,76,0.1)' : PANEL.boxShadow,
    }}>
      {accent && <div style={{ position: 'absolute', top: 0, left: '15%', right: '15%', height: 1, background: 'linear-gradient(90deg, transparent, #c9a84c88, transparent)' }} />}
      <div style={{ color: '#7a8ba8', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase', marginBottom: 5 }}>{label}</div>
      <div style={{ color: color || '#edf3ff', fontSize: '1.35rem', fontWeight: 800, fontFamily: MONO, letterSpacing: '-0.3px', lineHeight: 1 }}>{value}</div>
      {sub && <div style={{ color: '#475569', fontSize: '0.65rem', fontWeight: 600, letterSpacing: '0.5px', marginTop: 4 }}>{sub}</div>}
    </div>
  )
}

// ── IV Regime Card ────────────────────────────────────────────────────────────

function IvRegimeCard({ symbol, snap }: { symbol: string; snap: DeltaLadderSnapshot | null }) {
  const iv = useAtmIv(symbol, snap ?? undefined)
  const { data: intel } = useOptionsIntelligence(symbol)

  const callIv = iv.callIv
  const putIv  = iv.putIv
  const atmIv  = callIv ?? putIv
  const ivRank = intel?.iv_rank_pct ?? null
  const hv     = intel?.hv_20d ?? null
  const ivHv   = intel?.iv_hv_ratio ?? null
  const regime = ivRegimeName(ivRank, atmIv)
  const signal = ivRegimeSignal(ivRank, atmIv)
  const text   = IV_TEXT[regime] ?? IV_TEXT['NORMAL']

  // ATM row greeks from snapshot (now carried through via schema change)
  const atmCall = snap?.calls?.find(r => r.is_atm) ?? null
  const atmPut  = snap?.puts?.find(r => r.is_atm) ?? null
  const gamma   = atmCall?.gamma  ?? atmPut?.gamma  ?? null
  const theta   = atmCall?.theta  ?? atmPut?.theta  ?? null
  const vega    = atmCall?.vega   ?? atmPut?.vega   ?? null
  const spread  = atmCall?.spread ?? atmPut?.spread ?? null
  const skewPp  = callIv != null && putIv != null ? Math.abs(callIv - putIv) * 100 : 0

  const dotColor = iv.ageMs == null ? '#475569' : iv.ageMs < 1000 ? '#4ade80' : iv.ageMs < 3000 ? '#fbbf24' : '#f87171'

  // Chain health
  const dataHealth  = snap?.data_health ?? null
  const parityDrift = snap?.parity_drift_points ?? null
  const healthColor = dataHealth === 'live' ? '#4ade80' : dataHealth === 'delayed' ? '#fbbf24' : '#f87171'

  // Spread color — same as MarketContextPanel thresholds
  const spreadColor = spread == null ? '#64748b' : spread <= 0.10 ? '#4ade80' : spread <= 0.30 ? '#facc15' : '#f87171'

  return (
    <div style={{ ...PANEL, position: 'relative', opacity: iv.stale ? 0.65 : 1, transition: 'opacity 0.4s' }}>
      <GoldEdge />

      {/* Header */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
        <span style={{ color: '#7a8ba8', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase' }}>IV Regime</span>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          {dataHealth && (
            <span style={{ fontSize: 7, color: healthColor, fontFamily: MONO, fontWeight: 700, padding: '1px 5px', borderRadius: 2, background: `${healthColor}18`, border: `1px solid ${healthColor}40` }}>
              {dataHealth.toUpperCase()}
            </span>
          )}
          <div style={{ width: 6, height: 6, borderRadius: '50%', background: dotColor, animation: dotColor === '#4ade80' ? 'tick-pulse 1.2s ease-in-out infinite' : 'none' }} />
          <span style={{ fontSize: 7, color: dotColor, fontFamily: MONO, fontWeight: 700 }}>
            {iv.ageMs == null ? 'loading' : iv.ageMs < 1000 ? 'LIVE' : `${(iv.ageMs / 1000).toFixed(1)}s`}
          </span>
        </div>
      </div>

      {/* Parity warning */}
      {parityDrift != null && parityDrift > 2 && (
        <div style={{ fontSize: 8, color: '#fbbf24', background: 'rgba(251,191,36,0.08)', border: '1px solid rgba(251,191,36,0.2)', borderRadius: 4, padding: '2px 7px', marginBottom: 8 }}>
          ⚠ Feed vs chain drift: {parityDrift.toFixed(1)}pts
        </div>
      )}

      {/* Call/Put IV side-by-side */}
      <div style={{ display: 'flex', gap: 0, marginBottom: 10 }}>
        <div style={{
          flex: 1, padding: '7px 10px',
          background: `rgba(${callIv != null && callIv * 100 < 70 ? '125,211,252' : '226,232,240'},0.05)`,
          border: `1px solid ${ivBorder(callIv)}`, borderRight: 'none', borderRadius: '6px 0 0 6px',
        }}>
          <div style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '1px', marginBottom: 2 }}>CALL Δ50</div>
          <div style={{ fontSize: 24, fontWeight: 900, color: ivColor(callIv), lineHeight: 1, fontFamily: MONO }}>
            {callIv != null ? `${(callIv * 100).toFixed(1)}%` : '—'}
          </div>
          <div style={{ height: 2, background: 'rgba(255,255,255,0.05)', borderRadius: 1, overflow: 'hidden', marginTop: 4 }}>
            <div style={{ height: '100%', width: callIv != null ? `${Math.min(callIv * 100, 150) / 150 * 100}%` : '0%', background: ivColor(callIv), borderRadius: 1, transition: 'width 0.6s' }} />
          </div>
          <div style={{ fontSize: 7, fontWeight: 800, color: ivColor(callIv), letterSpacing: '0.9px', marginTop: 2, opacity: 0.8 }}>{regime}</div>
        </div>

        <div style={{
          display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center',
          padding: '3px 8px', background: 'rgba(255,255,255,0.02)',
          border: '1px solid rgba(255,255,255,0.06)', minWidth: 42, flexShrink: 0,
        }}>
          <span style={{ fontSize: 6, color: '#334155', fontWeight: 800 }}>IV</span>
          {skewPp > 2 && (
            <div style={{ fontSize: 7, fontWeight: 800, color: '#fbbf24', background: 'rgba(251,191,36,0.10)', border: '1px solid rgba(251,191,36,0.25)', borderRadius: 3, padding: '1px 3px', marginTop: 2 }}>
              {callIv! > putIv! ? 'C>' : 'P>'}{skewPp.toFixed(1)}
            </div>
          )}
        </div>

        <div style={{
          flex: 1, padding: '7px 10px', alignItems: 'flex-end',
          display: 'flex', flexDirection: 'column',
          background: `rgba(${putIv != null && putIv * 100 < 70 ? '125,211,252' : '226,232,240'},0.05)`,
          border: `1px solid ${ivBorder(putIv)}`, borderLeft: 'none', borderRadius: '0 6px 6px 0',
        }}>
          <div style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '1px', marginBottom: 2 }}>PUT Δ50</div>
          <div style={{ fontSize: 24, fontWeight: 900, color: ivColor(putIv), lineHeight: 1, fontFamily: MONO }}>
            {putIv != null ? `${(putIv * 100).toFixed(1)}%` : '—'}
          </div>
          <div style={{ height: 2, background: 'rgba(255,255,255,0.05)', borderRadius: 1, overflow: 'hidden', marginTop: 4, width: '100%' }}>
            <div style={{ height: '100%', width: putIv != null ? `${Math.min(putIv * 100, 150) / 150 * 100}%` : '0%', background: ivColor(putIv), borderRadius: 1, transition: 'width 0.6s' }} />
          </div>
          <div style={{ fontSize: 7, fontWeight: 800, color: ivColor(putIv), letterSpacing: '0.9px', marginTop: 2, opacity: 0.8 }}>{regime}</div>
        </div>
      </div>

      {/* HV / IV/HV / Spread stats */}
      <div style={{ display: 'flex', gap: 5, marginBottom: 8 }}>
        {[
          { label: 'HV 20D',  val: hv    != null ? `${(hv * 100).toFixed(1)}%` : '—',    c: '#7a8ba8' },
          { label: 'IV/HV',   val: ivHv  != null ? `${ivHv.toFixed(2)}×` : '—',           c: ivHv == null ? '#475569' : ivHv > 1.3 ? '#fbbf24' : ivHv < 0.9 ? '#4ade80' : '#7a8ba8' },
          { label: 'SPREAD',  val: spread != null ? `$${spread.toFixed(2)}` : '—',         c: spreadColor },
        ].map(({ label, val, c }) => (
          <div key={label} style={{ flex: 1, padding: '4px 8px', background: 'rgba(255,255,255,0.02)', borderRadius: 5, border: '1px solid rgba(30,41,59,0.6)' }}>
            <div style={{ color: '#475569', fontSize: '0.6rem', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase' }}>{label}</div>
            <div style={{ color: c, fontSize: '0.82rem', fontWeight: 800, fontFamily: MONO }}>{val}</div>
          </div>
        ))}
      </div>

      {/* ATM Greeks row */}
      {(gamma != null || theta != null || vega != null) && (
        <div style={{ display: 'flex', gap: 0, marginBottom: 8, borderRadius: 5, border: '1px solid rgba(30,41,59,0.5)', overflow: 'hidden' }}>
          {[
            { label: 'GAMMA', val: gamma, fmt: (v: number) => v.toFixed(4), c: '#7dd3fc', tip: 'Delta change per 1pt' },
            { label: 'THETA', val: theta, fmt: (v: number) => v.toFixed(3), c: '#f87171', tip: 'Daily decay ($)' },
            { label: 'VEGA',  val: vega,  fmt: (v: number) => v.toFixed(3), c: '#a78bfa', tip: 'P&L per 1% IV ($)' },
          ].map(({ label, val, fmt, c, tip }, i) => (
            <div key={label} title={tip} style={{
              flex: 1, padding: '4px 0', textAlign: 'center',
              borderLeft: i > 0 ? '1px solid rgba(30,41,59,0.5)' : 'none',
              background: 'rgba(255,255,255,0.015)',
            }}>
              <div style={{ color: '#475569', fontSize: '0.6rem', fontWeight: 700, letterSpacing: '0.8px' }}>{label}</div>
              <div style={{ color: c, fontSize: '0.78rem', fontWeight: 800, fontFamily: MONO }}>{val != null ? fmt(val) : '—'}</div>
            </div>
          ))}
        </div>
      )}

      {/* IV Rank / pending */}
      {ivRank !== null ? (
        <div style={{ marginBottom: 8 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 2 }}>
            <span style={{ color: '#475569', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase' }}>IV RANK</span>
            <span style={{ color: '#edf3ff', fontSize: '0.72rem', fontWeight: 800, fontFamily: MONO }}>{ivRank.toFixed(1)}%</span>
          </div>
          <div style={{ height: 3, background: 'rgba(30,41,59,0.8)', borderRadius: 2, overflow: 'hidden' }}>
            <div style={{ height: '100%', width: `${Math.min(ivRank, 100)}%`, background: ivRank < 30 ? '#4ade80' : ivRank < 60 ? '#94a3b8' : '#fbbf24', borderRadius: 2, transition: 'width 0.6s' }} />
          </div>
        </div>
      ) : (
        <div style={{ color: '#334155', fontSize: '0.65rem', fontStyle: 'italic', marginBottom: 6 }}>IV Rank: 5-day approx pending</div>
      )}

      {/* Text insight */}
      <div style={{ borderTop: '1px solid rgba(30,41,59,0.5)', paddingTop: 8, marginTop: 2 }}>
        <div style={{ color: '#cbd5e1', fontSize: '0.78rem', fontWeight: 700, marginBottom: 3 }}>{text.heading}</div>
        <div style={{ color: '#64748b', fontSize: '0.75rem', lineHeight: 1.5 }}>{text.body}</div>
        <div style={{ color: '#7dd3fc', fontSize: '0.75rem', marginTop: 4, fontWeight: 600 }}>{text.action}</div>
      </div>

      <div style={{ marginTop: 10 }}>
        <SignalBadge level={signal} fullWidth />
      </div>
    </div>
  )
}

// ── Expected Move Card ────────────────────────────────────────────────────────

function ExpectedMoveCard({ symbol, snap }: { symbol: string; snap: DeltaLadderSnapshot | null }) {
  const iv   = useAtmIv(symbol, snap ?? undefined)
  const spot = snap?.effective_underlying ?? snap?.underlying_price ?? null
  const expiry = snap?.chain_expiry ?? null
  const atmIvAvg = iv.callIv != null && iv.putIv != null
    ? (iv.callIv + iv.putIv) / 2
    : iv.callIv ?? iv.putIv ?? null

  const em = useMemo(
    () => (atmIvAvg && spot ? computeExpectedMove(atmIvAvg, spot, expiry) : null),
    [atmIvAvg, spot, expiry],
  )
  const signal: SignalLevel = em ? expectedMoveSignal(spot!, em.low, em.high, em.pct) : 'NEUTRAL'
  const text = EM_TEXT[signal === 'EXTREME' ? 'EXTREME' : signal === 'BULL' ? 'BULL' : signal === 'BEAR' ? 'BEAR' : 'NEUTRAL']
  const spotPct = em && spot ? Math.max(0, Math.min(100, ((spot - em.low) / Math.max(em.high - em.low, 0.01)) * 100)) : 50

  return (
    <div style={{ ...PANEL, position: 'relative' }}>
      <GoldEdge />

      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
        <span style={{ color: '#7a8ba8', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase' }}>Expected Move</span>
        {expiry && em && (
          <span style={{ color: '#475569', fontSize: '0.65rem', fontFamily: MONO }}>
            {em.expiry} · {em.dte < 1 ? '0DTE' : `${Math.ceil(em.dte)}DTE`}
          </span>
        )}
      </div>

      {em ? (
        <>
          {/* Hero number */}
          <div style={{ marginBottom: 14 }}>
            <div style={{ color: '#7dd3fc', fontSize: '1.8rem', fontWeight: 900, fontFamily: MONO, letterSpacing: '-0.5px', lineHeight: 1 }}>
              ±${em.dollar.toFixed(2)}
            </div>
            <div style={{ color: '#475569', fontSize: '0.75rem', fontFamily: MONO, marginTop: 2 }}>{(em.pct * 100).toFixed(2)}%</div>
          </div>

          {/* Range bar */}
          <div style={{ marginBottom: 10 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4, fontSize: '0.65rem', fontFamily: MONO, color: '#475569' }}>
              <span>{em.low.toFixed(spot && spot > 1000 ? 0 : 2)}</span>
              <span style={{ color: '#334155' }}>Expected Range</span>
              <span>{em.high.toFixed(spot && spot > 1000 ? 0 : 2)}</span>
            </div>
            <div style={{ position: 'relative', height: 8, background: 'rgba(30,41,59,0.8)', borderRadius: 4 }}>
              {/* Range zones */}
              <div style={{ position: 'absolute', left: '0%', right: '75%', top: 0, bottom: 0, background: 'rgba(34,197,94,0.08)', borderRadius: '4px 0 0 4px' }} />
              <div style={{ position: 'absolute', left: '75%', right: '0%', top: 0, bottom: 0, background: 'rgba(239,68,68,0.08)', borderRadius: '0 4px 4px 0' }} />
              {/* Spot dot */}
              <div style={{
                position: 'absolute', top: '50%', left: `${spotPct}%`,
                transform: 'translate(-50%, -50%)',
                width: 12, height: 12, borderRadius: '50%',
                background: 'var(--accent-gold,#c9a84c)',
                boxShadow: '0 0 10px rgba(201,168,76,0.8)',
                transition: 'left 0.4s ease', zIndex: 2,
              }} />
            </div>
            {spot && (
              <div style={{ textAlign: 'center', fontSize: '0.68rem', color: '#c9a84c', fontFamily: MONO, marginTop: 3, fontWeight: 700 }}>
                {spot.toFixed(spot > 1000 ? 0 : 2)} now
              </div>
            )}
          </div>
        </>
      ) : (
        <div style={{ color: '#334155', fontFamily: MONO, fontSize: '0.8rem', marginBottom: 14 }}>Calculating…</div>
      )}

      <div style={{ borderTop: '1px solid rgba(30,41,59,0.5)', paddingTop: 8, marginBottom: 10 }}>
        <div style={{ color: '#cbd5e1', fontSize: '0.78rem', fontWeight: 700, marginBottom: 3 }}>{text.heading}</div>
        <div style={{ color: '#7dd3fc', fontSize: '0.75rem', fontWeight: 600 }}>{text.action}</div>
      </div>

      <SignalBadge level={signal} fullWidth />
    </div>
  )
}

// ── Phase 2 card components ───────────────────────────────────────────────────

function PcRatioCard({ data }: { data: Phase2Response | null | undefined }) {
  const pc = data?.put_call_ratio
  const ratio = pc?.ratio ?? null
  const signal: SignalLevel = (pc?.signal as SignalLevel) ?? 'NEUTRAL'
  const s = SIGNAL_STYLE[signal]

  const callPrem = pc?.call_premium ?? null
  const putPrem  = pc?.put_premium  ?? null
  const total    = callPrem != null && putPrem != null ? callPrem + putPrem : null
  const callPct  = total ? (callPrem! / total) * 100 : 50
  const putPct   = total ? (putPrem!  / total) * 100 : 50

  const warming = !pc || pc.status !== 'ok' || ratio == null

  const TEXT: Record<string, { h: string; b: string }> = {
    BULL:    { h: 'Call Dominance',    b: 'More premium in calls. Directional buyers leaning bullish.' },
    BEAR:    { h: 'Put Dominance',     b: 'Heavy put buying. Protection demand elevated — bearish lean.' },
    NEUTRAL: { h: 'Balanced Flow',     b: 'Put and call premium flows are roughly equal.' },
  }
  const t = TEXT[signal] ?? TEXT['NEUTRAL']

  return (
    <div style={{ ...PANEL, position: 'relative' }}>
      <GoldEdge />
      <div style={{ color: '#7a8ba8', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 10 }}>Put / Call Ratio</div>

      {warming ? (
        <div style={{ color: '#334155', fontSize: '0.75rem', fontFamily: MONO, textAlign: 'center', paddingTop: 12 }}>Warming up…</div>
      ) : (
        <>
          {/* Hero ratio */}
          <div style={{ textAlign: 'center', marginBottom: 12 }}>
            <div style={{ fontSize: '2rem', fontWeight: 900, fontFamily: MONO, color: s.text, lineHeight: 1 }}>
              {ratio!.toFixed(2)}
            </div>
            <div style={{ fontSize: '0.65rem', color: '#475569', fontFamily: MONO, marginTop: 2 }}>P/C premium ratio</div>
          </div>

          {/* Premium flow bar */}
          <div style={{ marginBottom: 10 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.6rem', color: '#475569', fontFamily: MONO, marginBottom: 3 }}>
              <span style={{ color: '#6ee7b7' }}>CALLS {callPct.toFixed(0)}%</span>
              <span style={{ color: '#fca5a5' }}>PUTS {putPct.toFixed(0)}%</span>
            </div>
            <div style={{ height: 6, borderRadius: 3, overflow: 'hidden', background: 'rgba(30,41,59,0.8)', display: 'flex' }}>
              <div style={{ width: `${callPct}%`, background: 'linear-gradient(90deg,#059669,#34d399)', transition: 'width 0.5s' }} />
              <div style={{ width: `${putPct}%`,  background: 'linear-gradient(90deg,#f87171,#dc2626)', transition: 'width 0.5s' }} />
            </div>
          </div>

          {/* Premium totals */}
          {callPrem != null && (
            <div style={{ display: 'flex', gap: 6, marginBottom: 10 }}>
              <div style={{ flex: 1, padding: '4px 8px', background: 'rgba(5,150,105,0.07)', borderRadius: 5, border: '1px solid rgba(52,211,153,0.15)' }}>
                <div style={{ color: '#475569', fontSize: '0.58rem', fontWeight: 700 }}>CALL PREM</div>
                <div style={{ color: '#6ee7b7', fontSize: '0.78rem', fontWeight: 800, fontFamily: MONO }}>${callPrem.toFixed(0)}</div>
              </div>
              <div style={{ flex: 1, padding: '4px 8px', background: 'rgba(220,38,38,0.07)', borderRadius: 5, border: '1px solid rgba(248,113,113,0.15)' }}>
                <div style={{ color: '#475569', fontSize: '0.58rem', fontWeight: 700 }}>PUT PREM</div>
                <div style={{ color: '#fca5a5', fontSize: '0.78rem', fontWeight: 800, fontFamily: MONO }}>${putPrem!.toFixed(0)}</div>
              </div>
            </div>
          )}

          <div style={{ borderTop: '1px solid rgba(30,41,59,0.5)', paddingTop: 8, marginBottom: 8 }}>
            <div style={{ color: '#cbd5e1', fontSize: '0.75rem', fontWeight: 700, marginBottom: 2 }}>{t.h}</div>
            <div style={{ color: '#64748b', fontSize: '0.7rem', lineHeight: 1.45 }}>{t.b}</div>
          </div>
          <SignalBadge level={signal} fullWidth />
        </>
      )}
    </div>
  )
}

function GexCard({ data }: { data: Phase2Response | null | undefined }) {
  const gex    = data?.gex_profile
  const signal: SignalLevel = (gex?.signal as SignalLevel) ?? 'NEUTRAL'
  const s      = SIGNAL_STYLE[signal]
  const warming = !gex || gex.status !== 'ok' || gex.net_gex == null

  const TEXT: Record<string, { h: string; b: string }> = {
    BULL:    { h: 'Long Gamma Regime',   b: 'Dealers are long gamma. Market tends to mean-revert — sells rallies, bids dips.' },
    BEAR:    { h: 'Short Gamma Regime',  b: 'Dealers are short gamma. Moves tend to accelerate — trending conditions.' },
    NEUTRAL: { h: 'Balanced Gamma',      b: 'Gamma exposure roughly balanced between calls and puts.' },
  }
  const t = TEXT[signal] ?? TEXT['NEUTRAL']

  // Mini bar chart — top 5 call strikes by GEX
  const topCalls = (gex?.call_profile ?? []).slice(0, 5)
  const topPuts  = (gex?.put_profile  ?? []).slice(0, 5)
  const maxGex   = Math.max(...topCalls.map(x => x.gex), ...topPuts.map(x => x.gex), 0.001)

  return (
    <div style={{ ...PANEL, position: 'relative' }}>
      <GoldEdge />
      <div style={{ color: '#7a8ba8', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 10 }}>Gamma Exposure</div>

      {warming ? (
        <div style={{ color: '#334155', fontSize: '0.75rem', fontFamily: MONO, textAlign: 'center', paddingTop: 12 }}>Warming up…</div>
      ) : (
        <>
          {/* Net GEX hero */}
          <div style={{ textAlign: 'center', marginBottom: 10 }}>
            <div style={{ fontSize: '1.6rem', fontWeight: 900, fontFamily: MONO, color: s.text, lineHeight: 1 }}>
              {gex!.net_gex! >= 0 ? '+' : ''}{gex!.net_gex!.toFixed(3)}
            </div>
            <div style={{ fontSize: '0.6rem', color: '#475569', fontFamily: MONO, marginTop: 1 }}>net GEX (call − put)</div>
          </div>

          {/* Gamma walls */}
          {(gex!.gex_wall_call || gex!.gex_wall_put) && (
            <div style={{ display: 'flex', gap: 5, marginBottom: 9 }}>
              {gex!.gex_wall_call && (
                <div style={{ flex: 1, padding: '3px 7px', background: 'rgba(5,150,105,0.07)', borderRadius: 4, border: '1px solid rgba(52,211,153,0.15)' }}>
                  <div style={{ color: '#475569', fontSize: '0.58rem', fontWeight: 700 }}>CALL WALL</div>
                  <div style={{ color: '#6ee7b7', fontSize: '0.8rem', fontWeight: 800, fontFamily: MONO }}>{gex!.gex_wall_call}</div>
                </div>
              )}
              {gex!.gex_wall_put && (
                <div style={{ flex: 1, padding: '3px 7px', background: 'rgba(220,38,38,0.07)', borderRadius: 4, border: '1px solid rgba(248,113,113,0.15)' }}>
                  <div style={{ color: '#475569', fontSize: '0.58rem', fontWeight: 700 }}>PUT WALL</div>
                  <div style={{ color: '#fca5a5', fontSize: '0.8rem', fontWeight: 800, fontFamily: MONO }}>{gex!.gex_wall_put}</div>
                </div>
              )}
            </div>
          )}

          {/* Mini GEX bar chart */}
          {topCalls.length > 0 && (
            <div style={{ marginBottom: 8 }}>
              <div style={{ fontSize: '0.58rem', color: '#334155', fontFamily: MONO, marginBottom: 3 }}>TOP CALL STRIKES BY GEX</div>
              {topCalls.map(({ strike, gex: g }) => (
                <div key={strike} style={{ display: 'flex', alignItems: 'center', gap: 5, marginBottom: 2 }}>
                  <span style={{ fontSize: '0.6rem', color: '#475569', fontFamily: MONO, width: 46, textAlign: 'right', flexShrink: 0 }}>{strike}</span>
                  <div style={{ flex: 1, height: 4, background: 'rgba(30,41,59,0.6)', borderRadius: 2 }}>
                    <div style={{ height: '100%', width: `${(g / maxGex) * 100}%`, background: '#059669', borderRadius: 2, transition: 'width 0.4s' }} />
                  </div>
                </div>
              ))}
            </div>
          )}

          <div style={{ borderTop: '1px solid rgba(30,41,59,0.5)', paddingTop: 7, marginBottom: 7 }}>
            <div style={{ color: '#cbd5e1', fontSize: '0.72rem', fontWeight: 700, marginBottom: 2 }}>{t.h}</div>
            <div style={{ color: '#64748b', fontSize: '0.68rem', lineHeight: 1.4 }}>{t.b}</div>
          </div>
          <SignalBadge level={signal} fullWidth />
        </>
      )}
    </div>
  )
}

function StrikeZonesCard({ data }: { data: Phase2Response | null | undefined }) {
  const zones    = data?.strike_zones
  const warming  = !zones || zones.status !== 'ok'
  const underlying = data?.underlying ?? null

  // Signal: if we're close to a resistance zone → BEAR, close to support → BULL
  const signal: SignalLevel = useMemo(() => {
    if (!zones || !underlying) return 'NEUTRAL'
    const res = zones.resistance_zones[0]?.strike
    const sup = zones.support_zones[0]?.strike
    if (!res || !sup) return 'NEUTRAL'
    const distRes = Math.abs(underlying - res) / underlying
    const distSup = Math.abs(underlying - sup) / underlying
    if (distRes < 0.005) return 'BEAR'   // within 0.5% of resistance
    if (distSup < 0.005) return 'BULL'   // within 0.5% of support
    if (distRes < distSup) return 'BEAR' // closer to resistance
    return 'BULL'
  }, [zones, underlying])
  const s = SIGNAL_STYLE[signal]

  return (
    <div style={{ ...PANEL, position: 'relative' }}>
      <GoldEdge />
      <div style={{ color: '#7a8ba8', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 10 }}>Strike Zones</div>

      {warming ? (
        <div style={{ color: '#334155', fontSize: '0.75rem', fontFamily: MONO, textAlign: 'center', paddingTop: 12 }}>Warming up…</div>
      ) : (
        <>
          {/* Max pain + ATM gamma */}
          <div style={{ display: 'flex', gap: 5, marginBottom: 10 }}>
            {zones!.max_pain_approx && (
              <div style={{ flex: 1, padding: '3px 7px', background: 'rgba(201,168,76,0.06)', borderRadius: 4, border: '1px solid rgba(201,168,76,0.2)' }}>
                <div style={{ color: '#64748b', fontSize: '0.58rem', fontWeight: 700 }}>MAX PAIN</div>
                <div style={{ color: '#c9a84c', fontSize: '0.88rem', fontWeight: 900, fontFamily: MONO }}>{zones!.max_pain_approx}</div>
              </div>
            )}
            {zones!.atm_gamma != null && (
              <div style={{ flex: 1, padding: '3px 7px', background: 'rgba(125,211,252,0.05)', borderRadius: 4, border: '1px solid rgba(125,211,252,0.15)' }}>
                <div style={{ color: '#64748b', fontSize: '0.58rem', fontWeight: 700 }}>ATM Γ</div>
                <div style={{ color: '#7dd3fc', fontSize: '0.88rem', fontWeight: 900, fontFamily: MONO }}>{zones!.atm_gamma!.toFixed(4)}</div>
              </div>
            )}
          </div>

          {/* Resistance zones */}
          {zones!.resistance_zones.length > 0 && (
            <div style={{ marginBottom: 8 }}>
              <div style={{ fontSize: '0.58rem', color: '#334155', fontFamily: MONO, marginBottom: 4 }}>▲ RESISTANCE (call gamma walls)</div>
              {zones!.resistance_zones.map((z, i) => (
                <div key={z.strike} style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '2px 6px', marginBottom: 2, borderRadius: 3, background: i === 0 ? 'rgba(239,68,68,0.08)' : 'rgba(239,68,68,0.04)', border: `1px solid ${i === 0 ? 'rgba(248,113,113,0.25)' : 'rgba(239,68,68,0.1)'}` }}>
                  <span style={{ fontSize: '0.72rem', fontWeight: 800, fontFamily: MONO, color: i === 0 ? '#fca5a5' : '#ef4444' }}>{z.strike}</span>
                  <span style={{ fontSize: '0.6rem', color: '#475569', fontFamily: MONO }}>Γ {z.gamma.toFixed(4)}</span>
                </div>
              ))}
            </div>
          )}

          {/* Support zones */}
          {zones!.support_zones.length > 0 && (
            <div style={{ marginBottom: 8 }}>
              <div style={{ fontSize: '0.58rem', color: '#334155', fontFamily: MONO, marginBottom: 4 }}>▼ SUPPORT (put gamma walls)</div>
              {zones!.support_zones.map((z, i) => (
                <div key={z.strike} style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '2px 6px', marginBottom: 2, borderRadius: 3, background: i === 0 ? 'rgba(34,197,94,0.08)' : 'rgba(34,197,94,0.04)', border: `1px solid ${i === 0 ? 'rgba(74,222,128,0.25)' : 'rgba(34,197,94,0.1)'}` }}>
                  <span style={{ fontSize: '0.72rem', fontWeight: 800, fontFamily: MONO, color: i === 0 ? '#86efac' : '#22c55e' }}>{z.strike}</span>
                  <span style={{ fontSize: '0.6rem', color: '#475569', fontFamily: MONO }}>Γ {z.gamma.toFixed(4)}</span>
                </div>
              ))}
            </div>
          )}

          {underlying && (
            <div style={{ textAlign: 'center', fontSize: '0.65rem', color: s.text, fontFamily: MONO, fontWeight: 700, marginBottom: 6 }}>
              spot {underlying.toFixed(underlying > 1000 ? 0 : 2)}
            </div>
          )}
          <SignalBadge level={signal} fullWidth />
        </>
      )}
    </div>
  )
}

// ── Phase 2 placeholder card (fallback for future cards) ─────────────────────

function PlaceholderCard({ name, why }: { name: string; why: string }) {
  return (
    <div style={{
      ...PANEL, position: 'relative',
      opacity: 0.38, pointerEvents: 'none', userSelect: 'none',
    }}>
      <GoldEdge />
      <div style={{ color: '#7a8ba8', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 16 }}>{name}</div>
      <div style={{ textAlign: 'center', padding: '12px 0' }}>
        <div style={{ fontSize: 20, marginBottom: 8 }}>🔒</div>
        <div style={{ color: '#334155', fontSize: '0.72rem', fontWeight: 800, marginBottom: 4 }}>Phase 2</div>
        <div style={{ color: '#1e293b', fontSize: '0.68rem', lineHeight: 1.5 }}>{why}</div>
      </div>
    </div>
  )
}

// ── Master Signal Strip ───────────────────────────────────────────────────────

function MasterSignalStrip({
  signals, symbol, readiness,
}: {
  signals: SignalLevel[]
  symbol: string
  readiness: OptionReadinessResponse | null | undefined
}) {
  const master = masterSignal(signals)
  const s = SIGNAL_STYLE[master.level]
  // pctReady: use VOG-ready % (strikes with ≥vog_min_bars) — the trading gate.
  // The old pct_ready used strikes_ready (≥2000 bars) which always showed 0%
  // for 0-1DTE contracts that physically can't have 2000 bars. That was wrong.
  const { strikes_vog_ready: _vogR = 0, strikes_total: _vogT = 0 } = readiness ?? {}
  const pctReady = _vogT > 0 ? (_vogR / _vogT) * 100 : (readiness?.pct_ready ?? null)
  const today = new Date().toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric' })

  const EXPLAIN: Record<string, string> = {
    BULL:       'Low vol + balanced expected move',
    STRONG_BULL:'All signals align bullish',
    BEAR:       'Elevated vol or stretched upside',
    STRONG_BEAR:'All signals align bearish',
    NEUTRAL:    'Mixed or balanced signals',
    VOLATILE:   'Gamma regime unstable',
    EXTREME:    'Abnormal conditions — reduce size',
  }

  return (
    <div style={{
      position: 'relative', margin: '6px 18px 10px',
      background: PANEL_GOLD.background,
      border: `1px solid ${s.border}`,
      borderRadius: 12, padding: '12px 22px',
      boxShadow: `0 0 24px ${s.bg}`,
      display: 'flex', alignItems: 'center', gap: 20,
    }}>
      <div style={{ position: 'absolute', top: 0, left: '5%', right: '5%', height: 1, background: `linear-gradient(90deg, transparent, ${s.border}, transparent)` }} />

      {/* Left: symbol + date */}
      <div style={{ flexShrink: 0 }}>
        <div style={{ color: '#475569', fontSize: '0.6rem', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase', marginBottom: 3 }}>Today's Signal</div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <span style={{ padding: '2px 8px', borderRadius: 5, fontSize: 10, fontWeight: 900, background: 'rgba(125,211,252,0.1)', border: '1px solid rgba(125,211,252,0.2)', color: '#7dd3fc', fontFamily: MONO }}>
            {symbol}
          </span>
          <span style={{ color: '#334155', fontSize: '0.65rem' }}>· {today}</span>
        </div>
      </div>

      {/* Center: verdict */}
      <div style={{ flex: 1, textAlign: 'center' }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 10 }}>
          <span style={{ fontSize: 22 }}>{s.icon}</span>
          <span style={{ fontSize: 20, fontWeight: 900, color: s.text, letterSpacing: '-0.3px', fontFamily: MONO }}>
            {master.level.replace('_', ' ')}
          </span>
        </div>
        <div style={{ color: '#475569', fontSize: '0.72rem', marginTop: 3 }}>{EXPLAIN[master.level] ?? ''}</div>
        {pctReady !== null && pctReady < 50 && (
          <div style={{ color: '#fbbf24', fontSize: '0.65rem', marginTop: 3, fontWeight: 600 }}>
            ⚠ Limited data ({pctReady.toFixed(0)}% loaded) — signals improve as backfill completes
          </div>
        )}
      </div>

      {/* Right: count + quality */}
      <div style={{ flexShrink: 0, textAlign: 'right' }}>
        <div style={{ color: '#334155', fontSize: '0.6rem', fontWeight: 700, marginBottom: 4 }}>
          Based on {signals.length} of 5 indicators
        </div>
        {pctReady !== null && (
          <>
            <div style={{ fontSize: '0.6rem', color: '#334155', fontFamily: MONO, textAlign: 'right', marginBottom: 2 }}>DATA {pctReady.toFixed(0)}%</div>
            <div style={{ height: 3, width: 90, background: 'rgba(30,41,59,0.8)', borderRadius: 2, overflow: 'hidden', marginLeft: 'auto' }}>
              <div style={{
                height: '100%', width: `${Math.min(pctReady, 100)}%`,
                background: pctReady >= 80 ? '#4ade80' : pctReady >= 50 ? '#fbbf24' : '#f87171',
                borderRadius: 2, transition: 'width 0.6s',
              }} />
            </div>
          </>
        )}
      </div>
    </div>
  )
}

// ── Aggregate Moxy Side (EXACT match to per-strike MoxyPanel) ─────────────────

const VMI_MIN_WARM = 200  // matches VeeraMoxyComputer.MIN_WARM_BARS

function AggregateMoxySide({ side, agg }: { side: 'call' | 'put'; agg: AggMoxySide | null | undefined }) {
  const [hIdx, setHIdx] = useState<number | null>(null)
  const isCall    = side === 'call'
  const sideColor = isCall ? '#6ee7b7' : '#fca5a5'

  // SVG dimensions — EXACT same as MoxyPanel in OptionChartModal
  const W = 1380; const H = 240
  const PAD_T = 18; const PAD_B = 10; const PAD_L = 4; const PAD_R = 52
  const chartW = W - PAD_L - PAD_R
  const chartH = H - PAD_T - PAD_B

  // Show ALL bars (warm + cold) — faded cold bars give the chart visual weight and
  // context. Filtering to warm-only produces sparse spikes when coverage is low
  // (Sunday night, early session). This matches MoxyPanel which also shows all bars
  // but fades cold ones at 20% opacity.
  const display = useMemo(() => {
    if (!agg?.bars || agg.bars.length === 0) return []
    // Show last 300 bars max — same data window as option chart modal (today + recent)
    return agg.bars.slice(-300)
  }, [agg?.bars])

  const n = display.length

  // Y scale — use warm bars for scale accuracy, fall back to all if too few warm
  const warmForScale = display.filter(b => b.warm)
  const scaleSource = warmForScale.length >= 5 ? warmForScale : display
  const scaleVals = scaleSource.flatMap(b => [b.mom, b.sig, b.hist]).filter(isFinite)
  const absMax = scaleVals.length > 0 ? Math.max(Math.max(...scaleVals.map(Math.abs)) * 1.1, 0.01) : 0.01
  const dataRange = absMax * 2

  const slotW = n > 0 ? chartW / n : 10
  const toX = (i: number) => PAD_L + (i + 0.5) * slotW
  const toY = (v: number) => PAD_T + chartH / 2 - (v / (dataRange / 2)) * (chartH / 2)
  const zeroY = toY(0)

  const ti = hIdx != null ? Math.max(0, Math.min(n - 1, hIdx)) : null
  const hp = ti != null ? display[ti] : null

  const lastWarm = n > 0 ? ([...display].reverse().find(b => b.warm) ?? display[n - 1]) : null
  const signal   = agg?.signal ?? 'NEUTRAL'

  const MOXY_TEXT: Record<string, { body: string; action: string }> = {
    BULL:    { body: isCall ? 'Call options gaining momentum across trading strikes.'  : 'Put buying accelerating across strikes.',
               action: isCall ? '→ Aligns with CALL entries. Consider 30-delta calls.' : '→ Watch for PUT entry signals — market fears building.' },
    NEUTRAL: { body: isCall ? 'Call side momentum flat — no clear directional pressure.' : 'Put side momentum flat — balanced activity.',
               action: isCall ? '→ No momentum edge on calls. Wait for momentum to establish.' : '→ No directional pressure from puts. Neutral.' },
    BEAR:    { body: isCall ? 'Call momentum fading — selling pressure building on calls.' : 'Put momentum fading — put selling pressure increasing.',
               action: isCall ? '→ Avoid new call entries until momentum recovers.' : '→ Put protection demand fading. Bearish pressure easing.' },
  }
  const mt = MOXY_TEXT[signal] ?? MOXY_TEXT['NEUTRAL']

  // Side label row — displayed above the chart panel (outside the SVG container)
  const sideLabel = (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8, paddingBottom: 4 }}>
      <span style={{ fontSize: 9, fontWeight: 800, color: sideColor, letterSpacing: '1.5px', textTransform: 'uppercase', fontFamily: MONO }}>
        {isCall ? '▲ CALLS' : '▼ PUTS'} Δ10–70
      </span>
      <span style={{ fontSize: 7, color: '#475569', fontFamily: MONO }}>
        {agg
          ? `${agg.strikes_warm}/${agg.strikes_counted} warm · ${agg.coverage_pct.toFixed(0)}%`
          : '—'}
      </span>
    </div>
  )

  return (
    <div style={{ display: 'flex', flexDirection: 'column' }}>
      {sideLabel}

      {/* Chart panel — no background, no border, exactly like MoxyPanel container */}
      <div
        style={{ position: 'relative', width: '100%', height: H }}
        onMouseLeave={() => setHIdx(null)}
        onMouseMove={e => {
          if (n === 0) return
          const r = e.currentTarget.getBoundingClientRect()
          setHIdx(Math.max(0, Math.min(n - 1,
            Math.floor(((e.clientX - r.left - PAD_L) / Math.max(r.width - PAD_L - PAD_R, 1)) * n)
          )))
        }}
      >
        {n < 3 ? (
          <div style={{ height: H, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: 8 }}>
            <span style={{ color: '#fbbf24', fontSize: 14 }}>⏳</span>
            <span style={{ fontSize: 10, color: '#334155', fontFamily: MONO, fontWeight: 700 }}>
              {agg && agg.coverage_pct < 20
                ? `${agg.strikes_warm} warm strikes (need ≥${VMI_MIN_WARM} bars each)`
                : `Warming up — ${VMI_MIN_WARM} bars required per strike`}
            </span>
            {(agg as any)?.debug && (
              <span style={{ fontSize: 8, color: '#334155', fontFamily: MONO, maxWidth: 600, textAlign: 'center' }}>{(agg as any).debug}</span>
            )}
            {agg?.strikes_counted != null && agg.strikes_counted > 0 && (
              <span style={{ fontSize: 8, color: '#1e293b', fontFamily: MONO }}>
                {agg.strikes_counted} strikes qualified · bars seed from DXFeed or build from live ticks
              </span>
            )}
          </div>
        ) : (
          <>
            {/* State badges — absolute overlay, same position as MoxyPanel */}
            {lastWarm && (
              <div style={{
                position: 'absolute', top: 3, left: 6, zIndex: 10,
                display: 'flex', gap: 4, alignItems: 'center',
              }}>
                {([
                  { label: lastWarm.mom_bull  ? 'MOM: BULL'   : 'MOM: BEAR',
                    on: lastWarm.mom_bull,
                    onColor: '#86efac', offColor: '#fca5a5',
                    onBg: 'rgba(34,197,94,0.18)',  offBg: 'rgba(239,68,68,0.18)',
                    onBd: 'rgba(34,197,94,0.4)',   offBd: 'rgba(239,68,68,0.4)' },
                  { label: lastWarm.accel_up  ? 'ACCEL: UP'   : 'ACCEL: DOWN',
                    on: lastWarm.accel_up,
                    onColor: '#6ee7b7', offColor: '#fca5a5',
                    onBg: 'rgba(34,197,94,0.12)',  offBg: 'rgba(239,68,68,0.12)',
                    onBd: 'rgba(34,197,94,0.3)',   offBd: 'rgba(239,68,68,0.3)' },
                  { label: lastWarm.above_zero ? 'ZERO: ABOVE' : 'ZERO: BELOW',
                    on: lastWarm.above_zero,
                    onColor: '#4ade80', offColor: '#94a3b8',
                    onBg: 'rgba(74,222,128,0.12)',   offBg: 'rgba(100,116,139,0.12)',
                    onBd: 'rgba(74,222,128,0.3)',    offBd: 'rgba(100,116,139,0.25)' },
                ] as Array<{ label: string; on: boolean; onColor: string; offColor: string; onBg: string; offBg: string; onBd: string; offBd: string }>).map(b => (
                  <span key={b.label} style={{
                    fontSize: 7, fontFamily: MONO, fontWeight: 800, padding: '1px 4px', borderRadius: 2,
                    background: b.on ? b.onBg  : b.offBg,
                    color:      b.on ? b.onColor : b.offColor,
                    border: `1px solid ${b.on ? b.onBd : b.offBd}`,
                  }}>{b.label}</span>
                ))}
                {lastWarm.warm && (
                  <span style={{ fontSize: 7, fontFamily: MONO, color: '#94a3b8', marginLeft: 4 }}>
                    <span style={{ color: '#22d3ee' }}>{lastWarm.mom.toFixed(5)}</span>
                    {' '}<span style={{ color: '#facc15' }}>{lastWarm.sig.toFixed(5)}</span>
                    {' '}<span style={{ color: '#64748b' }}>{lastWarm.hist.toFixed(5)}</span>
                  </span>
                )}
              </div>
            )}

            <svg viewBox={`0 0 ${W} ${H}`} style={{ width: '100%', height: '100%' }} preserveAspectRatio="none">
              {/* Zero line */}
              <line x1={PAD_L} y1={zeroY} x2={W - PAD_R} y2={zeroY} stroke="rgba(148,163,184,0.25)" strokeWidth="0.8" />

              {/* Hover column */}
              {ti != null && (
                <rect x={toX(ti) - slotW / 2} y={PAD_T} width={slotW} height={chartH} fill="rgba(255,255,255,0.03)" />
              )}

              {/* Histogram bars — 4-color via shared moxyHistColorFromLabel */}
              {display.map((p, i) => {
                if (!isFinite(p.hist)) return null
                const cx = toX(i)
                const bw = Math.max(1, slotW * 0.72)
                const y0 = zeroY; const y1 = toY(p.hist)
                return (
                  <rect key={i}
                    x={cx - bw / 2} y={Math.min(y0, y1)} width={bw} height={Math.max(1, Math.abs(y1 - y0))}
                    fill={moxyHistColorFromLabel(p.hist_color)} opacity={p.warm ? 0.75 : 0.2}
                  />
                )
              })}

              {/* Momentum line — cyan, warm bars only */}
              <polyline
                points={display.map((p, i) => p.warm && isFinite(p.mom)
                  ? `${toX(i).toFixed(1)},${toY(p.mom).toFixed(1)}` : null)
                  .filter((pt): pt is string => pt !== null).join(' ')}
                fill="none" stroke="#22d3ee" strokeWidth="1.5"
                strokeLinejoin="round" strokeLinecap="round" opacity="0.95"
              />

              {/* Signal line — yellow, warm bars only */}
              <polyline
                points={display.map((p, i) => p.warm && isFinite(p.sig)
                  ? `${toX(i).toFixed(1)},${toY(p.sig).toFixed(1)}` : null)
                  .filter((pt): pt is string => pt !== null).join(' ')}
                fill="none" stroke="#facc15" strokeWidth="1.2"
                strokeLinejoin="round" strokeLinecap="round" opacity="0.95"
              />

              {/* Y-axis labels */}
              {[0.25, 0.5, 0.75].map((frac, k) => {
                const v = absMax * (1 - frac * 2)
                return (
                  <text key={k} x={W - PAD_R + 4} y={toY(v) + 3} textAnchor="start" fontSize={7} fill="#334155" fontFamily={MONO}>
                    {v.toFixed(3)}
                  </text>
                )
              })}
            </svg>

            {/* Hover tooltip — exact match to MoxyPanel */}
            {hp != null && ti != null && hp.warm && (
              <div style={{
                position: 'absolute', bottom: 4,
                ...(ti > n * 0.55 ? { left: 6 } : { right: PAD_R + 4 }),
                background: 'rgba(8,12,22,0.96)', border: '1px solid rgba(148,163,184,0.2)',
                borderRadius: 3, padding: '2px 6px', pointerEvents: 'none', zIndex: 20,
                fontSize: 8, fontFamily: MONO, color: '#94a3b8', display: 'flex', gap: 6,
              }}>
                <span><span style={{ color: '#22d3ee' }}>M</span> {hp.mom.toFixed(5)}</span>
                <span><span style={{ color: '#facc15' }}>S</span> {hp.sig.toFixed(5)}</span>
                <span><span style={{ color: '#94a3b8' }}>H</span> {hp.hist.toFixed(5)}</span>
              </div>
            )}
          </>
        )}
      </div>

      {/* Signal badge + text — below the chart */}
      <div style={{ borderTop: '1px solid rgba(30,41,59,0.5)', paddingTop: 8, marginTop: 4, display: 'flex', gap: 12, alignItems: 'flex-start' }}>
        <div style={{ flexShrink: 0, minWidth: 140 }}>
          <SignalBadge level={signal as SignalLevel} />
        </div>
        <div>
          <div style={{ fontSize: '0.72rem', color: '#64748b', lineHeight: 1.5 }}>{mt.body}</div>
          <div style={{ fontSize: '0.72rem', color: '#7dd3fc', fontWeight: 600, marginTop: 2 }}>{mt.action}</div>
        </div>
      </div>
    </div>
  )
}

// ── Option Data Quality Panel ─────────────────────────────────────────────────

function OptionDataQualityPanel({ readiness }: { readiness: OptionReadinessResponse | null | undefined }) {
  if (!readiness) {
    return (
      <div style={{ margin: '0 18px 16px', ...PANEL, textAlign: 'center', color: '#334155', fontSize: '0.75rem', fontFamily: MONO }}>
        Data cache initializing — option quality data unavailable
      </div>
    )
  }
  const {
    pct_ready = 0, strikes_total = 0, strikes_ready = 0,
    strikes_warming = 0, strikes_empty = 0,
    vog_min_bars = 200, moxy_warm_bars = 200, full_history_bars = 1500,
    strikes_vog_ready = 0, strikes_moxy_warm = 0,
    eta_minutes = null, data_source = 'unknown', backfill_running = false,
    backfill_breaker = {} as Record<string, {consecutive_no_data: number, open_for_s: number}>,
  } = readiness

  // ── THE PRIMARY METRIC IS VOG-READY, NOT FULL-HISTORY ──
  // FULL (≥2000 bars) was the gauge metric — but 0-1 DTE options physically can't
  // reach 2000 bars and they drag the gauge to 52% even when all VOG-tradeable
  // strikes are ready. The gauge now shows VOG-ready % (≥200 bars) which is what
  // actually controls whether the engine can trade on a signal.
  const vogPct = strikes_total > 0 ? strikes_vog_ready / strikes_total : 0
  const vogPctDisplay = Math.round(vogPct * 100)

  const RADIUS = 38; const STROKE = 7
  const circ   = 2 * Math.PI * RADIUS
  // Gauge tracks VOG-ready %, not FULL %
  const offset = circ - (Math.min(vogPctDisplay, 100) / 100) * circ
  const gaugeC = vogPctDisplay >= 80 ? '#4ade80' : vogPctDisplay >= 60 ? '#fbbf24' : '#f87171'

  const vogStatus = vogPct >= 0.8
    ? { label: 'SYSTEM CAN TRADE', color: '#4ade80', bg: 'rgba(34,197,94,0.1)', bd: 'rgba(34,197,94,0.3)' }
    : vogPct >= 0.6
    ? { label: 'PARTIALLY READY',  color: '#fbbf24', bg: 'rgba(251,191,36,0.1)', bd: 'rgba(251,191,36,0.3)' }
    : { label: 'WARMING — NOT READY', color: '#f87171', bg: 'rgba(239,68,68,0.1)', bd: 'rgba(239,68,68,0.3)' }

  // ── FULL-HISTORY is secondary context (nice to have, not a trading gate) ──
  const fullPct = strikes_total > 0 ? Math.round(strikes_ready / strikes_total * 100) : 0

  const summary = vogPct >= 1.0
    ? `All ${strikes_total} strikes VOG-ready. Full history: ${strikes_ready}/${strikes_total}.`
    : vogPct >= 0.8
    ? `${strikes_vog_ready}/${strikes_total} strikes VOG-ready (≥${vog_min_bars} bars). ${strikes_total - strikes_vog_ready} still warming.${eta_minutes ? ` Full history ETA ~${eta_minutes}m.` : ''}`
    : vogPct >= 0.5
    ? `Option bars partially loaded. ${strikes_vog_ready}/${strikes_total} strikes VOG-ready. Signals may be limited.`
    : data_source === 'dxfeed'
    ? `DXFeed mode — bars accumulate from live ticks.`
    : `Option data warming.${eta_minutes ? ` ETA ~${eta_minutes} min.` : ''}`

  return (
    <div style={{ margin: '0 18px 16px', position: 'relative', ...PANEL }}>
      <GoldEdge />
      <SectionHeader
        title="Option Data Quality"
        right={<span style={{ color: '#334155', fontSize: '0.65rem', fontFamily: MONO, textTransform: 'capitalize' }}>{data_source}</span>}
      />

      <div style={{ display: 'flex', gap: 16, alignItems: 'flex-start' }}>

        {/* ── DOMINANT NUMBER — one glance, relief or not ────────────────── */}
        <div style={{ flexShrink: 0, display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 3 }}>
          {/* Big ring — VOG-ready % is the primary truth */}
          <svg width={2 * RADIUS + STROKE * 2 + 4} height={2 * RADIUS + STROKE * 2 + 4} style={{ overflow: 'visible' }}>
            <circle cx={RADIUS + STROKE + 2} cy={RADIUS + STROKE + 2} r={RADIUS} fill="none" stroke="rgba(30,41,59,0.8)" strokeWidth={STROKE} />
            <circle cx={RADIUS + STROKE + 2} cy={RADIUS + STROKE + 2} r={RADIUS} fill="none"
              stroke={gaugeC} strokeWidth={STROKE} strokeDasharray={circ} strokeDashoffset={offset}
              strokeLinecap="round"
              transform={`rotate(-90 ${RADIUS + STROKE + 2} ${RADIUS + STROKE + 2})`}
              style={{ transition: 'stroke-dashoffset 0.8s cubic-bezier(0.4,0,0.2,1)', filter: `drop-shadow(0 0 6px ${gaugeC}80)` }}
            />
            {/* Primary % — big and unmissable */}
            <text x={RADIUS + STROKE + 2} y={RADIUS + STROKE + 4} textAnchor="middle" fill={gaugeC} fontFamily={MONO} fontWeight="900" fontSize="16">{vogPctDisplay}%</text>
            <text x={RADIUS + STROKE + 2} y={RADIUS + STROKE + 14} textAnchor="middle" fill={vogPctDisplay >= 80 ? '#4ade8088' : '#fbbf2488'} fontFamily={MONO} fontWeight="800" fontSize="6">
              {vogPctDisplay >= 80 ? '● READY' : '● WARMING'}
            </text>
          </svg>
          {/* Sub-label: fraction */}
          <div style={{ fontSize: '0.65rem', color: gaugeC, fontFamily: MONO, fontWeight: 800, textAlign: 'center' }}>
            {strikes_vog_ready}/{strikes_total}
          </div>
          <div style={{ fontSize: '0.58rem', color: '#334155', fontFamily: MONO, textAlign: 'center' }}>
            VOG-ready strikes
          </div>
        </div>

        {/* ── THREE CONSUMER ROWS ───────────────────────────────────────── */}
        <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 5, justifyContent: 'center', paddingTop: 2 }}>

          {/* Consumer 1 — VOG Gate (hardest — blocks trades) */}
          {(() => {
            const pct = strikes_total > 0 ? Math.round(strikes_vog_ready / strikes_total * 100) : 0
            const ready = pct >= 80
            const c = ready ? '#4ade80' : '#fbbf24'
            return (
              <div style={{ background: ready ? 'rgba(34,197,94,0.05)' : 'rgba(251,191,36,0.05)', border: `1px solid ${ready ? 'rgba(34,197,94,0.18)' : 'rgba(251,191,36,0.18)'}`, borderRadius: 6, padding: '5px 8px' }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 3 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                    <span style={{ fontSize: 7, width: 7, height: 7, borderRadius: '50%', background: c, display: 'inline-block', flexShrink: 0 }} />
                    <span style={{ fontSize: '0.7rem', color: c, fontFamily: MONO, fontWeight: 800, letterSpacing: '0.3px' }}>VOG Gate</span>
                    <span style={{ fontSize: '0.58rem', color: '#334155', fontFamily: MONO }}>≥{vog_min_bars} bars</span>
                  </div>
                  <span style={{ fontSize: '0.8rem', color: c, fontFamily: MONO, fontWeight: 900 }}>{strikes_vog_ready}/{strikes_total}</span>
                </div>
                <div style={{ height: 3, background: 'rgba(30,41,59,0.8)', borderRadius: 2, overflow: 'hidden' }}>
                  <div style={{ height: '100%', width: `${pct}%`, background: c, borderRadius: 2, transition: 'width 0.6s' }} />
                </div>
              </div>
            )
          })()}

          {/* Consumer 2 — OSS / Moxy (looser gate — 50 bars) */}
          {(() => {
            const pct = strikes_total > 0 ? Math.round(strikes_moxy_warm / strikes_total * 100) : 0
            const ready = pct >= 80
            const c = ready ? '#4ade80' : '#fbbf24'
            return (
              <div style={{ background: ready ? 'rgba(34,197,94,0.03)' : 'rgba(251,191,36,0.03)', border: `1px solid ${ready ? 'rgba(34,197,94,0.12)' : 'rgba(251,191,36,0.12)'}`, borderRadius: 6, padding: '5px 8px' }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 3 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                    <span style={{ fontSize: 7, width: 7, height: 7, borderRadius: '50%', background: c, display: 'inline-block', flexShrink: 0 }} />
                    <span style={{ fontSize: '0.7rem', color: c, fontFamily: MONO, fontWeight: 800 }}>OSS / Moxy</span>
                    <span style={{ fontSize: '0.58rem', color: '#334155', fontFamily: MONO }}>≥{moxy_warm_bars} bars</span>
                  </div>
                  <span style={{ fontSize: '0.8rem', color: c, fontFamily: MONO, fontWeight: 900 }}>{strikes_moxy_warm}/{strikes_total}</span>
                </div>
                <div style={{ height: 3, background: 'rgba(30,41,59,0.8)', borderRadius: 2, overflow: 'hidden' }}>
                  <div style={{ height: '100%', width: `${pct}%`, background: c, borderRadius: 2, transition: 'width 0.6s' }} />
                </div>
              </div>
            )
          })()}

          {/* Consumer 3 — Option Chart (5-day history) */}
          {(() => {
            // Use VOG-ready strikes as the chart quality proxy.
            // strikes_ready counts ≥full_history_bars (e.g. 2000) which 0-1DTE
            // contracts physically cannot reach (max ~1800-1900 bars for a 4-day
            // contract). Showing 0/82 when we have 1877 bars is misleading.
            // VOG-ready (≥200 bars) means the indicators are fully converged —
            // the chart IS accurate. Use that count for the chart quality row.
            const chartReady = strikes_vog_ready
            const pct = strikes_total > 0 ? Math.round(chartReady / strikes_total * 100) : 0
            const c = pct >= 80 ? '#4ade80' : pct >= 50 ? '#fbbf24' : '#f87171'
            return (
              <div style={{ background: pct >= 80 ? 'rgba(34,197,94,0.04)' : pct >= 50 ? 'rgba(251,191,36,0.04)' : 'rgba(248,113,113,0.04)', border: `1px solid ${pct >= 80 ? 'rgba(34,197,94,0.15)' : pct >= 50 ? 'rgba(251,191,36,0.15)' : 'rgba(248,113,113,0.15)'}`, borderRadius: 6, padding: '5px 8px' }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 3 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                    <span style={{ fontSize: 7, width: 7, height: 7, borderRadius: '50%', background: c, display: 'inline-block', flexShrink: 0 }} />
                    <span style={{ fontSize: '0.7rem', color: c, fontFamily: MONO, fontWeight: 800 }}>Option Chart</span>
                    <span style={{ fontSize: '0.58rem', color: '#334155', fontFamily: MONO }}>≥{vog_min_bars} bars · 5-day hist</span>
                  </div>
                  <span style={{ fontSize: '0.8rem', color: c, fontFamily: MONO, fontWeight: 900 }}>{chartReady}/{strikes_total}</span>
                </div>
                <div style={{ height: 3, background: 'rgba(30,41,59,0.8)', borderRadius: 2, overflow: 'hidden' }}>
                  <div style={{ height: '100%', width: `${pct}%`, background: c, borderRadius: 2, transition: 'width 0.6s' }} />
                </div>
                {eta_minutes != null && backfill_running && pct < 100 && (
                  <div style={{ fontSize: '0.58rem', color: '#475569', fontFamily: MONO, marginTop: 2 }}>
                    ⏳ ETA ~{eta_minutes}m — IBKR backfill in progress
                  </div>
                )}
              </div>
            )
          })()}

          {/* Circuit breaker alert if any symbol is paused */}
          {Object.entries(backfill_breaker).map(([sym, state]) =>
            (state as any).open_for_s > 0 ? (
              <div key={sym} style={{
                padding: '3px 8px', borderRadius: 5,
                background: 'rgba(248,113,113,0.08)', border: '1px solid rgba(248,113,113,0.25)',
                fontSize: '0.62rem', color: '#fca5a5', fontFamily: MONO, fontWeight: 700,
              }} title={`${sym} backfill paused — ${(state as any).consecutive_no_data} consecutive empty IBKR responses. Auto-resumes in ${Math.ceil((state as any).open_for_s / 60)}m.`}>
                ⚠ {sym} backfill paused {Math.ceil((state as any).open_for_s / 60)}m — strikes warming from live ticks only
              </div>
            ) : null
          )}
        </div>

        {/* ── VOG GATEWAY STATUS ────────────────────────────────────────── */}
        <div style={{ flexShrink: 0, minWidth: 195 }}>
          <div style={{ color: '#475569', fontSize: '0.6rem', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase', marginBottom: 8 }}>VOG — Option Gateway</div>
          <MetricRow label="VOG min bars"       value={`${vog_min_bars} bars`}                                  color="#4ade80" border />
          <MetricRow label="OSS / Moxy min"     value={`${moxy_warm_bars} bars`}                                color="#4ade80" border />
          <MetricRow label="Chart full hist"    value={`${full_history_bars} bars`}                                               color="#4ade80" border />
          <MetricRow label="VOG-ready strikes"  value={`${strikes_vog_ready}/${strikes_total}`} color={vogPct >= 0.8 ? '#4ade80' : '#fbbf24'} border />
          <MetricRow label="Moxy-warm strikes"  value={`${strikes_moxy_warm}/${strikes_total}`} border={false} />
          <div style={{ marginTop: 10, padding: '5px 10px', borderRadius: 6, textAlign: 'center', background: vogStatus.bg, border: `1px solid ${vogStatus.bd}`, color: vogStatus.color, fontSize: '0.7rem', fontWeight: 800, fontFamily: MONO, letterSpacing: '0.5px' }}>
            {vogStatus.label}
          </div>
        </div>

      </div>

      <div style={{ marginTop: 10, paddingTop: 8, borderTop: '1px solid rgba(30,41,59,0.4)', textAlign: 'center', fontSize: '0.72rem', color: '#334155', lineHeight: 1.5 }}>
        {summary}
        {/* After-hours notice: IBKR HMDS doesn't serve option history outside RTH */}
        {backfill_running && strikes_vog_ready < strikes_total && (
          <div style={{ marginTop: 4, fontSize: '0.65rem', color: '#475569', fontFamily: MONO }}>
            ⏰ IBKR historical bars available 9:30 AM–4 PM ET · cold strikes fill at 09:05 restart
          </div>
        )}
      </div>
    </div>
  )
}

// ── Main page ─────────────────────────────────────────────────────────────────

export function OptionsIntelligencePage() {
  const [symbol, setSymbol] = useState<string>(readCachedInstrument)

  // Sync to active trading instrument — poll every 3s and listen for localStorage changes.
  // When the operator switches to NQ on Manual Orders, setPreferredInstrument() writes
  // to localStorage('intellect_preferred_instrument') AND updates the backend.
  // We listen for both paths so the switch appears within ≤3s with no page reload.
  useEffect(() => {
    // One resolver shared with the Manual page. This used to test
    // `typeof pref === 'string'` against an object response, so the sync never
    // applied and the page stayed on whatever the browser had cached (ES).
    const sync = () => {
      void syncTradingInstrument(sym => setSymbol(prev => prev !== sym ? sym : prev))
    }

    // Immediate sync on mount
    sync()

    // Poll every 3s — catches instrument switches from any page
    const interval = setInterval(sync, 3000)

    // Also react instantly when Manual Orders writes to localStorage
    const onStorage = (e: StorageEvent) => {
      if (e.key === PREFERRED_INSTRUMENT_KEY && e.newValue) {
        setSymbol(e.newValue.toUpperCase())
      }
    }
    window.addEventListener('storage', onStorage)

    return () => {
      clearInterval(interval)
      window.removeEventListener('storage', onStorage)
    }
  }, [])

  // Single WS connection — shared by all child components via props
  const { data: snap } = useDeltaLadderWS(symbol)
  const iv             = useAtmIv(symbol, snap ?? undefined)
  const { data: intel }     = useOptionsIntelligence(symbol)
  const { data: readiness } = useOptionReadiness(symbol)
  const { data: phase2 }    = usePhase2(symbol)
  const { current: moxyData } = useAggregateMoxy(symbol)

  const health   = snap?.data_health ?? 'stale'
  const feedTone = health === 'live' ? 'live' : health === 'delayed' ? 'warn' : 'offline'
  const ageMs    = snap?.max_greeks_age_ms ?? null
  const ageLabel = ageMs == null ? '—' : ageMs < 1000 ? 'LIVE' : `${(ageMs / 1000).toFixed(1)}s`

  const ivSignal  = ivRegimeSignal(intel?.iv_rank_pct ?? null, iv.callIv ?? iv.putIv)
  const atmIvAvg  = iv.callIv != null && iv.putIv != null
    ? (iv.callIv + iv.putIv) / 2
    : iv.callIv ?? iv.putIv ?? null
  const spot      = snap?.effective_underlying ?? snap?.underlying_price ?? null
  const em        = useMemo(
    () => (atmIvAvg && spot ? computeExpectedMove(atmIvAvg, spot, snap?.chain_expiry) : null),
    [atmIvAvg, spot, snap?.chain_expiry],
  )
  const emSignal: SignalLevel = em ? expectedMoveSignal(spot!, em.low, em.high, em.pct) : 'NEUTRAL'

  // Phase 2 signals (live when phase2 data available, NEUTRAL when warming)
  const pcSignal: SignalLevel  = (phase2?.put_call_ratio?.signal as SignalLevel) ?? 'NEUTRAL'
  const gexSignal: SignalLevel = (phase2?.gex_profile?.signal    as SignalLevel) ?? 'NEUTRAL'

  const liveSignals: SignalLevel[] = [ivSignal, emSignal, pcSignal, gexSignal]

  return (
    <div style={{ color: '#edf3ff', fontFamily: "'SF Mono','Fira Code','Consolas',monospace", fontSize: 12, minHeight: '100vh', background: 'linear-gradient(180deg, #08111d 0%, #0f172a 100%)' }}>
      <AppPageHeader
        title="Options Intelligence"
        subtitle={`${symbol} · ${ageLabel}`}
      >
        <PageHeaderChip tone={feedTone}>{health.toUpperCase()}</PageHeaderChip>
        <PageHeaderChip tone={iv.stale ? 'warn' : 'live'}>Greeks {iv.stale ? 'STALE' : 'LIVE'}</PageHeaderChip>
        {snap?.chain_expiry && (
          <PageHeaderChip tone="neutral">Exp {snap.chain_expiry.slice(4, 6)}/{snap.chain_expiry.slice(6, 8)}</PageHeaderChip>
        )}
      </AppPageHeader>

      {/* ── Master Signal ─────────────────────────────────────────────── */}
      <MasterSignalStrip signals={liveSignals} symbol={symbol} readiness={readiness} />

      {/* ── Signal Cards — 5 live cards ────────────────────────────────── */}
      <div style={{ display: 'grid', gridTemplateColumns: '2fr 2fr 1fr 1fr 1fr', gap: 12, padding: '0 18px 12px' }}>
        <IvRegimeCard    symbol={symbol} snap={snap ?? null} />
        <ExpectedMoveCard symbol={symbol} snap={snap ?? null} />
        <PcRatioCard    data={phase2} />
        <GexCard        data={phase2} />
        <StrikeZonesCard data={phase2} />
      </div>

      {/* ── Veera Moxy Aggregate ──────────────────────────────────────── */}
      <div style={{ margin: '0 18px 12px', position: 'relative', ...PANEL_GOLD }}>
        <div style={{ position: 'absolute', top: 0, left: '5%', right: '5%', height: 1, background: 'linear-gradient(90deg, transparent, #c9a84c66, transparent)' }} />
        <SectionHeader
          title="Veera Moxy Aggregate"
          right={
            <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
              <span style={{ fontSize: 8, color: '#334155', fontFamily: MONO }}>Δ10–70 all strikes · today's session</span>
              <span style={{ fontSize: 8, fontFamily: MONO, color: '#22d3ee', fontWeight: 700 }}>── Momentum</span>
              <span style={{ fontSize: 8, fontFamily: MONO, color: '#facc15', fontWeight: 700 }}>── Signal</span>
            </div>
          }
        />

        {/* Debug info when no data */}
        {((moxyData?.call as any)?.debug || (moxyData?.put as any)?.debug) && (
          <div style={{ marginBottom: 10, padding: '5px 10px', borderRadius: 5, background: 'rgba(251,191,36,0.06)', border: '1px solid rgba(251,191,36,0.18)', fontSize: 8, color: '#fbbf24', fontFamily: MONO }}>
            ⚠ {(moxyData?.call as any)?.debug || (moxyData?.put as any)?.debug}
          </div>
        )}

        {/* Calls (left) + Puts (right) — side by side, both visible at once */}
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
          <AggregateMoxySide side="call" agg={moxyData?.call} />
          <AggregateMoxySide side="put"  agg={moxyData?.put}  />
        </div>

        {/* Interpretation grid */}
        <div style={{ marginTop: 12, padding: '8px 14px', background: 'rgba(255,255,255,0.018)', borderRadius: 6, border: '1px solid rgba(30,41,59,0.5)', display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '4px 20px' }}>
          {[
            { cond: 'CALLS ↑ + PUTS ↓', result: 'Bullish pressure. Call buyers dominating.', c: '#4ade80' },
            { cond: 'CALLS ↓ + PUTS ↑', result: 'Bearish pressure. Put buyers dominating.',  c: '#f87171' },
            { cond: 'BOTH ↑',           result: 'Broad option buying — uncertain direction.',  c: '#fbbf24' },
            { cond: 'BOTH ↓',           result: 'Premium compression — quiet tape.',            c: '#475569' },
          ].map(({ cond, result, c }) => (
            <div key={cond} style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
              <span style={{ fontSize: 8, color: c, fontFamily: MONO, fontWeight: 700, minWidth: 100, flexShrink: 0 }}>{cond}</span>
              <span style={{ fontSize: 8, color: '#334155' }}>{result}</span>
            </div>
          ))}
        </div>
      </div>

      {/* ── Option Data Quality ────────────────────────────────────────── */}
      <OptionDataQualityPanel readiness={readiness} />
    </div>
  )
}
