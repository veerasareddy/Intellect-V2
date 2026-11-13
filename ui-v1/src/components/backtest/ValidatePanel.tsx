/**
 * ValidatePanel — The "Prove" stage of the Veera Elite pipeline.
 *
 * Shows:
 *   • Confidence Score (0-100) as a prominent gold gauge — the headline number
 *   • 8-gate breakdown table with sub-scores and thresholds
 *   • Walk-forward train vs OOS comparison
 *   • Monte Carlo bootstrap distribution (5/50/95 percentile)
 *   • Regime breakdown — WR per regime
 *   • Failure block toggle panel — see which blocks are firing
 *   • Onboard button — gated on confidence ≥ 70
 *
 * Matches Wealth Tracker design language: navy + gold + monospace.
 */

import { useEffect, useState } from 'react'
import { apiUrl } from '../../config'

const T = {
  bgPage:   '#0f172a',
  bgDeep:   '#0b1120',
  bgPanel:  '#131a2b',
  bgAlt:    '#0d1220',
  border:   '#1e293b',
  borderDim:'#141c2e',
  gold:     '#c9a84c',
  goldDim:  '#c9a84c44',
  amber:    '#f59e0b',
  green:    '#4ade80',
  cyan:     '#22d3ee',
  red:      '#f87171',
  muted:    '#94a3b8',
  dim:      '#64748b',
  darker:   '#475569',
  darkest:  '#334155',
  txt:      '#e2e8f0',
  font:     "'SF Mono','Fira Code','Consolas',monospace",
}

// ─── Types ───────────────────────────────────────────────────────────────────

interface Gate {
  label: string
  value: unknown
  threshold_full: unknown
  threshold_zero: unknown
  score: number
}

interface ConfidenceResult {
  score: number
  verdict: 'ELITE' | 'STRONG' | 'PROVISIONAL' | 'REJECT'
  gates: Record<string, Gate>
  walk_forward: { train_n?:number; train_win_rate?:number; oos_n?:number; oos_win_rate?:number; drift_pp?:number; verdict?:string }
  monte_carlo:  { runs?:number; n_per_run?:number; median_wr?:number; p5_wr?:number; p95_wr?:number; ci_lower_5pct?:number; full_distribution?:number[] }
}

interface FailureBlockDef { block_id: string; description: string; default_enabled: boolean }

interface TradeRow {
  scanner_name: string
  direction: string
  entry_time: string
  outcome: 'win'|'loss'|'scratch'
  option_profit_est: number
  move_pct: number
  regime?: string
}

interface ValidateInputs {
  trades?: TradeRow[]
  win_rate?: number
  occurrences?: number
  wealth_flows?: Record<string, string>
  max_drawdown_pct?: number
  avg_option_profit?: number
  walk_forward_oos?: number
  monte_carlo_5pct?: number
  regime_breakdown?: Record<string, { n: number; win_rate: number }>
  scanner_patterns_call?: string[]
  scanner_patterns_put?: string[]
  veera_rules_enabled?: string[]
  failure_blocks_enabled?: string[]
  custom_rule_set?: Record<string, unknown>
  discovered_via?: string
  seed?: string
  target_pct?: number
  stop_pct?: number
  wealth_model?: string
  train_end_date?: string
  wm_weeks_completed?: number
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

function verdictColor(v: string): string {
  if (v === 'ELITE') return T.amber
  if (v === 'STRONG') return T.green
  if (v === 'PROVISIONAL') return T.cyan
  return T.red
}
function verdictBg(v: string): string {
  if (v === 'ELITE') return `${T.amber}1f`
  if (v === 'STRONG') return `${T.green}1f`
  if (v === 'PROVISIONAL') return `${T.cyan}1f`
  return `${T.red}1f`
}
function scoreColor(s: number): string {
  if (s >= 85) return T.amber
  if (s >= 70) return T.green
  if (s >= 55) return T.cyan
  return T.red
}

// ─── Confidence Gauge — circular dial like Wealth Sim ───────────────────────

function ConfidenceGauge({ score, verdict }: { score: number; verdict: string }) {
  const r = 76, c = 2 * Math.PI * r
  const dash = (score / 100) * c
  const col = verdictColor(verdict)
  return (
    <div style={{ position:'relative', width:200, height:200, flexShrink:0 }}>
      <svg width={200} height={200} viewBox="0 0 200 200">
        <defs>
          <linearGradient id="conf-grad" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor={col} stopOpacity={0.85} />
            <stop offset="100%" stopColor={col} stopOpacity={1} />
          </linearGradient>
        </defs>
        <circle cx={100} cy={100} r={r} fill="none" stroke={T.border} strokeWidth={10} />
        <circle cx={100} cy={100} r={r} fill="none" stroke="url(#conf-grad)"
                strokeWidth={10} strokeDasharray={`${dash} ${c}`}
                strokeLinecap="round" transform="rotate(-90 100 100)" />
      </svg>
      <div style={{ position:'absolute', inset:0, display:'flex', flexDirection:'column',
                    alignItems:'center', justifyContent:'center' }}>
        <div style={{ fontSize:36, fontWeight:800, color:col, fontFamily:T.font, lineHeight:1 }}>
          {score.toFixed(0)}
        </div>
        <div style={{ fontSize:9, color:T.dim, marginTop:2 }}>CONFIDENCE</div>
        <div style={{ fontSize:11, fontWeight:700, color:col, marginTop:4, letterSpacing:1 }}>
          {verdict}
        </div>
      </div>
    </div>
  )
}

// ─── Gate Row ────────────────────────────────────────────────────────────────

function GateRow({ idx, gate, suffix }: { idx: number; gate: Gate; suffix?: string }) {
  const fillW = `${gate.score}%`
  const col = scoreColor(gate.score)
  const valStr = (() => {
    if (gate.value == null) return '—'
    if (typeof gate.value === 'object') {
      // Wealth flow object
      const obj = gate.value as Record<string, string>
      const pieces = Object.entries(obj).map(([k, v]) => `${k}: ${v}`)
      if (pieces.length && pieces.length <= 3) return pieces.join(' · ')
      return `${pieces.length} entries`
    }
    return String(gate.value)
  })()
  return (
    <tr style={{ borderTop:`1px solid ${T.borderDim}` }}>
      <td style={{ padding:'10px 8px', color:T.dim, fontSize:10, width:30 }}>{idx}</td>
      <td style={{ padding:'10px 8px', color:T.txt, fontSize:11, fontWeight:600 }}>{gate.label}</td>
      <td style={{ padding:'10px 8px', color:col, fontSize:11, fontWeight:700, textAlign:'right' }}>
        {valStr}{suffix}
      </td>
      <td style={{ padding:'10px 8px', width:160 }}>
        <div style={{ background:T.bgDeep, height:6, borderRadius:3, overflow:'hidden', border:`1px solid ${T.border}` }}>
          <div style={{ height:'100%', width:fillW, background:`linear-gradient(90deg,${col}66,${col})`, transition:'width 0.4s' }} />
        </div>
      </td>
      <td style={{ padding:'10px 8px', color:col, fontSize:11, fontWeight:700, width:60, textAlign:'right' }}>
        {gate.score.toFixed(0)}
      </td>
    </tr>
  )
}

// ─── Walk-Forward Panel ──────────────────────────────────────────────────────

function WalkForwardPanel({ wf }: { wf: ConfidenceResult['walk_forward'] }) {
  if (!wf || wf.train_n == null) return null
  const trainWR = wf.train_win_rate ?? 0
  const oosWR   = wf.oos_win_rate ?? 0
  const drift   = wf.drift_pp ?? 0
  const verdict = wf.verdict ?? 'OK'
  return (
    <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
      <div style={{ display:'flex', alignItems:'center', justifyContent:'space-between', marginBottom:8 }}>
        <div>
          <div style={{ fontSize:10, color:T.gold, fontWeight:700, letterSpacing:1 }}>WALK-FORWARD — DOES IT WORK ON UNSEEN DATA?</div>
          <div style={{ fontSize:8, color:T.dim, marginTop:2 }}>Train = data the AI learned from · Out-of-Sample = data it never saw (the real test)</div>
        </div>
        <div style={{ fontSize:9, color: verdict==='OVERFIT'?T.red:T.green, fontWeight:700 }}>{verdict}</div>
      </div>
      <div style={{ height:1, background:T.border, marginBottom:12 }} />
      <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr 1fr', gap:8 }}>
        <div style={{ background:T.bgDeep, borderRadius:8, padding:'10px 12px' }}>
          <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>TRAINING PERIOD</div>
          <div style={{ fontSize:18, color:T.cyan, fontWeight:800 }}>{trainWR.toFixed(1)}%</div>
          <div style={{ fontSize:9, color:T.dim, marginTop:2 }}>{wf.train_n} trades</div>
        </div>
        <div style={{ background:T.bgDeep, borderRadius:8, padding:'10px 12px' }}>
          <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>REAL TEST (unseen data)</div>
          <div style={{ fontSize:18, color:scoreColor(oosWR>=80?100:oosWR>=70?75:0), fontWeight:800 }}>
            {oosWR.toFixed(1)}%
          </div>
          <div style={{ fontSize:9, color:T.dim, marginTop:2 }}>{wf.oos_n} trades</div>
        </div>
        <div style={{ background:T.bgDeep, borderRadius:8, padding:'10px 12px' }}>
          <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>DEGRADATION</div>
          <div style={{ fontSize:18, color:Math.abs(drift)>5?T.red:T.green, fontWeight:800 }}>
            {drift>=0?'+':''}{drift.toFixed(1)}%
          </div>
          <div style={{ fontSize:9, color:T.dim, marginTop:2 }}>train vs real test</div>
        </div>
      </div>
    </div>
  )
}

// ─── Monte Carlo Panel ───────────────────────────────────────────────────────

function MonteCarloPanel({ mc }: { mc: ConfidenceResult['monte_carlo'] }) {
  if (!mc || mc.runs == null) return null
  // Build a small histogram from full_distribution
  const bins = 40
  const dist = mc.full_distribution ?? []
  const minV = Math.min(...dist, 0)
  const maxV = Math.max(...dist, 100)
  const range = maxV - minV || 1
  const counts = new Array(bins).fill(0)
  dist.forEach(v => {
    const idx = Math.min(bins-1, Math.max(0, Math.floor((v - minV) / range * bins)))
    counts[idx] += 1
  })
  const maxC = Math.max(...counts, 1)
  return (
    <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
      <div style={{ display:'flex', alignItems:'center', justifyContent:'space-between', marginBottom:8 }}>
        <div>
          <div style={{ fontSize:10, color:T.gold, fontWeight:700, letterSpacing:1 }}>STRESS TEST — 1,000 RANDOM SCENARIOS</div>
          <div style={{ fontSize:8, color:T.dim, marginTop:2 }}>Shuffles your trades 1,000 times — shows the worst, typical, and best outcomes</div>
        </div>
        <div style={{ fontSize:9, color:T.dim }}>{mc.runs?.toLocaleString()} simulations</div>
      </div>
      <div style={{ height:1, background:T.border, marginBottom:12 }} />
      <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr 1fr', gap:8, marginBottom:12 }}>
        <div style={{ background:T.bgDeep, borderRadius:8, padding:'10px 12px', borderLeft:`3px solid ${T.red}88` }}>
          <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>WORST 5% SCENARIO</div>
          <div style={{ fontSize:18, color:T.red, fontWeight:800 }}>{mc.p5_wr?.toFixed(1)}%</div>
          <div style={{ fontSize:8, color:T.dim, marginTop:2 }}>win rate in bad luck</div>
        </div>
        <div style={{ background:T.bgDeep, borderRadius:8, padding:'10px 12px', borderLeft:`3px solid ${T.gold}` }}>
          <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>TYPICAL SCENARIO</div>
          <div style={{ fontSize:18, color:T.gold, fontWeight:800 }}>{mc.median_wr?.toFixed(1)}%</div>
          <div style={{ fontSize:8, color:T.dim, marginTop:2 }}>median win rate</div>
        </div>
        <div style={{ background:T.bgDeep, borderRadius:8, padding:'10px 12px', borderLeft:`3px solid ${T.green}88` }}>
          <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>BEST 95% SCENARIO</div>
          <div style={{ fontSize:18, color:T.green, fontWeight:800 }}>{mc.p95_wr?.toFixed(1)}%</div>
          <div style={{ fontSize:8, color:T.dim, marginTop:2 }}>win rate in good luck</div>
        </div>
      </div>
      <div style={{ display:'flex', alignItems:'flex-end', gap:1, height:60, background:T.bgDeep,
                    borderRadius:6, padding:6, border:`1px solid ${T.border}` }}>
        {counts.map((n, i) => (
          <div key={i} style={{
            flex:1, background:`${T.gold}88`,
            height: `${(n/maxC)*100}%`,
            minHeight: n>0?2:0,
            borderRadius:1,
          }} title={`bin ${i}: ${n}`} />
        ))}
      </div>
      <div style={{ display:'flex', justifyContent:'space-between', fontSize:8, color:T.dim, marginTop:4 }}>
        <span>{minV.toFixed(0)}%</span>
        <span>{((minV+maxV)/2).toFixed(0)}%</span>
        <span>{maxV.toFixed(0)}%</span>
      </div>
    </div>
  )
}

// ─── Regime Breakdown ────────────────────────────────────────────────────────

function RegimePanel({ regimes }: { regimes: Record<string, { n: number; win_rate: number }> }) {
  const entries = Object.entries(regimes || {}).filter(([_,v]) => v.n > 0)
  if (!entries.length) return null
  const sorted = entries.sort((a,b) => b[1].n - a[1].n)
  const totalN = sorted.reduce((a, [_,v]) => a + v.n, 0)
  return (
    <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
      <div style={{ display:'flex', alignItems:'center', justifyContent:'space-between', marginBottom:8 }}>
        <div style={{ fontSize:10, color:T.gold, fontWeight:700, letterSpacing:1 }}>REGIME BREAKDOWN</div>
        <div style={{ fontSize:9, color:T.dim }}>{totalN} signals across {sorted.length} regimes</div>
      </div>
      <div style={{ height:1, background:T.border, marginBottom:12 }} />
      <div style={{ display:'grid', gap:6 }}>
        {sorted.map(([name, v]) => {
          const pct = (v.n / totalN) * 100
          const wrCol = scoreColor(v.win_rate >= 80 ? 100 : v.win_rate >= 65 ? 75 : 30)
          return (
            <div key={name} style={{ display:'grid', gridTemplateColumns:'180px 1fr 70px 60px', gap:8, alignItems:'center' }}>
              <div style={{ fontSize:11, color:T.txt, fontWeight:600 }}>{name.replace(/_/g,' ')}</div>
              <div style={{ background:T.bgDeep, height:8, borderRadius:4, border:`1px solid ${T.border}`, overflow:'hidden' }}>
                <div style={{ width:`${pct}%`, height:'100%', background:`linear-gradient(90deg,${wrCol}66,${wrCol})` }} />
              </div>
              <div style={{ fontSize:11, color:wrCol, fontWeight:700, textAlign:'right' }}>{v.win_rate.toFixed(1)}%</div>
              <div style={{ fontSize:10, color:T.dim, textAlign:'right' }}>n={v.n}</div>
            </div>
          )
        })}
      </div>
    </div>
  )
}

// ─── Failure Blocks Panel ────────────────────────────────────────────────────

export function FailureBlocksPanel({
  enabled, onChange,
}: {
  enabled: Record<string, boolean>
  onChange: (id: string, val: boolean) => void
}) {
  const [blocks, setBlocks] = useState<FailureBlockDef[]>([])
  useEffect(() => {
    fetch(apiUrl('/api/backtest/failure-blocks'))
      .then(r => r.json())
      .then(d => setBlocks(d.blocks ?? []))
      .catch(() => {})
  }, [])
  return (
    <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
      <div style={{ display:'flex', alignItems:'center', justifyContent:'space-between', marginBottom:8 }}>
        <div style={{ fontSize:10, color:T.gold, fontWeight:700, letterSpacing:1 }}>FAILURE BLOCKS</div>
        <div style={{ fontSize:9, color:T.dim }}>derived from manual trade logs</div>
      </div>
      <div style={{ height:1, background:T.border, marginBottom:12 }} />
      <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:8 }}>
        {blocks.map(b => {
          const on = enabled[b.block_id] !== false
          return (
            <div key={b.block_id}
              onClick={() => onChange(b.block_id, !on)}
              style={{ background:T.bgDeep, border:`1px solid ${on?T.goldDim:T.border}`,
                       borderRadius:8, padding:'9px 11px', cursor:'pointer',
                       display:'flex', alignItems:'flex-start', gap:8 }}>
              <div style={{ width:16, height:16, borderRadius:3, marginTop:1,
                            border:`1px solid ${on?T.gold:T.darker}`,
                            background:on?T.gold:'transparent', flexShrink:0,
                            display:'flex', alignItems:'center', justifyContent:'center',
                            fontSize:10, color:'#0f172a', fontWeight:900 }}>
                {on ? '✓' : ''}
              </div>
              <div>
                <div style={{ fontSize:10, color:on?T.gold:T.muted, fontWeight:700 }}>{b.block_id}</div>
                <div style={{ fontSize:9, color:T.dim, marginTop:2 }}>{b.description}</div>
              </div>
            </div>
          )
        })}
      </div>
    </div>
  )
}

// ─── Onboard Section ─────────────────────────────────────────────────────────

function OnboardSection({
  result, inputs, onOnboarded,
}: {
  result: ConfidenceResult
  inputs: ValidateInputs
  onOnboarded: (genome: Record<string, unknown>) => void
}) {
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState('')
  const [ok, setOk] = useState<Record<string, unknown>|null>(null)
  const enabled = result.score >= 70

  async function onboard() {
    if (!name.trim()) { setErr('Give the strategy a name first'); return }
    setBusy(true); setErr(''); setOk(null)
    try {
      const summary = inputs.trades && inputs.trades.length > 0 ? {
        win_rate: inputs.win_rate ?? 0,
        occurrences: inputs.occurrences ?? inputs.trades.length,
        regime_breakdown: inputs.regime_breakdown ?? {},
      } : {
        win_rate: inputs.win_rate ?? 0,
        occurrences: inputs.occurrences ?? 0,
        regime_breakdown: inputs.regime_breakdown ?? {},
      }
      const body = {
        name: name.trim(),
        confidence_score: result.score,
        verdict: result.verdict,
        win_rate: summary.win_rate,
        occurrences: summary.occurrences,
        oos_wr: result.walk_forward.oos_win_rate ?? null,
        monte_carlo_5pct: result.monte_carlo.ci_lower_5pct ?? null,
        regime_breakdown: summary.regime_breakdown,
        scanner_patterns_call: inputs.scanner_patterns_call ?? [],
        scanner_patterns_put: inputs.scanner_patterns_put ?? [],
        veera_rules_enabled: inputs.veera_rules_enabled ?? [],
        failure_blocks_enabled: inputs.failure_blocks_enabled ?? [],
        custom_rule_set: inputs.custom_rule_set ?? null,
        discovered_via: inputs.discovered_via ?? 'manual',
        seed: inputs.seed ?? null,
        target_pct: inputs.target_pct ?? 0.07,
        stop_pct: inputs.stop_pct ?? 0.14,
        wealth_model: inputs.wealth_model ?? 'WM235K',
        write_to_live_config: false,
      }
      const r = await fetch(apiUrl('/api/backtest/onboard'), {
        method:'POST', headers:{'Content-Type':'application/json'},
        body: JSON.stringify(body),
      })
      if (!r.ok) {
        const e = await r.json().catch(() => ({detail:'Failed'}))
        throw new Error(e.detail || 'Onboard failed')
      }
      const data = await r.json()
      setOk(data.genome)
      onOnboarded(data.genome)
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div style={{
      background:`linear-gradient(135deg,${verdictBg(result.verdict)},${T.bgDeep})`,
      border:`1px solid ${verdictColor(result.verdict)}55`,
      borderRadius:10, padding:'14px 18px',
    }}>
      <div style={{ display:'flex', alignItems:'center', justifyContent:'space-between', marginBottom:8 }}>
        <div>
          <div style={{ fontSize:10, color:verdictColor(result.verdict), fontWeight:700, letterSpacing:1 }}>
            SAVE THIS STRATEGY FOR LIVE TRADING
          </div>
          <div style={{ fontSize:8, color:T.dim, marginTop:2 }}>
            Saves the strategy with its proof. Enables live drift monitoring. You can then activate it in Config → Veera Strategies.
          </div>
        </div>
        <div style={{ fontSize:9, color:T.dim }}>
          {enabled ? '✓ eligible' : 'needs score ≥ 70'}
        </div>
      </div>
      <div style={{ height:1, background:`${verdictColor(result.verdict)}33`, marginBottom:12 }} />
      <div style={{ display:'flex', gap:8 }}>
        <input
          value={name}
          onChange={e => setName(e.target.value)}
          placeholder="e.g. VIX Fear Spike Bounce CALL"
          style={{
            flex:1, background:T.bgDeep, border:`1px solid ${T.border}`,
            borderRadius:6, color:T.txt, padding:'8px 10px',
            fontSize:12, fontFamily:T.font,
          }}
        />
        <button
          onClick={onboard}
          disabled={!enabled || busy}
          style={{
            background: enabled
              ? `linear-gradient(135deg,${T.gold},${T.amber})`
              : T.bgPanel,
            border:'none', borderRadius:8,
            color: enabled ? '#0f172a' : T.dim,
            padding:'8px 22px', fontSize:11, fontWeight:800,
            cursor: enabled && !busy ? 'pointer' : 'default',
            opacity: enabled && !busy ? 1 : 0.5,
            fontFamily:T.font,
          }}
        >
          {busy ? '⏳ Onboarding…' : '🏆 Onboard Genome'}
        </button>
      </div>
      {err && <div style={{ marginTop:8, fontSize:10, color:T.red }}>{'✗ '}{err}</div>}
      {ok && (
        <div style={{ marginTop:8, fontSize:10, color:T.green }}>
          {'✓ Genome saved as '}<span style={{ color:T.gold, fontWeight:700 }}>
            {String(ok.genome_id)}
          </span>
        </div>
      )}
    </div>
  )
}

// ─── Main Panel ──────────────────────────────────────────────────────────────

export function ValidatePanel({ inputs, onResult, onOnboarded }: {
  inputs: ValidateInputs
  onResult?: (score: number, verdict: string) => void
  onOnboarded?: () => void
}) {
  const [running, setRunning] = useState(false)
  const [result, setResult] = useState<ConfidenceResult | null>(null)
  const [err, setErr] = useState('')

  async function runValidation() {
    setRunning(true); setErr(''); setResult(null)
    try {
      const r = await fetch(apiUrl('/api/backtest/confidence'), {
        method:'POST', headers:{'Content-Type':'application/json'},
        body: JSON.stringify({ ...inputs, train_end_date: inputs.train_end_date ?? '2025-09-30' }),
      })
      if (!r.ok) {
        const e = await r.json().catch(() => ({detail:'Failed'}))
        throw new Error(e.detail || 'Validation failed')
      }
      const data = await r.json()
      setResult(data)
      onResult?.(data.score, data.verdict)
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e))
    } finally {
      setRunning(false)
    }
  }

  // Auto-run on mount when inputs are present
  useEffect(() => {
    if (inputs.trades?.length || (inputs.win_rate != null && inputs.occurrences != null)) {
      runValidation()
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [JSON.stringify(inputs)])

  if (!result && !running && !err) {
    return (
      <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10,
                    padding:48, textAlign:'center', color:T.dim }}>
        <div style={{ fontSize:36 }}>🛡️</div>
        <div style={{ fontSize:13, color:T.muted, marginTop:10 }}>
          Run a backtest to validate it through the 8-gate Confidence Score
        </div>
      </div>
    )
  }
  if (running) {
    return (
      <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10,
                    padding:48, textAlign:'center', color:T.muted }}>
        <div style={{ fontSize:24, color:T.gold }}>⏳</div>
        <div style={{ fontSize:12, marginTop:8 }}>Computing Confidence Score…</div>
        <div style={{ fontSize:9, color:T.dim, marginTop:4 }}>
          walk-forward · monte carlo · 8-gate evaluation
        </div>
      </div>
    )
  }

  if (err) {
    return (
      <div style={{ background:'#200d0d', border:`1px solid ${T.red}44`, borderRadius:10,
                    padding:'14px 18px', color:T.red, fontSize:11 }}>
        {'✗ '}{err}
      </div>
    )
  }

  if (!result) return null

  const gates = Object.entries(result.gates)
  const wfWf = result.walk_forward
  const mc = result.monte_carlo

  return (
    <div style={{ display:'grid', gap:10 }}>
      {/* Hero strip — Confidence Gauge + Gate Breakdown */}
      <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`,
                    border:`1px solid ${T.border}`, borderRadius:10, padding:'16px 20px' }}>
        <div style={{ display:'flex', alignItems:'center', gap:6, marginBottom:8 }}>
          <span style={{ fontSize:10, color:T.gold, fontWeight:700, letterSpacing:1 }}>
            8-GATE CONFIDENCE SCORE
          </span>
          <div style={{ flex:1, height:1, background:T.border, marginLeft:8 }} />
          <span style={{ fontSize:9, color:T.dim }}>weakest-link rule</span>
        </div>
        <div style={{ display:'flex', alignItems:'flex-start', gap:24, padding:'8px 0' }}>
          <ConfidenceGauge score={result.score} verdict={result.verdict} />
          <div style={{ flex:1, overflowX:'auto' }}>
            <table style={{ width:'100%', borderCollapse:'collapse', fontFamily:T.font }}>
              <thead>
                <tr style={{ borderBottom:`1px solid ${T.border}` }}>
                  <th style={{ textAlign:'left', fontSize:8, color:T.dim, padding:'4px 8px' }}>#</th>
                  <th style={{ textAlign:'left', fontSize:8, color:T.dim, padding:'4px 8px' }}>GATE</th>
                  <th style={{ textAlign:'right', fontSize:8, color:T.dim, padding:'4px 8px' }}>VALUE</th>
                  <th style={{ textAlign:'left', fontSize:8, color:T.dim, padding:'4px 8px' }}>SUB-SCORE</th>
                  <th style={{ textAlign:'right', fontSize:8, color:T.dim, padding:'4px 8px' }}>/100</th>
                </tr>
              </thead>
              <tbody>
                {gates.map(([_, g], idx) => (
                  <GateRow key={idx} idx={idx + 1} gate={g} />
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </div>

      {/* Two-column lower panels */}
      <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:10 }}>
        <WalkForwardPanel wf={wfWf} />
        <MonteCarloPanel mc={mc} />
      </div>

      {/* Fix-It Guide — shows for REJECT/PROVISIONAL */}
      {(result.verdict === 'REJECT' || result.verdict === 'PROVISIONAL') && (() => {
        const failingGates = gates.filter(([_, g]) => g.score < 55)
        if (!failingGates.length) return null
        const fixes: Array<{ gate: string; score: number; problem: string; fix: string; action: string }> = []
        for (const [key, g] of failingGates) {
          if (key === 'gate_3_wealth_flow') {
            fixes.push({
              gate: 'Gate 3 — Wealth Replay',
              score: g.score,
              problem: 'Not enough signals to complete 25 weeks of the wealth model',
              fix: 'Add more scanners (CALL + PUT together), or lower Min Win Rate % to 70 to include more signals',
              action: 'Add both CALL and PUT versions of your scanner, then re-run',
            })
          }
          if (key === 'gate_4_max_drawdown') {
            fixes.push({
              gate: 'Gate 4 — Max Drawdown',
              score: g.score,
              problem: `Drawdown ${typeof g.value === 'number' ? g.value.toFixed(1) : g.value}% is too high (target ≤ 15%)`,
              fix: 'Lower the Stop % from 0.14 to 0.10, or enable Failure Blocks to filter out losing setups',
              action: 'Set Stop % = 0.10 in Parameters, enable Failure Blocks, re-run',
            })
          }
          if (key === 'gate_2_occurrences') {
            fixes.push({
              gate: 'Gate 2 — Signal Count',
              score: g.score,
              problem: `Only ${g.value} signals in 2 years (need 100+)`,
              fix: 'Run CALL + PUT together, or add complementary scanners like SPX_V3 alongside your DNA scanner',
              action: 'Select both VEERA_DNA_STRONG_TREND_CALL and PUT, re-run',
            })
          }
          if (key === 'gate_5_walk_forward') {
            fixes.push({
              gate: 'Gate 5 — Walk-Forward OOS',
              score: g.score,
              problem: `OOS win rate ${typeof g.value === 'number' ? g.value.toFixed(1) : g.value}% is below 80% target`,
              fix: 'The strategy may be slightly overfit to the training period. Try extending the date range or adding cross-market confirmation',
              action: 'Enable ES+NQ+QQQ Veera Rules toggle for stricter filtering',
            })
          }
          if (key === 'gate_7_monte_carlo') {
            fixes.push({
              gate: 'Gate 7 — Monte Carlo Stability',
              score: g.score,
              problem: `5th percentile WR ${typeof g.value === 'number' ? g.value.toFixed(1) : g.value}% is below 65% floor`,
              fix: 'Improve the base win rate above 80% — this gate will pass automatically',
              action: 'Focus on Gates 1-4 first; Gate 7 follows when WR improves',
            })
          }
          if (key === 'gate_1_win_rate') {
            fixes.push({
              gate: 'Gate 1 — Win Rate',
              score: g.score,
              problem: `Win rate ${typeof g.value === 'number' ? g.value.toFixed(1) : g.value}% is below 70% threshold`,
              fix: 'Add more Veera conditions to filter out low-quality signals. Try enabling ES+NQ alignment or Failure Blocks.',
              action: 'Enable ES+NQ+QQQ Veera Rules toggle, re-run',
            })
          }
          if (key === 'gate_6_avg_profit') {
            fixes.push({
              gate: 'Gate 6 — Avg Option Profit',
              score: g.score,
              problem: `Average option profit ${typeof g.value === 'number' ? g.value.toFixed(1) : g.value}% is below 10% floor`,
              fix: 'Increase the Target % from 0.07 to 0.10 — this maps to ~25% option profit per win',
              action: 'Set Target % = 0.10 in Parameters, re-run',
            })
          }
          if (key === 'gate_8_regime_stability') {
            fixes.push({
              gate: 'Gate 8 — Regime Stability',
              score: g.score,
              problem: 'Win rate varies too much across different market regimes',
              fix: 'Enable Tag Regime and Failure Blocks — they filter out signals in regimes where your strategy historically fails',
              action: 'Enable Tag Regime + Failure Blocks in Elite Filters, re-run',
            })
          }
        }
        if (!fixes.length) return null
        return (
          <div style={{ background:`${T.amber}0d`, border:`1px solid ${T.amber}44`, borderRadius:10, padding:'14px 18px' }}>
            <div style={{ display:'flex', alignItems:'center', gap:6, marginBottom:10 }}>
              <span style={{ fontSize:10, color:T.amber, fontWeight:700, letterSpacing:1 }}>🔧 HOW TO REACH THE GOAL — FIX THESE GATES</span>
              <div style={{ flex:1, height:1, background:`${T.amber}33` }} />
            </div>
            <div style={{ display:'grid', gap:8 }}>
              {fixes.map((f, i) => (
                <div key={i} style={{ background:T.bgPanel, border:`1px solid ${T.amber}33`, borderRadius:8, padding:'10px 14px' }}>
                  <div style={{ display:'flex', alignItems:'center', gap:8, marginBottom:6 }}>
                    <span style={{ background:`${T.red}22`, color:T.red, fontSize:9, fontWeight:700, padding:'2px 7px', borderRadius:4 }}>
                      SCORE {f.score.toFixed(0)}/100
                    </span>
                    <span style={{ fontSize:11, fontWeight:700, color:T.txt }}>{f.gate}</span>
                  </div>
                  <div style={{ fontSize:10, color:T.muted, marginBottom:4 }}>
                    <span style={{ color:T.red }}>Problem: </span>{f.problem}
                  </div>
                  <div style={{ fontSize:10, color:T.muted, marginBottom:4 }}>
                    <span style={{ color:T.amber }}>Fix: </span>{f.fix}
                  </div>
                  <div style={{ fontSize:10, color:T.cyan, fontWeight:600 }}>
                    → {f.action}
                  </div>
                </div>
              ))}
            </div>
            <div style={{ marginTop:10, padding:'8px 12px', background:`${T.cyan}11`, border:`1px solid ${T.cyan}33`, borderRadius:7, fontSize:10, color:T.cyan }}>
              <strong>Quick path to STRONG verdict:</strong> Select both VEERA_DNA_STRONG_TREND_CALL + PUT → set Stop=0.10 → enable Failure Blocks → re-run. This typically doubles signal count and halves drawdown.
            </div>
          </div>
        )
      })()}

      {inputs.regime_breakdown && Object.keys(inputs.regime_breakdown).length > 0 && (
        <RegimePanel regimes={inputs.regime_breakdown} />
      )}

      <OnboardSection result={result} inputs={inputs} onOnboarded={(genome) => {
        onOnboarded?.()
      }} />
    </div>
  )
}

export default ValidatePanel
