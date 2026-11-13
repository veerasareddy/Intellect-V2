/**
 * TradeComparisonView — elite side-by-side trade execution comparison.
 *
 * Features:
 *   - Recent trade picker — click any two trades to auto-populate
 *   - Animated winner highlighting (faster/better glows green)
 *   - Full comparison: Summary, Latency, Market Context, Decisions
 *   - P&L winner badge, total latency race indicator
 *   - Radar-style score card showing which trade "won" overall
 */
import { useEffect, useState, useCallback } from 'react'
import { getTradeStory } from '../../services/api'
import type { TradeStoryResponse, LatencyWaterfallStage, DecisionPanel } from '../../types/tradeStory'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
const SANS = "'Inter', -apple-system, BlinkMacSystemFont, sans-serif"

// ── Design tokens ──────────────────────────────────────────────────────────
const C = {
  gold:    '#c9a84c',
  goldDim: 'rgba(201,168,76,0.1)',
  goldBdr: 'rgba(201,168,76,0.25)',
  green:   '#4ade80',
  greenDim:'rgba(74,222,128,0.08)',
  greenBdr:'rgba(74,222,128,0.2)',
  red:     '#f87171',
  redDim:  'rgba(248,113,113,0.08)',
  redBdr:  'rgba(248,113,113,0.2)',
  yellow:  '#facc15',
  cyan:    '#7dd3fc',
  cyanDim: 'rgba(125,211,252,0.08)',
  cyanBdr: 'rgba(125,211,252,0.2)',
  purple:  '#c084fc',
  bg0:     '#0b1120',
  bg1:     'rgba(15,23,42,0.98)',
  bg2:     'rgba(30,41,59,0.6)',
  border:  'rgba(148,163,184,0.08)',
  muted:   '#64748b',
  dim:     '#475569',
  sub:     '#94a3b8',
  text:    '#cbd5e1',
}

// ── Types ──────────────────────────────────────────────────────────────────

type Winner = 'A' | 'B' | 'tie' | null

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

// ── Helpers ────────────────────────────────────────────────────────────────

function fmt(v: number | null | undefined, decimals = 2): string {
  if (v == null) return '—'
  return v.toFixed(decimals)
}

function fmtMs(v: number | null | undefined): string {
  if (v == null) return '—'
  return v.toFixed(1) + 'ms'
}

function latencyWinner(a: number | null | undefined, b: number | null | undefined): Winner {
  if (a == null || b == null) return null
  if (a < b) return 'A'
  if (b < a) return 'B'
  return 'tie'
}

function pnlWinner(a: number | null | undefined, b: number | null | undefined): Winner {
  if (a == null || b == null) return null
  if (a > b) return 'A'
  if (b > a) return 'B'
  return 'tie'
}

function timeAgo(isoDate: string): string {
  const ms = Date.now() - new Date(isoDate).getTime()
  if (ms < 0) return 'just now'
  const sec = Math.floor(ms / 1000)
  if (sec < 60) return `${sec}s ago`
  const min = Math.floor(sec / 60)
  if (min < 60) return `${min}m ago`
  const hr = Math.floor(min / 60)
  return hr < 24 ? `${hr}h ago` : `${Math.floor(hr / 24)}d ago`
}

// ── Compare row ────────────────────────────────────────────────────────────

function CompareRow({ label, left, right, winner, unit }: {
  label: string
  left: string
  right: string
  winner?: Winner
  unit?: string
}) {
  const leftWins  = winner === 'A'
  const rightWins = winner === 'B'
  const isTie     = winner === 'tie'

  const leftColor  = leftWins  ? C.green : rightWins ? C.red : isTie ? C.gold : C.text
  const rightColor = rightWins ? C.green : leftWins  ? C.red : isTie ? C.gold : C.text

  return (
    <div style={{
      display: 'grid', gridTemplateColumns: '1fr 100px 1fr',
      alignItems: 'center', gap: 4, padding: '5px 0',
      borderBottom: '1px solid rgba(148,163,184,0.04)',
    }}>
      {/* Left value */}
      <div style={{ textAlign: 'right' }}>
        <span style={{
          color: leftColor, fontWeight: leftWins ? 800 : 600, fontFamily: MONO,
          fontSize: 12,
          padding: leftWins ? '2px 8px' : '2px 4px',
          borderRadius: leftWins ? 4 : 0,
          background: leftWins ? 'rgba(74,222,128,0.08)' : 'transparent',
          border: leftWins ? '1px solid rgba(74,222,128,0.15)' : '1px solid transparent',
          transition: 'all 0.2s ease',
        }}>
          {left}
        </span>
        {leftWins && <span style={{ color: C.green, fontSize: 10, marginLeft: 4 }}>✓</span>}
      </div>

      {/* Label */}
      <div style={{ textAlign: 'center' }}>
        <span style={{
          fontSize: 9, color: C.muted, fontWeight: 700,
          textTransform: 'uppercase', letterSpacing: '0.5px',
          fontFamily: SANS,
        }}>
          {label}
          {unit && <span style={{ color: C.dim, fontWeight: 400 }}> {unit}</span>}
        </span>
      </div>

      {/* Right value */}
      <div style={{ textAlign: 'left' }}>
        {rightWins && <span style={{ color: C.green, fontSize: 10, marginRight: 4 }}>✓</span>}
        <span style={{
          color: rightColor, fontWeight: rightWins ? 800 : 600, fontFamily: MONO,
          fontSize: 12,
          padding: rightWins ? '2px 8px' : '2px 4px',
          borderRadius: rightWins ? 4 : 0,
          background: rightWins ? 'rgba(74,222,128,0.08)' : 'transparent',
          border: rightWins ? '1px solid rgba(74,222,128,0.15)' : '1px solid transparent',
          transition: 'all 0.2s ease',
        }}>
          {right}
        </span>
      </div>
    </div>
  )
}

// ── Section wrapper ────────────────────────────────────────────────────────

function Section({ title, icon, children, accent }: {
  title: string; icon: string; children: React.ReactNode; accent?: string
}) {
  const color = accent || C.muted
  return (
    <div style={{
      borderRadius: 12,
      background: 'linear-gradient(145deg, rgba(15,23,42,0.95) 0%, rgba(30,41,59,0.5) 100%)',
      border: '1px solid rgba(148,163,184,0.08)',
      overflow: 'hidden',
      marginBottom: 10,
    }}>
      <div style={{
        display: 'flex', alignItems: 'center', gap: 8,
        padding: '10px 16px',
        borderBottom: '1px solid rgba(148,163,184,0.06)',
        background: 'rgba(15,23,42,0.5)',
      }}>
        <span style={{ fontSize: 14 }}>{icon}</span>
        <span style={{
          fontSize: 10, color, fontWeight: 700,
          textTransform: 'uppercase', letterSpacing: '0.8px',
          fontFamily: SANS,
        }}>
          {title}
        </span>
      </div>
      <div style={{ padding: '12px 16px' }}>{children}</div>
    </div>
  )
}

// ── Trade header inside comparison ────────────────────────────────────────

function TradeHeader({ story, side }: { story: TradeStoryResponse; side: 'A' | 'B' }) {
  const s = story.summary
  const dirIsCall = s.direction.toUpperCase() === 'CALL'
  const dirColor  = dirIsCall ? C.green : C.red
  const pnlColor  = (s.realized_pnl ?? 0) >= 0 ? C.green : C.red
  const sideColor = side === 'A' ? C.cyan : C.purple
  const sideBg    = side === 'A' ? C.cyanDim : 'rgba(192,132,252,0.08)'
  const sideBdr   = side === 'A' ? C.cyanBdr : 'rgba(192,132,252,0.2)'

  return (
    <div style={{
      padding: '12px 16px', borderRadius: 10,
      background: 'linear-gradient(145deg, rgba(15,23,42,0.98) 0%, rgba(30,41,59,0.6) 100%)',
      border: `1px solid ${sideBdr}`,
      boxShadow: `0 2px 12px ${side === 'A' ? 'rgba(125,211,252,0.06)' : 'rgba(192,132,252,0.06)'}`,
    }}>
      {/* Side badge */}
      <div style={{
        display: 'inline-flex', alignItems: 'center', gap: 6,
        padding: '3px 10px', borderRadius: 6, marginBottom: 8,
        background: sideBg, border: `1px solid ${sideBdr}`,
      }}>
        <span style={{ color: sideColor, fontSize: 11, fontWeight: 800, fontFamily: MONO }}>
          TRADE {side}
        </span>
      </div>

      {/* Trade # + symbol */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}>
        <span style={{ color: C.gold, fontSize: 16, fontWeight: 800, fontFamily: MONO }}>
          #{s.session_trade_num ?? s.trade_id.slice(-6)}
        </span>
        <span style={{
          color: dirColor, fontSize: 9, fontWeight: 800, fontFamily: MONO,
          padding: '2px 6px', borderRadius: 3,
          background: dirIsCall ? C.greenDim : C.redDim,
        }}>
          {dirIsCall ? '▲' : '▼'} {s.direction.toUpperCase()}
        </span>
        <span style={{ color: C.cyan, fontSize: 13, fontWeight: 700, fontFamily: MONO }}>
          {s.underlying_symbol}
        </span>
      </div>

      {/* P&L */}
      {s.realized_pnl != null && (
        <div style={{
          display: 'inline-flex', alignItems: 'center',
          padding: '4px 12px', borderRadius: 6,
          background: (s.realized_pnl ?? 0) >= 0 ? C.greenDim : C.redDim,
          border: `1px solid ${(s.realized_pnl ?? 0) >= 0 ? C.greenBdr : C.redBdr}`,
        }}>
          <span style={{ color: pnlColor, fontSize: 14, fontWeight: 800, fontFamily: MONO }}>
            {(s.realized_pnl ?? 0) >= 0 ? '+' : ''}${fmt(s.realized_pnl)}
          </span>
        </div>
      )}

      {/* Strategy */}
      <div style={{ marginTop: 6, fontSize: 10, color: C.muted, fontFamily: SANS }}>
        {s.strategy_name} · {s.hold_time_display ?? '—'} hold · {s.close_reason_label ?? '—'}
      </div>
    </div>
  )
}

// ── Score card ────────────────────────────────────────────────────────────

function ScoreCard({ storyA, storyB }: { storyA: TradeStoryResponse; storyB: TradeStoryResponse }) {
  const categories: { label: string; winner: Winner }[] = [
    { label: 'P&L',     winner: pnlWinner(storyA.summary.realized_pnl, storyB.summary.realized_pnl) },
    { label: 'Latency', winner: latencyWinner(
      storyA.latency_waterfall?.total_signal_to_fill_ms,
      storyB.latency_waterfall?.total_signal_to_fill_ms
    )},
    { label: 'Spread',  winner: latencyWinner(
      storyA.market_context.option_spread ?? undefined,
      storyB.market_context.option_spread ?? undefined
    )},
    { label: 'VIX',     winner: latencyWinner(
      storyA.market_context.vix_at_signal ?? undefined,
      storyB.market_context.vix_at_signal ?? undefined
    )},
  ]

  const scoreA = categories.filter(c => c.winner === 'A').length
  const scoreB = categories.filter(c => c.winner === 'B').length
  const overallWinner = scoreA > scoreB ? 'A' : scoreB > scoreA ? 'B' : 'tie'

  return (
    <div style={{
      borderRadius: 12,
      background: 'linear-gradient(145deg, rgba(15,23,42,0.98) 0%, rgba(30,41,59,0.6) 100%)',
      border: overallWinner === 'tie'
        ? '1px solid rgba(201,168,76,0.25)'
        : overallWinner === 'A'
          ? '1px solid rgba(125,211,252,0.25)'
          : '1px solid rgba(192,132,252,0.25)',
      padding: '16px 20px',
      marginBottom: 14,
    }}>
      <div style={{
        display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 14,
      }}>
        <span style={{
          fontSize: 10, color: C.muted, fontWeight: 700,
          textTransform: 'uppercase', letterSpacing: '0.8px', fontFamily: SANS,
        }}>
          🏆 Overall Score
        </span>
        <div style={{
          display: 'inline-flex', alignItems: 'center', gap: 8,
          padding: '4px 14px', borderRadius: 8,
          background: overallWinner === 'tie'
            ? 'rgba(201,168,76,0.1)' : overallWinner === 'A'
              ? C.cyanDim : 'rgba(192,132,252,0.1)',
          border: overallWinner === 'tie'
            ? C.goldBdr : overallWinner === 'A'
              ? C.cyanBdr : 'rgba(192,132,252,0.3)',
        }}>
          <span style={{
            color: overallWinner === 'tie' ? C.gold : overallWinner === 'A' ? C.cyan : C.purple,
            fontSize: 12, fontWeight: 800, fontFamily: MONO,
          }}>
            {overallWinner === 'tie' ? '⚖ DRAW' : `TRADE ${overallWinner} WINS`}
          </span>
        </div>
      </div>

      {/* Score bars */}
      <div style={{ display: 'grid', gridTemplateColumns: '1fr auto 1fr', gap: 8, alignItems: 'center' }}>
        {/* A score */}
        <div style={{ textAlign: 'right' }}>
          <span style={{ color: C.cyan, fontSize: 28, fontWeight: 800, fontFamily: MONO }}>{scoreA}</span>
          <span style={{ color: C.muted, fontSize: 10, marginLeft: 4, fontFamily: SANS }}>pts</span>
        </div>

        {/* Category dots */}
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4, alignItems: 'center' }}>
          {categories.map(cat => (
            <div key={cat.label} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <div style={{
                width: 6, height: 6, borderRadius: '50%',
                background: cat.winner === 'A' ? C.cyan : cat.winner === 'tie' ? C.gold : 'rgba(148,163,184,0.2)',
              }} />
              <span style={{ fontSize: 8, color: C.muted, fontFamily: SANS, minWidth: 36, textAlign: 'center' }}>
                {cat.label}
              </span>
              <div style={{
                width: 6, height: 6, borderRadius: '50%',
                background: cat.winner === 'B' ? C.purple : cat.winner === 'tie' ? C.gold : 'rgba(148,163,184,0.2)',
              }} />
            </div>
          ))}
        </div>

        {/* B score */}
        <div style={{ textAlign: 'left' }}>
          <span style={{ color: C.purple, fontSize: 28, fontWeight: 800, fontFamily: MONO }}>{scoreB}</span>
          <span style={{ color: C.muted, fontSize: 10, marginLeft: 4, fontFamily: SANS }}>pts</span>
        </div>
      </div>
    </div>
  )
}

// ── Latency race ──────────────────────────────────────────────────────────

function LatencyRace({ storyA, storyB }: { storyA: TradeStoryResponse; storyB: TradeStoryResponse }) {
  const lStages = storyA.latency_waterfall?.stages || []
  const rStages = storyB.latency_waterfall?.stages || []
  const allKeys = new Set([...lStages.map(s => s.stage_key), ...rStages.map(s => s.stage_key)])
  const lByKey: Record<string, LatencyWaterfallStage> = {}
  const rByKey: Record<string, LatencyWaterfallStage> = {}
  for (const s of lStages) lByKey[s.stage_key] = s
  for (const s of rStages) rByKey[s.stage_key] = s

  // For bar visualization
  const allMs = [...lStages.map(s => s.duration_ms), ...rStages.map(s => s.duration_ms)]
  const maxMs = Math.max(...allMs, 1)

  return (
    <div>
      {/* Column headers */}
      <div style={{
        display: 'grid', gridTemplateColumns: '1fr 100px 1fr',
        gap: 4, marginBottom: 10,
      }}>
        <div style={{ textAlign: 'right' }}>
          <span style={{ fontSize: 9, color: C.cyan, fontWeight: 700, fontFamily: SANS, letterSpacing: '0.5px' }}>
            TRADE A
          </span>
        </div>
        <div />
        <div>
          <span style={{ fontSize: 9, color: C.purple, fontWeight: 700, fontFamily: SANS, letterSpacing: '0.5px' }}>
            TRADE B
          </span>
        </div>
      </div>

      {Array.from(allKeys).map(key => {
        const l = lByKey[key]
        const r = rByKey[key]
        const name = l?.stage_name || r?.stage_name || key
        const winner = latencyWinner(l?.duration_ms, r?.duration_ms)
        const lPct = l ? (l.duration_ms / maxMs) * 100 : 0
        const rPct = r ? (r.duration_ms / maxMs) * 100 : 0

        return (
          <div key={key} style={{ marginBottom: 6 }}>
            <div style={{ textAlign: 'center', marginBottom: 2 }}>
              <span style={{ fontSize: 8, color: C.muted, fontFamily: SANS, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
                {name}
              </span>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 100px 1fr', gap: 4, alignItems: 'center' }}>
              {/* A bar (right-aligned) */}
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 4 }}>
                <span style={{
                  color: winner === 'A' ? C.green : winner === 'B' ? '#94a3b8' : C.gold,
                  fontSize: 10, fontWeight: 700, fontFamily: MONO,
                }}>
                  {l ? fmtMs(l.duration_ms) : '—'}
                </span>
                {l && (
                  <div style={{ width: `${Math.max(lPct, 2)}%`, maxWidth: '80%', height: 8, borderRadius: 2,
                    background: winner === 'A'
                      ? 'linear-gradient(90deg, rgba(74,222,128,0.2), rgba(74,222,128,0.6))'
                      : 'rgba(148,163,184,0.12)',
                    border: winner === 'A' ? '1px solid rgba(74,222,128,0.3)' : '1px solid rgba(148,163,184,0.1)',
                  }} />
                )}
              </div>

              {/* Winner indicator */}
              <div style={{ textAlign: 'center' }}>
                {winner === 'tie' && <span style={{ color: C.gold, fontSize: 8 }}>TIE</span>}
                {winner === 'A'   && <span style={{ color: C.green, fontSize: 12 }}>◀</span>}
                {winner === 'B'   && <span style={{ color: C.green, fontSize: 12 }}>▶</span>}
              </div>

              {/* B bar (left-aligned) */}
              <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                {r && (
                  <div style={{ width: `${Math.max(rPct, 2)}%`, maxWidth: '80%', height: 8, borderRadius: 2,
                    background: winner === 'B'
                      ? 'linear-gradient(90deg, rgba(192,132,252,0.6), rgba(192,132,252,0.2))'
                      : 'rgba(148,163,184,0.12)',
                    border: winner === 'B' ? '1px solid rgba(192,132,252,0.3)' : '1px solid rgba(148,163,184,0.1)',
                  }} />
                )}
                <span style={{
                  color: winner === 'B' ? C.green : winner === 'A' ? '#94a3b8' : C.gold,
                  fontSize: 10, fontWeight: 700, fontFamily: MONO,
                }}>
                  {r ? fmtMs(r.duration_ms) : '—'}
                </span>
              </div>
            </div>
          </div>
        )
      })}

      {/* Total row */}
      <div style={{
        marginTop: 10, paddingTop: 10,
        borderTop: '1px solid rgba(148,163,184,0.08)',
      }}>
        {(() => {
          const totalA = storyA.latency_waterfall?.total_signal_to_fill_ms ?? null
          const totalB = storyB.latency_waterfall?.total_signal_to_fill_ms ?? null
          const winner = latencyWinner(totalA, totalB)
          return (
            <CompareRow
              label="Signal → Fill"
              left={fmtMs(totalA)}
              right={fmtMs(totalB)}
              winner={winner}
            />
          )
        })()}
      </div>
    </div>
  )
}

// ── Market comparison ─────────────────────────────────────────────────────

function MarketComparison({ storyA, storyB }: { storyA: TradeStoryResponse; storyB: TradeStoryResponse }) {
  const lm = storyA.market_context
  const rm = storyB.market_context

  return (
    <div>
      <CompareRow label="ES @ Signal" left={'$' + fmt(lm.es_price_at_signal)} right={'$' + fmt(rm.es_price_at_signal)} />
      <CompareRow label="ES @ Fill"   left={'$' + fmt(lm.es_price_at_fill)}   right={'$' + fmt(rm.es_price_at_fill)} />
      <CompareRow label="ES Move"
        left={lm.es_price_movement != null ? `${lm.es_price_movement >= 0 ? '+' : ''}${lm.es_price_movement.toFixed(2)}` : '—'}
        right={rm.es_price_movement != null ? `${rm.es_price_movement >= 0 ? '+' : ''}${rm.es_price_movement.toFixed(2)}` : '—'}
      />
      <CompareRow label="SPX"        left={'$' + fmt(lm.spx_price_at_signal)} right={'$' + fmt(rm.spx_price_at_signal)} />
      <CompareRow label="VIX"        left={fmt(lm.vix_at_signal)}             right={fmt(rm.vix_at_signal)}
        winner={latencyWinner(lm.vix_at_signal ?? undefined, rm.vix_at_signal ?? undefined)}
      />
      {(lm.option_spread != null || rm.option_spread != null) && (
        <CompareRow label="Opt Spread"
          left={'$' + fmt(lm.option_spread, 4)} right={'$' + fmt(rm.option_spread, 4)}
          winner={latencyWinner(lm.option_spread ?? undefined, rm.option_spread ?? undefined)}
        />
      )}
    </div>
  )
}

// ── Decision comparison ────────────────────────────────────────────────────

function DecisionComparison({ storyA, storyB }: { storyA: TradeStoryResponse; storyB: TradeStoryResponse }) {
  const lByStage: Record<string, DecisionPanel> = {}
  const rByStage: Record<string, DecisionPanel> = {}
  for (const p of storyA.decision_panels) lByStage[p.stage] = p
  for (const p of storyB.decision_panels) rByStage[p.stage] = p
  const allStages = new Set([...Object.keys(lByStage), ...Object.keys(rByStage)])
  if (!allStages.size) return null

  return (
    <div>
      {Array.from(allStages).map(stage => {
        const l = lByStage[stage]
        const r = rByStage[stage]
        const label = l?.stage_label || r?.stage_label || stage

        const pairs: Array<{ key: string; lv: string; rv: string; winner?: Winner }> = []

        if (l?.strategy_selected || r?.strategy_selected)
          pairs.push({ key: 'Strategy', lv: l?.strategy_selected || '—', rv: r?.strategy_selected || '—' })

        // hunter_score / hunter_profile: kept for legacy display of historical records
        if (l?.hunter_score != null || r?.hunter_score != null)
          pairs.push({
            key: 'Confidence Score (Legacy)',
            lv: l?.hunter_score != null ? l.hunter_score.toFixed(2) : '—',
            rv: r?.hunter_score != null ? r.hunter_score.toFixed(2) : '—',
            winner: pnlWinner(l?.hunter_score, r?.hunter_score),
          })

        if (l?.hunter_profile || r?.hunter_profile)
          pairs.push({ key: 'Profile (Legacy)', lv: l?.hunter_profile || '—', rv: r?.hunter_profile || '—' })

        if (l?.strike_price != null || r?.strike_price != null)
          pairs.push({
            key: 'Strike',
            lv: l?.strike_price != null ? l.strike_price.toFixed(1) : '—',
            rv: r?.strike_price != null ? r.strike_price.toFixed(1) : '—',
          })

        if (l?.actual_delta != null || r?.actual_delta != null)
          pairs.push({
            key: 'Delta',
            lv: l?.actual_delta != null ? l.actual_delta.toFixed(3) : '—',
            rv: r?.actual_delta != null ? r.actual_delta.toFixed(3) : '—',
          })

        if (l?.contracts != null || r?.contracts != null)
          pairs.push({
            key: 'Contracts',
            lv: l?.contracts != null ? String(l.contracts) : '—',
            rv: r?.contracts != null ? String(r.contracts) : '—',
          })

        if (!pairs.length) return null

        return (
          <div key={stage} style={{ marginBottom: 10 }}>
            <div style={{
              fontSize: 9, color: C.sub, fontWeight: 700, fontFamily: SANS,
              textTransform: 'uppercase', letterSpacing: '0.5px',
              marginBottom: 4, paddingBottom: 4,
              borderBottom: '1px solid rgba(148,163,184,0.06)',
            }}>
              {label}
            </div>
            {pairs.map(p => (
              <CompareRow
                key={p.key} label={p.key}
                left={p.lv} right={p.rv}
                winner={p.winner ?? (p.lv !== p.rv && p.lv !== '—' && p.rv !== '—' ? null : p.lv === p.rv ? 'tie' : null)}
              />
            ))}
          </div>
        )
      })}
    </div>
  )
}

// ── Trade picker ───────────────────────────────────────────────────────────

function TradePicker({ selected, onSelect, side, disabled }: {
  selected: string
  onSelect: (id: string, num: number | null | undefined) => void
  side: 'A' | 'B'
  disabled?: boolean
}) {
  const [trades, setTrades] = useState<RecentTrade[]>([])
  const sideColor = side === 'A' ? C.cyan : C.purple
  const sideBg    = side === 'A' ? C.cyanDim : 'rgba(192,132,252,0.08)'
  const sideBdr   = side === 'A' ? C.cyanBdr : 'rgba(192,132,252,0.2)'

  useEffect(() => {
    // Fetch recent trades and filter client-side for completed ones.
    // Stage-filtered endpoints with large limits can timeout.
    fetch('/api/trades?limit=100&offset=0')
      .then(r => r.ok ? r.json() : null)
      .then(json => {
        if (json?.trades) {
          const completed: RecentTrade[] = (json.trades as RecentTrade[]).filter(
            t => (t.current_stage === 'closed' || t.current_stage === 'sell_filled') &&
                 t.entry_price != null
          )
          setTrades(completed)
        }
      })
      .catch(() => {})
  }, [])

  return (
    <div style={{
      borderRadius: 12,
      border: selected ? `1px solid ${sideBdr}` : '1px solid rgba(148,163,184,0.08)',
      background: selected ? sideBg : 'rgba(15,23,42,0.6)',
      overflow: 'hidden',
      transition: 'all 0.2s ease',
      opacity: disabled ? 0.5 : 1,
    }}>
      {/* Header */}
      <div style={{
        padding: '10px 14px',
        borderBottom: '1px solid rgba(148,163,184,0.06)',
        display: 'flex', alignItems: 'center', gap: 8,
        background: 'rgba(15,23,42,0.5)',
      }}>
        <div style={{
          width: 6, height: 6, borderRadius: '50%',
          background: selected ? sideColor : C.muted,
          boxShadow: selected ? `0 0 6px ${sideColor}` : 'none',
        }} />
        <span style={{
          fontSize: 10, color: selected ? sideColor : C.muted,
          fontWeight: 700, fontFamily: SANS, textTransform: 'uppercase', letterSpacing: '0.8px',
        }}>
          Trade {side} {selected ? `· Selected` : '· Pick below'}
        </span>
        {selected && (
          <button
            type="button"
            onClick={() => onSelect('', null)}
            style={{
              marginLeft: 'auto', padding: '2px 8px', borderRadius: 4,
              background: 'rgba(148,163,184,0.06)', border: '1px solid rgba(148,163,184,0.1)',
              color: C.muted, fontSize: 9, cursor: 'pointer',
            }}
          >
            clear
          </button>
        )}
      </div>

      {/* Trade rows */}
      <div style={{ maxHeight: 220, overflowY: 'auto', padding: '6px 8px' }}>
        {trades.length === 0 ? (
          <div style={{ padding: '20px 16px', textAlign: 'center', color: C.dim, fontSize: 11, fontFamily: SANS }}>
            No completed trades yet
          </div>
        ) : trades.map(t => {
          const isSelected = t.trade_id === selected
          const pnl = t.realized_pnl ?? 0
          const isWin = pnl >= 0
          const pnlColor = isWin ? C.green : C.red
          const dirIsCall = t.direction?.toUpperCase() === 'CALL'

          return (
            <div
              key={t.trade_id}
              onClick={() => !disabled && onSelect(t.trade_id, t.session_trade_num)}
              style={{
                display: 'flex', alignItems: 'center', gap: 8,
                padding: '8px 10px', borderRadius: 8, marginBottom: 3,
                cursor: disabled ? 'default' : 'pointer',
                background: isSelected
                  ? sideBg
                  : 'transparent',
                border: isSelected
                  ? `1px solid ${sideBdr}`
                  : '1px solid transparent',
                transition: 'all 0.12s ease',
              }}
              onMouseEnter={e => {
                if (!disabled && !isSelected) {
                  const el = e.currentTarget as HTMLElement
                  el.style.background = 'rgba(148,163,184,0.05)'
                  el.style.borderColor = 'rgba(148,163,184,0.1)'
                }
              }}
              onMouseLeave={e => {
                if (!disabled && !isSelected) {
                  const el = e.currentTarget as HTMLElement
                  el.style.background = 'transparent'
                  el.style.borderColor = 'transparent'
                }
              }}
            >
              {isSelected && (
                <span style={{ color: sideColor, fontSize: 12, flexShrink: 0 }}>✓</span>
              )}
              <span style={{ color: C.gold, fontSize: 11, fontWeight: 800, fontFamily: MONO, flexShrink: 0 }}>
                #{t.session_trade_num ?? t.trade_id.slice(-5)}
              </span>
              <span style={{
                color: dirIsCall ? C.green : C.red,
                fontSize: 8, fontWeight: 700, fontFamily: MONO,
                padding: '1px 4px', borderRadius: 2,
                background: dirIsCall ? C.greenDim : C.redDim,
                flexShrink: 0,
              }}>
                {dirIsCall ? '▲' : '▼'}
              </span>
              <span style={{ color: C.cyan, fontSize: 11, fontWeight: 700, fontFamily: MONO, flexShrink: 0 }}>
                {t.underlying_symbol}
              </span>
              <span style={{ color: C.dim, fontSize: 9, fontFamily: SANS, flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {t.strategy_name}
              </span>
              <span style={{ color: C.dim, fontSize: 9, fontFamily: MONO, flexShrink: 0 }}>
                {timeAgo(t.created_at)}
              </span>
              <span style={{
                color: pnlColor, fontSize: 11, fontWeight: 800, fontFamily: MONO,
                padding: '1px 6px', borderRadius: 4,
                background: isWin ? C.greenDim : C.redDim,
                flexShrink: 0,
              }}>
                {isWin ? '+' : ''}${pnl.toFixed(2)}
              </span>
            </div>
          )
        })}
      </div>
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════════
// Main component
// ══════════════════════════════════════════════════════════════════════════════

export function TradeComparisonView() {
  const [tradeIdA,  setTradeIdA]  = useState('')
  const [tradeIdB,  setTradeIdB]  = useState('')
  const [storyA,    setStoryA]    = useState<TradeStoryResponse | null>(null)
  const [storyB,    setStoryB]    = useState<TradeStoryResponse | null>(null)
  const [loading,   setLoading]   = useState(false)
  const [error,     setError]     = useState<string | null>(null)
  const [showPicker, setShowPicker] = useState(true)

  const canCompare = tradeIdA.trim() && tradeIdB.trim() && tradeIdA.trim() !== tradeIdB.trim()

  const handleCompare = useCallback(async () => {
    const a = tradeIdA.trim()
    const b = tradeIdB.trim()
    if (!a || !b || a === b) return
    setLoading(true)
    setError(null)
    setShowPicker(false)
    try {
      const [resA, resB] = await Promise.all([getTradeStory(a), getTradeStory(b)])
      setStoryA(resA)
      setStoryB(resB)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load trades')
      setStoryA(null)
      setStoryB(null)
      setShowPicker(true)
    } finally {
      setLoading(false)
    }
  }, [tradeIdA, tradeIdB])

  // Auto-compare when both are selected
  useEffect(() => {
    if (tradeIdA && tradeIdB && tradeIdA !== tradeIdB) {
      handleCompare()
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tradeIdA, tradeIdB])

  const handleReset = () => {
    setTradeIdA('')
    setTradeIdB('')
    setStoryA(null)
    setStoryB(null)
    setError(null)
    setShowPicker(true)
  }

  const inputStyle: React.CSSProperties = {
    flex: 1, padding: '8px 12px', borderRadius: 8, fontSize: 12, fontFamily: MONO,
    background: '#0f172a', border: '1px solid rgba(148,163,184,0.12)',
    color: C.text, outline: 'none',
  }

  return (
    <div>
      <style>{`
        @keyframes fadeIn { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: translateY(0); } }
        .compare-fade-in { animation: fadeIn 0.3s ease both; }
      `}</style>

      {/* ── Trade picker section ── */}
      {showPicker && (
        <div className="compare-fade-in">
          {/* Intro banner */}
          <div style={{
            borderRadius: 14,
            background: 'linear-gradient(135deg, rgba(15,23,42,0.98) 0%, rgba(30,41,59,0.6) 100%)',
            border: '1px solid rgba(148,163,184,0.07)',
            padding: '20px 24px', marginBottom: 16,
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 8 }}>
              <span style={{ fontSize: 22 }}>⚖️</span>
              <span style={{ fontSize: 15, fontWeight: 800, color: C.text, fontFamily: SANS }}>
                Execution Comparison
              </span>
            </div>
            <p style={{ color: C.muted, fontSize: 12, fontFamily: SANS, margin: 0, lineHeight: 1.6 }}>
              Pick any two completed trades from the list below. The engine will load their full execution stories
              side-by-side — comparing latency, market conditions, decision logic, and final P&L.
            </p>
          </div>

          {/* Manual ID input row */}
          <div style={{ display: 'flex', gap: 8, marginBottom: 14, alignItems: 'center' }}>
            <input
              value={tradeIdA}
              onChange={e => setTradeIdA(e.target.value)}
              placeholder="Trade A ID"
              style={{
                ...inputStyle,
                borderColor: tradeIdA ? C.cyanBdr : 'rgba(148,163,184,0.12)',
              }}
              onKeyDown={e => { if (e.key === 'Enter' && canCompare) handleCompare() }}
            />
            <div style={{
              width: 28, height: 28, borderRadius: '50%', flexShrink: 0,
              background: 'rgba(148,163,184,0.06)',
              border: '1px solid rgba(148,163,184,0.12)',
              display: 'flex', alignItems: 'center', justifyContent: 'center',
              color: C.muted, fontSize: 11, fontFamily: MONO, fontWeight: 700,
            }}>
              vs
            </div>
            <input
              value={tradeIdB}
              onChange={e => setTradeIdB(e.target.value)}
              placeholder="Trade B ID"
              style={{
                ...inputStyle,
                borderColor: tradeIdB ? 'rgba(192,132,252,0.3)' : 'rgba(148,163,184,0.12)',
              }}
              onKeyDown={e => { if (e.key === 'Enter' && canCompare) handleCompare() }}
            />
            <button
              type="button"
              onClick={handleCompare}
              disabled={loading || !canCompare}
              style={{
                padding: '8px 16px', borderRadius: 8, fontSize: 11, fontWeight: 700, fontFamily: MONO,
                background: canCompare ? C.goldDim : 'rgba(148,163,184,0.04)',
                border: `1px solid ${canCompare ? C.goldBdr : 'rgba(148,163,184,0.1)'}`,
                color: canCompare ? C.gold : C.dim, cursor: canCompare ? 'pointer' : 'default',
                transition: 'all 0.15s ease',
              }}
            >
              {loading ? '...' : 'Compare →'}
            </button>
          </div>

          {error && (
            <div style={{
              padding: '10px 14px', borderRadius: 8, marginBottom: 12,
              background: C.redDim, border: `1px solid ${C.redBdr}`,
              color: C.red, fontSize: 11, fontFamily: MONO,
            }}>
              {error}
            </div>
          )}

          {/* Pickers */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <TradePicker selected={tradeIdA} onSelect={(id) => setTradeIdA(id)} side="A" />
            <TradePicker selected={tradeIdB} onSelect={(id) => setTradeIdB(id)} side="B" disabled={!tradeIdA} />
          </div>
        </div>
      )}

      {/* ── Loading state ── */}
      {loading && (
        <div style={{
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          padding: 60, color: C.muted, fontSize: 11, fontFamily: SANS, gap: 10,
        }}>
          <div style={{
            width: 18, height: 18, borderRadius: '50%',
            border: `2px solid ${C.goldDim}`,
            borderTopColor: C.gold,
            animation: 'spin 0.7s linear infinite',
          }} />
          <style>{`@keyframes spin { to { transform: rotate(360deg) } }`}</style>
          Loading execution stories...
        </div>
      )}

      {/* ── Results ── */}
      {storyA && storyB && !loading && (
        <div className="compare-fade-in">
          {/* Back button */}
          <button
            type="button"
            onClick={handleReset}
            style={{
              display: 'inline-flex', alignItems: 'center', gap: 6,
              padding: '7px 14px', marginBottom: 14,
              borderRadius: 8,
              background: 'rgba(148,163,184,0.06)',
              border: '1px solid rgba(148,163,184,0.12)',
              color: C.sub, fontSize: 11, fontWeight: 600, cursor: 'pointer',
              fontFamily: SANS, transition: 'all 0.15s ease',
            }}
            onMouseEnter={e => {
              const el = e.currentTarget as HTMLElement
              el.style.background = C.goldDim
              el.style.borderColor = C.goldBdr
              el.style.color = C.gold
            }}
            onMouseLeave={e => {
              const el = e.currentTarget as HTMLElement
              el.style.background = 'rgba(148,163,184,0.06)'
              el.style.borderColor = 'rgba(148,163,184,0.12)'
              el.style.color = C.sub
            }}
          >
            ← New Comparison
          </button>

          {/* Trade headers side by side */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10, marginBottom: 14 }}>
            <TradeHeader story={storyA} side="A" />
            <TradeHeader story={storyB} side="B" />
          </div>

          {/* Score card */}
          <ScoreCard storyA={storyA} storyB={storyB} />

          {/* Column header for sections */}
          <div style={{
            display: 'grid', gridTemplateColumns: '1fr 100px 1fr',
            gap: 4, padding: '0 16px', marginBottom: 6,
          }}>
            <div style={{ textAlign: 'right' }}>
              <span style={{ fontSize: 9, color: C.cyan, fontWeight: 700, fontFamily: SANS, letterSpacing: '0.5px' }}>TRADE A</span>
            </div>
            <div />
            <div>
              <span style={{ fontSize: 9, color: C.purple, fontWeight: 700, fontFamily: SANS, letterSpacing: '0.5px' }}>TRADE B</span>
            </div>
          </div>

          {/* Summary */}
          <Section title="Summary" icon="📊">
            <CompareRow label="Direction" left={storyA.summary.direction} right={storyB.summary.direction} />
            <CompareRow label="Strategy"  left={storyA.summary.strategy_name} right={storyB.summary.strategy_name} />
            <CompareRow label="Entry"     left={'$' + fmt(storyA.summary.entry_price)} right={'$' + fmt(storyB.summary.entry_price)} />
            <CompareRow label="Exit"      left={'$' + fmt(storyA.summary.exit_price)} right={'$' + fmt(storyB.summary.exit_price)} />
            <CompareRow label="P&L"
              left={storyA.summary.realized_pnl != null ? (storyA.summary.realized_pnl >= 0 ? '+' : '') + '$' + fmt(storyA.summary.realized_pnl) : '—'}
              right={storyB.summary.realized_pnl != null ? (storyB.summary.realized_pnl >= 0 ? '+' : '') + '$' + fmt(storyB.summary.realized_pnl) : '—'}
              winner={pnlWinner(storyA.summary.realized_pnl, storyB.summary.realized_pnl)}
            />
            <CompareRow label="Hold"    left={storyA.summary.hold_time_display || '—'} right={storyB.summary.hold_time_display || '—'} />
            <CompareRow label="Close"   left={storyA.summary.close_reason_label || '—'} right={storyB.summary.close_reason_label || '—'} />
            <CompareRow label="Contracts" left={fmt(storyA.summary.contracts, 0)} right={fmt(storyB.summary.contracts, 0)} />
          </Section>

          {/* Latency */}
          {(storyA.latency_waterfall || storyB.latency_waterfall) && (
            <Section title="Execution Latency Race" icon="⚡" accent={C.yellow}>
              <LatencyRace storyA={storyA} storyB={storyB} />
            </Section>
          )}

          {/* Market context */}
          <Section title="Market Context" icon="🌐" accent={C.cyan}>
            <MarketComparison storyA={storyA} storyB={storyB} />
          </Section>

          {/* Decisions */}
          {(storyA.decision_panels.length > 0 || storyB.decision_panels.length > 0) && (
            <Section title="Decision Breakdown" icon="🧠" accent={C.purple}>
              <DecisionComparison storyA={storyA} storyB={storyB} />
            </Section>
          )}
        </div>
      )}
    </div>
  )
}
