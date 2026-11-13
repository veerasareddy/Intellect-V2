/**
 * LiveTrackPanel — Phase 12 Live Drift Monitor
 *
 * Shows every onboarded Strategy Genome with:
 *   - Live WR vs Backtest WR with a colored drift indicator
 *   - Auto-pause status with one-click pause/resume
 *   - Recent trade history per genome
 *   - Re-research trigger
 *
 * Polls /api/backtest/drift every 30 seconds.
 */

import { useEffect, useState, useCallback } from 'react'
import { apiUrl } from '../../config'

const T = {
  bgPage:   '#0f172a', bgDeep:   '#0b1120', bgPanel:  '#131a2b', bgAlt:    '#0d1220',
  border:   '#1e293b', borderDim:'#141c2e',
  gold:     '#c9a84c', goldDim:  '#c9a84c44',
  amber:    '#f59e0b', green:    '#4ade80',  cyan:     '#22d3ee',
  red:      '#f87171', muted:    '#94a3b8',  dim:      '#64748b', txt:      '#e2e8f0',
  font:     "'SF Mono','Fira Code','Consolas',monospace",
}

interface RecentTrade { entry_time?: string; scanner?: string; direction?: string; outcome?: string; pct?: number }
interface GenomeDrift {
  genome_id: string
  genome_name: string
  backtest_wr: number
  confidence_score: number
  verdict: string
  n_live_total: number
  n_live_wins: number
  n_live_losses: number
  n_rolling: number
  rolling_wins: number
  rolling_wr: number | null
  drift_pp: number | null
  drift_state: 'warming_up' | 'ok' | 'beating_backtest' | 'warning' | 'critical' | 'paused'
  paused: boolean
  paused_reason: string | null
  last_trade_time: string | null
  recent_trades: RecentTrade[]
}

interface DriftResponse {
  genomes: GenomeDrift[]
  total: number
  critical_count: number
  warning_count: number
  ok_count: number
}

function driftColor(state: string): string {
  if (state === 'beating_backtest' || state === 'ok') return T.green
  if (state === 'warning') return T.amber
  if (state === 'critical') return T.red
  if (state === 'paused') return T.dim
  return T.muted  // warming_up
}

function driftIcon(state: string): string {
  if (state === 'beating_backtest') return '⬆'
  if (state === 'ok') return '●'
  if (state === 'warning') return '⚠'
  if (state === 'critical') return '🔴'
  if (state === 'paused') return '⏸'
  return '⏳'
}

function verdictBadgeColor(v: string) {
  if (v === 'ELITE') return { bg: `${T.amber}22`, fg: T.amber }
  if (v === 'STRONG') return { bg: `${T.green}22`, fg: T.green }
  if (v === 'PROVISIONAL') return { bg: `${T.cyan}22`, fg: T.cyan }
  return { bg: `${T.red}22`, fg: T.red }
}

// ─── Horizontal WR comparison bar ────────────────────────────────────────────

function WrBar({ backtest, live, label }: { backtest: number; live: number | null; label: string }) {
  const btW = `${Math.min(100, backtest)}%`
  const liveW = live != null ? `${Math.min(100, live)}%` : '0%'
  const liveCol = live == null ? T.dim
    : live >= backtest ? T.green
    : live >= backtest - 5 ? T.amber
    : T.red
  return (
    <div>
      <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 9, color: T.dim, marginBottom: 3 }}>
        <span>{label}</span>
        <span style={{ color: liveCol, fontWeight: 700 }}>
          {live != null ? `${live.toFixed(1)}% live` : 'warming up…'}
        </span>
      </div>
      <div style={{ position: 'relative', height: 8, background: T.bgDeep, borderRadius: 4, overflow: 'hidden' }}>
        {/* Backtest baseline */}
        <div style={{
          position: 'absolute', left: 0, top: 0, height: '100%', width: btW,
          background: `${T.muted}44`, borderRadius: 4,
        }} />
        {/* Live bar */}
        {live != null && (
          <div style={{
            position: 'absolute', left: 0, top: 0, height: '100%', width: liveW,
            background: `linear-gradient(90deg,${liveCol}88,${liveCol})`,
            borderRadius: 4, transition: 'width 0.4s',
          }} />
        )}
        {/* Backtest target marker */}
        <div style={{
          position: 'absolute', top: 0, bottom: 0, left: btW,
          width: 2, background: T.muted, opacity: 0.6,
        }} />
      </div>
      <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 8, color: T.dim, marginTop: 2 }}>
        <span>0%</span>
        <span style={{ color: T.muted }}>backtest: {backtest.toFixed(1)}%</span>
        <span>100%</span>
      </div>
    </div>
  )
}

// ─── Single genome card ───────────────────────────────────────────────────────

function GenomeCard({
  g, onPause, onUnpause, onReResearch,
}: {
  g: GenomeDrift
  onPause: (id: string) => void
  onUnpause: (id: string) => void
  onReResearch: (id: string, name: string) => void
}) {
  const stateColor = driftColor(g.drift_state)
  const vBadge = verdictBadgeColor(g.verdict)
  const [expanded, setExpanded] = useState(false)

  const driftLabel = g.drift_pp == null
    ? 'warming up'
    : g.drift_pp > 0
      ? `${g.drift_pp.toFixed(1)}pp below backtest`
      : `${Math.abs(g.drift_pp).toFixed(1)}pp above backtest`

  return (
    <div style={{
      background: T.bgPanel,
      border: `1px solid ${stateColor}44`,
      borderRadius: 10,
      overflow: 'hidden',
    }}>
      {/* Header row */}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 10,
        padding: '12px 16px',
        background: `linear-gradient(90deg,${stateColor}11,transparent)`,
        cursor: 'pointer',
      }} onClick={() => setExpanded(v => !v)}>
        {/* State dot */}
        <div style={{
          width: 32, height: 32, borderRadius: '50%', flexShrink: 0,
          background: `${stateColor}22`, border: `2px solid ${stateColor}`,
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          fontSize: 13, boxShadow: `0 0 8px ${stateColor}44`,
        }}>
          {driftIcon(g.drift_state)}
        </div>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 2 }}>
            <span style={{ fontSize: 13, fontWeight: 700, color: T.txt }}>{g.genome_name}</span>
            <span style={{ background: vBadge.bg, color: vBadge.fg, fontSize: 8, fontWeight: 700, padding: '2px 7px', borderRadius: 4 }}>
              {g.verdict} {g.confidence_score.toFixed(0)}
            </span>
            {g.paused && (
              <span style={{ background: `${T.dim}22`, color: T.dim, fontSize: 8, fontWeight: 700, padding: '2px 7px', borderRadius: 4 }}>
                PAUSED
              </span>
            )}
          </div>
          <div style={{ fontSize: 9, color: T.dim }}>
            {driftLabel} · {g.n_live_total} live trades{g.drift_state === 'warming_up' ? ` (need ${Math.max(0, 10 - g.n_live_total)} more to activate monitoring)` : ''} ·{' '}
            {g.last_trade_time ? `last: ${g.last_trade_time.slice(0, 10)}` : 'no live trades yet'}
          </div>
        </div>
        {/* WR numbers */}
        <div style={{ display: 'flex', gap: 12, alignItems: 'center', flexShrink: 0 }}>
          <div style={{ textAlign: 'right' }}>
            <div style={{ fontSize: 9, color: T.dim }}>Backtest WR</div>
            <div style={{ fontSize: 16, fontWeight: 800, color: T.muted, fontFamily: T.font }}>
              {g.backtest_wr.toFixed(1)}%
            </div>
          </div>
          <div style={{ fontSize: 18, color: T.dim }}>→</div>
          <div style={{ textAlign: 'right' }}>
            <div style={{ fontSize: 9, color: T.dim }}>Live WR (30 trades)</div>
            <div style={{ fontSize: 16, fontWeight: 800, color: stateColor, fontFamily: T.font }}>
              {g.rolling_wr != null ? `${g.rolling_wr.toFixed(1)}%` : '—'}
            </div>
          </div>
        </div>
        {/* Actions */}
        <div style={{ display: 'flex', gap: 6, flexShrink: 0 }}>
          {!g.paused ? (
            <button onClick={e => { e.stopPropagation(); onPause(g.genome_id) }}
              style={{ background: `${T.red}22`, border: `1px solid ${T.red}44`, borderRadius: 6, color: T.red, padding: '4px 10px', fontSize: 9, fontWeight: 700, cursor: 'pointer', fontFamily: T.font }}>
              ⏸ Pause
            </button>
          ) : (
            <button onClick={e => { e.stopPropagation(); onUnpause(g.genome_id) }}
              style={{ background: `${T.green}22`, border: `1px solid ${T.green}44`, borderRadius: 6, color: T.green, padding: '4px 10px', fontSize: 9, fontWeight: 700, cursor: 'pointer', fontFamily: T.font }}>
              ▶ Resume
            </button>
          )}
          <button onClick={e => { e.stopPropagation(); onReResearch(g.genome_id, g.genome_name) }}
            style={{ background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 6, color: T.muted, padding: '4px 10px', fontSize: 9, fontWeight: 600, cursor: 'pointer', fontFamily: T.font }}>
            🔬 Re-research
          </button>
          <span style={{ fontSize: 10, color: T.dim, alignSelf: 'center', marginLeft: 4 }}>
            {expanded ? '▲' : '▼'}
          </span>
        </div>
      </div>

      {/* Expanded detail */}
      {expanded && (
        <div style={{ padding: '12px 16px', borderTop: `1px solid ${T.border}` }}>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16, marginBottom: 12 }}>
            {/* WR bar */}
            <WrBar backtest={g.backtest_wr} live={g.rolling_wr} label="Win Rate Comparison" />
            {/* Stats */}
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3,1fr)', gap: 6 }}>
              {[
                { label: 'Total Live',  value: g.n_live_total, color: T.txt },
                { label: 'Live Wins',   value: g.n_live_wins, color: T.green },
                { label: 'Live Losses', value: g.n_live_losses, color: T.red },
              ].map(s => (
                <div key={s.label} style={{ background: T.bgDeep, borderRadius: 7, padding: '8px 10px', textAlign: 'center' }}>
                  <div style={{ fontSize: 16, fontWeight: 800, color: s.color, fontFamily: T.font }}>{s.value}</div>
                  <div style={{ fontSize: 8, color: T.dim, marginTop: 2 }}>{s.label}</div>
                </div>
              ))}
            </div>
          </div>

          {/* Pause reason */}
          {g.paused && g.paused_reason && (
            <div style={{ background: `${T.amber}11`, border: `1px solid ${T.amber}33`, borderRadius: 7, padding: '8px 12px', marginBottom: 10, fontSize: 10, color: T.amber }}>
              ⚠ {g.paused_reason}
            </div>
          )}

          {/* Recent trades */}
          {g.recent_trades.length > 0 && (
            <div style={{ background: T.bgDeep, borderRadius: 7, overflow: 'hidden' }}>
              <div style={{ padding: '7px 12px', fontSize: 9, color: T.dim, borderBottom: `1px solid ${T.border}` }}>
                RECENT LIVE TRADES (last {g.recent_trades.length})
              </div>
              {g.recent_trades.map((t, i) => (
                <div key={i} style={{
                  display: 'flex', alignItems: 'center', gap: 10,
                  padding: '6px 12px', borderBottom: i < g.recent_trades.length - 1 ? `1px solid ${T.borderDim}` : 'none',
                  fontSize: 10,
                }}>
                  <span style={{ color: T.dim, width: 20, flexShrink: 0 }}>{i + 1}</span>
                  <span style={{ color: T.muted, flex: 1 }}>{t.entry_time?.slice(0, 16) ?? '—'}</span>
                  <span style={{ color: T.txt }}>{t.scanner ?? '—'}</span>
                  <span style={{ color: t.direction === 'CALL' ? T.green : T.red, fontWeight: 700 }}>{t.direction ?? '—'}</span>
                  <span style={{
                    color: t.outcome === 'win' ? T.green : t.outcome === 'loss' ? T.red : T.dim,
                    fontWeight: 700,
                  }}>{t.outcome === 'win' ? '✓' : t.outcome === 'loss' ? '✗' : '~'} {t.outcome ?? '—'}</span>
                  {t.pct != null && (
                    <span style={{ color: t.pct > 0 ? T.green : T.red, fontFamily: T.font }}>
                      {t.pct > 0 ? '+' : ''}{t.pct.toFixed(1)}%
                    </span>
                  )}
                </div>
              ))}
            </div>
          )}

          {g.n_live_total === 0 && (
            <div style={{ padding: '16px 0', textAlign: 'center', color: T.dim, fontSize: 11 }}>
              No live trades yet — waiting for the first signal to fire
            </div>
          )}
        </div>
      )}
    </div>
  )
}

// ─── Main panel ───────────────────────────────────────────────────────────────

export function LiveTrackPanel({ onReResearch }: {
  onReResearch?: (genome_id: string, genome_name: string) => void
}) {
  const [data, setData] = useState<DriftResponse | null>(null)
  const [err, setErr] = useState('')
  const [loading, setLoading] = useState(false)
  const [lastRefresh, setLastRefresh] = useState<Date | null>(null)

  const refresh = useCallback(async (silent = false) => {
    if (!silent) setLoading(true)
    setErr('')
    try {
      const r = await fetch(apiUrl('/api/backtest/drift'))
      if (!r.ok) throw new Error('Failed to load drift data')
      const d = await r.json()
      setData(d)
      setLastRefresh(new Date())
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e))
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    refresh()
    const interval = setInterval(() => refresh(true), 30000)
    return () => clearInterval(interval)
  }, [refresh])

  async function pauseGenome(id: string) {
    await fetch(apiUrl(`/api/backtest/drift/${id}/pause`), { method: 'POST' })
    refresh(true)
  }
  async function unpauseGenome(id: string) {
    await fetch(apiUrl(`/api/backtest/drift/${id}/unpause`), { method: 'POST' })
    refresh(true)
  }

  const genomes = data?.genomes ?? []

  return (
    <div style={{ display: 'grid', gap: 10 }}>
      {/* Header */}
      <div style={{
        background: `linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`,
        border: `1px solid ${T.border}`, borderRadius: 10, padding: '12px 18px',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
          <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1 }}>
            📡 LIVE TRACK — STRATEGY GENOME DRIFT MONITOR
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            {lastRefresh && (
              <span style={{ fontSize: 9, color: T.dim }}>
                refreshed {lastRefresh.toLocaleTimeString()}
              </span>
            )}
            <button onClick={() => refresh()} disabled={loading}
              style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 6, color: T.muted, padding: '4px 12px', fontSize: 9, cursor: 'pointer', fontFamily: T.font }}>
              {loading ? '⏳' : '↺'} Refresh
            </button>
          </div>
        </div>
        <div style={{ height: 1, background: T.border, marginBottom: 10 }} />
        {/* Summary pills */}
        {data && (
          <div style={{ display: 'flex', gap: 8 }}>
            <div style={{ background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 6, padding: '6px 12px', fontSize: 10 }}>
              <span style={{ color: T.dim }}>Total: </span>
              <span style={{ color: T.txt, fontWeight: 700 }}>{data.total}</span>
            </div>
            <div style={{ background: `${T.green}11`, border: `1px solid ${T.green}33`, borderRadius: 6, padding: '6px 12px', fontSize: 10 }}>
              <span style={{ color: T.dim }}>OK: </span>
              <span style={{ color: T.green, fontWeight: 700 }}>{data.ok_count}</span>
            </div>
            {data.warning_count > 0 && (
              <div style={{ background: `${T.amber}11`, border: `1px solid ${T.amber}33`, borderRadius: 6, padding: '6px 12px', fontSize: 10 }}>
                <span style={{ color: T.dim }}>Warning: </span>
                <span style={{ color: T.amber, fontWeight: 700 }}>{data.warning_count}</span>
              </div>
            )}
            {data.critical_count > 0 && (
              <div style={{ background: `${T.red}11`, border: `1px solid ${T.red}33`, borderRadius: 6, padding: '6px 12px', fontSize: 10 }}>
                <span style={{ color: T.dim }}>Critical: </span>
                <span style={{ color: T.red, fontWeight: 700 }}>{data.critical_count}</span>
              </div>
            )}
          </div>
        )}
      </div>

      {err && (
        <div style={{ background: '#200d0d', border: `1px solid ${T.red}44`, borderRadius: 8, padding: '10px 14px', color: T.red, fontSize: 11 }}>
          {'✗ '}{err}
        </div>
      )}

      {!loading && genomes.length === 0 && !err && (
        <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 10, padding: 48, textAlign: 'center', color: T.dim }}>
          <div style={{ fontSize: 40, marginBottom: 12 }}>📡</div>
          <div style={{ fontSize: 14, color: T.muted, fontWeight: 700 }}>No onboarded strategies yet</div>
          <div style={{ fontSize: 10, marginTop: 8 }}>
            Validate a strategy to get a Confidence Score ≥ 70, then click Onboard. Live tracking starts immediately.
          </div>
        </div>
      )}

      {genomes.map(g => (
        <GenomeCard
          key={g.genome_id}
          g={g}
          onPause={pauseGenome}
          onUnpause={unpauseGenome}
          onReResearch={onReResearch ?? (() => {})}
        />
      ))}
    </div>
  )
}

export default LiveTrackPanel
