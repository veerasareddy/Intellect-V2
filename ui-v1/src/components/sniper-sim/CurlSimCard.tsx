/**
 * CurlSimCard — One-click backtest for ES_512_CURL elite strategy.
 *
 * Calls /api/curl-sim/run, displays:
 *   • Layer-by-layer funnel
 *   • Outcome breakdown (target hit, breakeven lock, outlier)
 *   • Trades/week, WR, time-to-profit
 *   • WM235K replay result
 */
import { useState } from 'react'

interface CurlSimSummary {
  trades_per_week: number
  trades_per_rth_day: number
  win_rate_pct: number
  loss_rate_pct: number
  total_trades: number
  wins: number
  be_locks: number
  outliers: number
  avg_time_to_target_min: number
  strategy_confirm_ms: number  // HunterLoop retired — was avg_hunter_wait_bars
  layer_funnel: {
    layer1_2_scanner_gate: number
    layer3_veera_rules: number
    // layer4_5_hunter_loop removed — HunterLoop retired
  }
  wm235k_completed: boolean
  wm235k_calendar_weeks: number | null
  wm235k_final_capital: number
}

interface CurlSimResponse {
  status: string
  elapsed_seconds: number
  summary: CurlSimSummary
  full_result?: {
    stats: Record<string, number>
    layer_funnel: Record<string, number>
    wm_replay: {
      completed: boolean
      n_trades: number
      final_capital: number
      log: Array<{
        ts: string
        week: number
        side: string
        outcome: string
        bet: number
        pnl_dollars: number
        capital_after: number
      }>
    }
  }
}

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

export function CurlSimCard() {
  const [running, setRunning] = useState(false)
  const [data, setData] = useState<CurlSimResponse | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [showLog, setShowLog] = useState(false)

  const runBacktest = async () => {
    setRunning(true)
    setError(null)
    try {
      const r = await fetch('/api/curl-sim/run', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ start_date: '2024-04-01', end_date: '2026-04-30' }),
      })
      if (!r.ok) {
        const text = await r.text()
        setError(`Server error ${r.status}: ${text.slice(0, 300)}`)
        return
      }
      const json = await r.json()
      if (json.status === 'ok' || json.status === 'from_disk') {
        setData(json)
      } else {
        setError(json.summary?.error || `Backtest failed (status: ${json.status})`)
      }
    } catch (e: unknown) {
      const msg = e instanceof Error ? e.message : String(e)
      setError(`Could not reach backend: ${msg}. Make sure the system is running and has been restarted after today's code changes.`)
    } finally {
      setRunning(false)
    }
  }

  const s = data?.summary

  return (
    <div style={{
      border: '1px solid #7c3aed66',
      background: 'linear-gradient(135deg,#1a0f2e 0%,#0a0816 100%)',
      borderRadius: 12, padding: 16, marginBottom: 16, fontFamily: MONO,
      boxShadow: '0 0 16px #7c3aed22',
    }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
        <div>
          <div style={{ fontSize: 13, fontWeight: 800, color: '#a78bfa', letterSpacing: 1.2 }}>
            💎 ES 5/12 EMA CURL — Elite Strategy Backtest
          </div>
          <div style={{ fontSize: 10, color: '#94a3b8', marginTop: 3 }}>
            5-layer entry stack: scanner gate → veera rules → strategy confirmation
          </div>
        </div>
        <button onClick={runBacktest} disabled={running}
          style={{
            padding: '8px 18px', borderRadius: 8, fontSize: 12, fontWeight: 700,
            cursor: running ? 'not-allowed' : 'pointer', border: 'none',
            background: running
              ? 'linear-gradient(135deg,#1e293b,#0f172a)'
              : 'linear-gradient(135deg,#a78bfa,#7c3aed)',
            color: running ? '#94a3b8' : '#fff',
            boxShadow: running ? 'none' : '0 0 12px #a78bfa44',
            fontFamily: 'inherit',
          }}>
          {running ? '⏳ Running…' : '▶ Run 2-Year Backtest'}
        </button>
      </div>

      {error && (
        <div style={{
          padding: '10px 12px', borderRadius: 8,
          background: '#3b0a0a', border: '1px solid #f87171',
          color: '#fca5a5', fontSize: 11,
        }}>
          ❌ {error}
        </div>
      )}

      {s && (
        <>
          {/* Headline metrics */}
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 10, marginBottom: 12 }}>
            <Metric label="WIN RATE" value={`${s.win_rate_pct.toFixed(1)}%`} accent="green" />
            <Metric label="TRADES/WEEK" value={s.trades_per_week.toFixed(1)} accent="purple" />
            <Metric label="TIME TO 50%" value={`${s.avg_time_to_target_min.toFixed(1)} min`} accent="amber" />
            <Metric label="CONFIRM" value="Instant" accent="cyan" />
          </div>

          {/* Layer funnel */}
          <div style={{ marginBottom: 12 }}>
            <div style={{ fontSize: 10, color: '#a78bfa', fontWeight: 700, marginBottom: 6, letterSpacing: 1 }}>
              ENTRY FUNNEL — How signals flow through the entry stack
            </div>
            <FunnelStage label="Layer 1+2: Scanner gate (Morning + VIX 16-25)"
              n={s.layer_funnel.layer1_2_scanner_gate} max={s.layer_funnel.layer1_2_scanner_gate} />
            <FunnelStage label="Layer 3: Veera rules (ES_5_12 + MACD)"
              n={s.layer_funnel.layer3_veera_rules} max={s.layer_funnel.layer1_2_scanner_gate} />
          </div>

          {/* Outcome breakdown */}
          <div style={{ marginBottom: 12 }}>
            <div style={{ fontSize: 10, color: '#a78bfa', fontWeight: 700, marginBottom: 6, letterSpacing: 1 }}>
              OUTCOME BREAKDOWN ({s.total_trades} trades over 2 years)
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 8 }}>
              <Outcome label="Target hit (50%)" value={s.wins} pct={s.wins/s.total_trades*100} color="#4ade80" />
              <Outcome label="Breakeven lock (~30%)" value={s.be_locks} pct={s.be_locks/s.total_trades*100} color="#fbbf24" />
              <Outcome label="Outlier stop (-16%)" value={s.outliers} pct={s.outliers/s.total_trades*100} color="#f87171" />
            </div>
          </div>

          {/* WM235K replay */}
          <div style={{
            padding: 10, borderRadius: 8,
            background: s.wm235k_completed ? 'rgba(74,222,128,0.08)' : 'rgba(248,113,113,0.06)',
            border: `1px solid ${s.wm235k_completed ? '#4ade8055' : '#f8717155'}`,
          }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
              <span style={{ fontSize: 10, color: '#a78bfa', fontWeight: 700, letterSpacing: 1 }}>
                💰 WM235K REPLAY
              </span>
              <span style={{ fontSize: 11, fontWeight: 800, color: s.wm235k_completed ? '#4ade80' : '#f87171' }}>
                {s.wm235k_completed ? '✅ COMPLETED' : '⚠️ INCOMPLETE'}
              </span>
            </div>
            <div style={{ display: 'flex', gap: 16, fontSize: 11, color: '#cbd5e1' }}>
              <span>Final capital: <strong style={{ color: '#4ade80' }}>${s.wm235k_final_capital.toLocaleString()}</strong></span>
              {s.wm235k_calendar_weeks && (
                <span>Calendar weeks: <strong style={{ color: '#fbbf24' }}>{s.wm235k_calendar_weeks}</strong></span>
              )}
              {data?.elapsed_seconds && (
                <span style={{ marginLeft: 'auto', color: '#64748b', fontSize: 10 }}>
                  ran in {data.elapsed_seconds.toFixed(1)}s
                </span>
              )}
            </div>
          </div>

          {/* Trade log toggle */}
          {data?.full_result?.wm_replay?.log && (
            <button onClick={() => setShowLog(!showLog)}
              style={{
                marginTop: 10, padding: '4px 10px', borderRadius: 6,
                background: 'transparent', border: '1px solid #475569',
                color: '#94a3b8', fontSize: 10, cursor: 'pointer', fontFamily: 'inherit',
              }}>
              {showLog ? '▴ Hide' : '▾ Show'} trade log ({data.full_result.wm_replay.log.length} trades)
            </button>
          )}

          {showLog && data?.full_result?.wm_replay?.log && (
            <div style={{ marginTop: 8, maxHeight: 280, overflowY: 'auto', border: '1px solid #1e293b', borderRadius: 8 }}>
              <table style={{ width: '100%', fontSize: 10, borderCollapse: 'collapse' }}>
                <thead>
                  <tr style={{ background: '#0f172a', position: 'sticky', top: 0 }}>
                    <th style={{ padding: 6, textAlign: 'left', color: '#a78bfa' }}>Time</th>
                    <th style={{ padding: 6, color: '#a78bfa' }}>Wk</th>
                    <th style={{ padding: 6, color: '#a78bfa' }}>Side</th>
                    <th style={{ padding: 6, color: '#a78bfa' }}>Outcome</th>
                    <th style={{ padding: 6, textAlign: 'right', color: '#a78bfa' }}>P&amp;L</th>
                    <th style={{ padding: 6, textAlign: 'right', color: '#a78bfa' }}>Capital</th>
                  </tr>
                </thead>
                <tbody>
                  {data.full_result.wm_replay.log.slice(0, 100).map((t, i) => {
                    const isWin = t.pnl_dollars > 0
                    return (
                      <tr key={i} style={{ borderTop: '1px solid #1e293b' }}>
                        <td style={{ padding: 5, color: '#94a3b8', fontFamily: MONO }}>{t.ts.slice(5, 16)}</td>
                        <td style={{ padding: 5, textAlign: 'center', color: '#cbd5e1' }}>{t.week}</td>
                        <td style={{ padding: 5, textAlign: 'center', color: t.side === 'CALL' ? '#4ade80' : '#f87171', fontWeight: 700 }}>{t.side}</td>
                        <td style={{ padding: 5, textAlign: 'center', color: '#cbd5e1' }}>{t.outcome}</td>
                        <td style={{ padding: 5, textAlign: 'right', color: isWin ? '#4ade80' : '#f87171', fontWeight: 700 }}>
                          {isWin ? '+' : ''}${t.pnl_dollars.toFixed(0)}
                        </td>
                        <td style={{ padding: 5, textAlign: 'right', color: '#fbbf24', fontWeight: 700 }}>
                          ${t.capital_after.toLocaleString()}
                        </td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}

      {!data && !running && !error && (
        <div style={{ fontSize: 11, color: '#64748b', padding: '8px 0' }}>
          Click "Run 2-Year Backtest" to test the strategy against 2 years of real ES data.
          The system simulates every 5/12 EMA curl, applies the live entry stack, and reports
          win rate, trade frequency, and WM235K progression.
        </div>
      )}
    </div>
  )
}

function Metric({ label, value, accent }: { label: string; value: string; accent: string }) {
  const colors: Record<string, string> = {
    green: '#4ade80', purple: '#a78bfa', amber: '#fbbf24', cyan: '#22d3ee',
  }
  const c = colors[accent] || '#cbd5e1'
  return (
    <div style={{ background: '#0a0816', border: `1px solid ${c}33`, borderRadius: 8, padding: 10 }}>
      <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: 1.2 }}>{label}</div>
      <div style={{ fontSize: 18, color: c, fontWeight: 800, marginTop: 3 }}>{value}</div>
    </div>
  )
}

function FunnelStage({ label, n, max }: { label: string; n: number; max: number }) {
  const pct = max > 0 ? (n / max) * 100 : 0
  return (
    <div style={{ marginBottom: 4 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10 }}>
        <span style={{ color: '#cbd5e1' }}>{label}</span>
        <span style={{ color: '#a78bfa', fontWeight: 700 }}>{n} ({pct.toFixed(1)}%)</span>
      </div>
      <div style={{ height: 4, background: '#1e293b', borderRadius: 2, overflow: 'hidden' }}>
        <div style={{
          height: '100%', width: `${pct}%`,
          background: 'linear-gradient(90deg,#a78bfa,#7c3aed)',
          borderRadius: 2, transition: 'width 0.4s',
        }} />
      </div>
    </div>
  )
}

function Outcome({ label, value, pct, color }: { label: string; value: number; pct: number; color: string }) {
  return (
    <div style={{ background: '#0a0816', border: `1px solid ${color}44`, borderRadius: 6, padding: '6px 10px' }}>
      <div style={{ fontSize: 8, color: '#94a3b8', fontWeight: 700, letterSpacing: 1 }}>{label}</div>
      <div style={{ display: 'flex', alignItems: 'baseline', gap: 6, marginTop: 2 }}>
        <span style={{ fontSize: 14, fontWeight: 800, color }}>{value}</span>
        <span style={{ fontSize: 10, color: '#64748b' }}>({pct.toFixed(1)}%)</span>
      </div>
    </div>
  )
}
