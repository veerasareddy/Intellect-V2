/**
 * DnaPanel — Discretionary Edge DNA fingerprint
 *
 * Mines the trader's manual trade log to surface what features distinguished
 * real wins from real losses. The trader's own edge codified.
 */

import { useEffect, useState } from 'react'
import { apiUrl } from '../../config'

const T = {
  bgPage: '#0f172a', bgDeep: '#0b1120', bgPanel: '#131a2b', bgAlt: '#0d1220',
  border: '#1e293b', borderDim: '#141c2e',
  gold: '#c9a84c', goldDim: '#c9a84c44',
  amber: '#f59e0b', green: '#4ade80', cyan: '#22d3ee', red: '#f87171',
  muted: '#94a3b8', dim: '#64748b', txt: '#e2e8f0',
  font: "'SF Mono','Fira Code','Consolas',monospace",
}

interface DnaPattern {
  rank: number
  pattern: string[]
  n_total: number
  n_wins: number
  win_rate: number
  lift_vs_baseline: number
  direction_split: Record<string, number>
  avg_opt_pct: number
}

interface DnaResult {
  n_trades: number
  n_wins: number
  n_losses: number
  baseline_win_rate: number
  baseline_avg_opt_pct: number
  feature_frequencies: Record<string, { n: number; wins: number; win_rate: number; lift: number }>
  top_patterns: DnaPattern[]
  failure_patterns: DnaPattern[]
}

interface DnaStatus {
  available: boolean
  path?: string
  n_rows: number
  error?: string
}

function StatBox({ label, value, color, sub }: { label: string; value: string; color: string; sub?: string }) {
  return (
    <div style={{ background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 14px', flex: 1 }}>
      <div style={{ fontSize: 9, color: T.dim, marginBottom: 3 }}>{label}</div>
      <div style={{ fontSize: 20, fontWeight: 800, color, fontFamily: T.font }}>{value}</div>
      {sub && <div style={{ fontSize: 9, color: T.muted, marginTop: 2 }}>{sub}</div>}
    </div>
  )
}

function liftColor(lift: number): string {
  if (lift >= 10) return T.green
  if (lift >= 0) return T.cyan
  if (lift >= -10) return T.amber
  return T.red
}

function PatternRow({ p, baseline }: { p: DnaPattern; baseline: number }) {
  const isWin = p.win_rate >= baseline
  const wrCol = isWin ? T.green : T.red
  return (
    <tr style={{ borderTop: `1px solid ${T.borderDim}` }}>
      <td style={{ padding: '8px 6px', fontSize: 10, color: T.dim, width: 30 }}>#{p.rank}</td>
      <td style={{ padding: '8px 6px' }}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
          {p.pattern.map(f => (
            <span key={f} style={{
              background: T.bgDeep, border: `1px solid ${T.border}`,
              borderRadius: 4, padding: '2px 7px',
              fontSize: 9, color: f.startsWith('direction_') ? T.gold : T.txt,
            }}>{f}</span>
          ))}
        </div>
      </td>
      <td style={{ padding: '8px 6px', textAlign: 'right', fontSize: 11, color: T.muted, width: 60 }}>{p.n_total}</td>
      <td style={{ padding: '8px 6px', textAlign: 'right', fontSize: 11, fontWeight: 700, color: wrCol, width: 70 }}>
        {p.win_rate.toFixed(1)}%
      </td>
      <td style={{ padding: '8px 6px', textAlign: 'right', fontSize: 11, fontWeight: 700, color: liftColor(p.lift_vs_baseline), width: 70 }}>
        {p.lift_vs_baseline >= 0 ? '+' : ''}{p.lift_vs_baseline.toFixed(1)}pp
      </td>
      <td style={{ padding: '8px 6px', textAlign: 'right', fontSize: 11, color: T.amber, width: 70 }}>
        {p.avg_opt_pct >= 0 ? '+' : ''}{p.avg_opt_pct.toFixed(0)}%
      </td>
    </tr>
  )
}

export function DnaPanel() {
  const [status, setStatus] = useState<DnaStatus | null>(null)
  const [data, setData] = useState<DnaResult | null>(null)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState('')

  useEffect(() => {
    fetch(apiUrl('/api/backtest/dna/status')).then(r => r.json()).then(setStatus).catch(() => {})
  }, [])

  async function run() {
    setBusy(true); setErr('')
    try {
      const r = await fetch(apiUrl('/api/backtest/dna/extract'), { method: 'POST' })
      if (!r.ok) {
        const e = await r.json().catch(() => ({ detail: 'Failed' }))
        throw new Error(e.detail || 'DNA extraction failed')
      }
      setData(await r.json())
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e))
    } finally { setBusy(false) }
  }

  return (
    <div style={{ display: 'grid', gap: 10 }}>
      <div style={{
        background: `linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`,
        border: `1px solid ${T.border}`, borderRadius: 10, padding: '14px 18px',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
          <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1 }}>
            🧬 DISCRETIONARY EDGE DNA
          </div>
          <div style={{ fontSize: 9, color: T.dim }}>
            {status?.available
              ? `${status.n_rows} manual trades · data/manual_trades.csv`
              : '⚠ data/manual_trades.csv not found'}
          </div>
        </div>
        <div style={{ height: 1, background: T.border, marginBottom: 12 }} />
        <div style={{ fontSize: 11, color: T.muted, marginBottom: 12, lineHeight: 1.6 }}>
          Mines your manual trade log and surfaces which contextual features
          separated YOUR wins from YOUR losses. The same edge the AI Discovery
          uses, but verified against your own decision-making.
        </div>
        <button
          onClick={run}
          disabled={busy || !status?.available}
          style={{
            background: status?.available
              ? `linear-gradient(135deg,${T.gold},${T.amber})`
              : T.bgPanel,
            border: 'none', borderRadius: 8,
            color: status?.available ? '#0f172a' : T.dim,
            padding: '8px 22px', fontSize: 11, fontWeight: 800,
            cursor: status?.available && !busy ? 'pointer' : 'default',
            opacity: status?.available && !busy ? 1 : 0.5,
            fontFamily: T.font,
          }}
        >
          {busy ? '⏳ Mining patterns…' : '▶ Extract DNA'}
        </button>
      </div>

      {err && (
        <div style={{
          background: '#200d0d', border: `1px solid ${T.red}44`,
          borderRadius: 8, padding: '10px 14px', color: T.red, fontSize: 11,
        }}>
          {'✗ '}{err}
        </div>
      )}

      {data && (
        <>
          {/* Hero stats */}
          <div style={{ display: 'flex', gap: 8 }}>
            <StatBox label="MANUAL TRADES" value={String(data.n_trades)} color={T.cyan} />
            <StatBox label="WINS" value={String(data.n_wins)} color={T.green} />
            <StatBox label="LOSSES" value={String(data.n_losses)} color={T.red} />
            <StatBox
              label="BASELINE WR"
              value={`${data.baseline_win_rate.toFixed(1)}%`}
              color={T.gold}
              sub="your own discretionary edge"
            />
            <StatBox
              label="AVG OPTION PROFIT"
              value={`${data.baseline_avg_opt_pct >= 0 ? '+' : ''}${data.baseline_avg_opt_pct.toFixed(1)}%`}
              color={T.amber}
              sub="across all manual trades"
            />
          </div>

          {/* Winning patterns */}
          <div style={{
            background: T.bgPanel, border: `1px solid ${T.green}44`,
            borderRadius: 10, padding: '14px 18px',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
              <div style={{ fontSize: 10, color: T.green, fontWeight: 700, letterSpacing: 1 }}>
                🏆 WINNING PATTERNS — features that lifted YOUR win rate
              </div>
              <div style={{ fontSize: 9, color: T.dim }}>top {data.top_patterns.length} sorted by lift</div>
            </div>
            <div style={{ height: 1, background: T.border, marginBottom: 8 }} />
            <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: T.font }}>
              <thead>
                <tr>
                  {['#', 'PATTERN (AND logic)', 'N', 'WR', 'LIFT', 'AVG OPT'].map(h => (
                    <th key={h} style={{
                      textAlign: h === 'PATTERN (AND logic)' ? 'left' : 'right',
                      fontSize: 8, color: T.dim, padding: '4px 6px',
                    }}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {data.top_patterns.map(p => <PatternRow key={p.rank} p={p} baseline={data.baseline_win_rate} />)}
                {data.top_patterns.length === 0 && (
                  <tr><td colSpan={6} style={{ padding: 16, textAlign: 'center', color: T.dim, fontSize: 11 }}>
                    No patterns met the lift threshold (≥ 5pp above baseline)
                  </td></tr>
                )}
              </tbody>
            </table>
          </div>

          {/* Failure patterns */}
          <div style={{
            background: T.bgPanel, border: `1px solid ${T.red}44`,
            borderRadius: 10, padding: '14px 18px',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
              <div style={{ fontSize: 10, color: T.red, fontWeight: 700, letterSpacing: 1 }}>
                ⛔ FAILURE PATTERNS — contexts where YOU consistently lost
              </div>
              <div style={{ fontSize: 9, color: T.dim }}>{data.failure_patterns.length} patterns</div>
            </div>
            <div style={{ height: 1, background: T.border, marginBottom: 8 }} />
            <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: T.font }}>
              <thead>
                <tr>
                  {['#', 'PATTERN', 'N', 'WR', 'LIFT', 'AVG OPT'].map(h => (
                    <th key={h} style={{
                      textAlign: h === 'PATTERN' ? 'left' : 'right',
                      fontSize: 8, color: T.dim, padding: '4px 6px',
                    }}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {data.failure_patterns.map(p => <PatternRow key={p.rank} p={p} baseline={data.baseline_win_rate} />)}
                {data.failure_patterns.length === 0 && (
                  <tr><td colSpan={6} style={{ padding: 16, textAlign: 'center', color: T.dim, fontSize: 11 }}>
                    No persistent failure patterns found
                  </td></tr>
                )}
              </tbody>
            </table>
          </div>

          {/* Single-feature frequencies */}
          <div style={{
            background: T.bgPanel, border: `1px solid ${T.border}`,
            borderRadius: 10, padding: '14px 18px',
          }}>
            <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1, marginBottom: 8 }}>
              📊 PER-FEATURE WIN RATES — single-feature edge map
            </div>
            <div style={{ height: 1, background: T.border, marginBottom: 12 }} />
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 6 }}>
              {Object.entries(data.feature_frequencies)
                .sort(([, a], [, b]) => b.lift - a.lift)
                .map(([f, v]) => (
                  <div key={f} style={{
                    background: T.bgDeep, border: `1px solid ${T.border}`,
                    borderRadius: 6, padding: '6px 10px',
                    display: 'flex', alignItems: 'center', justifyContent: 'space-between',
                  }}>
                    <span style={{ fontSize: 10, color: T.txt }}>{f}</span>
                    <div style={{ display: 'flex', gap: 8, fontSize: 10 }}>
                      <span style={{ color: T.dim }}>n={v.n}</span>
                      <span style={{ color: v.win_rate >= data.baseline_win_rate ? T.green : T.red, fontWeight: 700 }}>
                        {v.win_rate.toFixed(0)}%
                      </span>
                      <span style={{ color: liftColor(v.lift), fontWeight: 700 }}>
                        {v.lift >= 0 ? '+' : ''}{v.lift.toFixed(1)}pp
                      </span>
                    </div>
                  </div>
                ))}
            </div>
          </div>
        </>
      )}
    </div>
  )
}

export default DnaPanel
