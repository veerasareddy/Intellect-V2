/**
 * BacktestSimulatorPage — Elite Grade UI
 * Matches Wealth Milestone Tracker design language exactly:
 *   • Navy dark palette (#0f172a / #0b1120 / #131a2b)
 *   • Gold accent (#c9a84c) for brand/active elements
 *   • Monospace SF Mono / Fira Code / Consolas font
 *   • AppPageHeader with INTELLECT brand mark + chip row
 *   • Section headers with gold label + 1px separator line
 *   • Same table style as wealth-table
 *   • Same stat card / hero strip patterns
 *   • SSE streaming progress with elite phase stepper
 */

import { useEffect, useRef, useState } from 'react'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { ValidatePanel, FailureBlocksPanel } from '../components/backtest/ValidatePanel'
import { AskAIPanel } from '../components/backtest/AskAIPanel'
import { DnaPanel } from '../components/backtest/DnaPanel'
import { TheatreModal } from '../components/backtest/TheatreModal'
import { LiveTrackPanel } from '../components/backtest/LiveTrackPanel'
import { apiUrl } from '../config'

// ─── Types ───────────────────────────────────────────────────────────────────

interface RuleParam {
  name: string; type: 'symbol_select'|'tf_select'|'number'|'select'
  label?: string; default: string|number; options?: string[]
}
interface RuleType { type: string; label: string; description: string; params: RuleParam[] }
interface BuiltInScanner { name: string; description: string }
interface RuleDef { id: string; type: string; name: string; params: Record<string, string|number> }
interface RuleSet { id: string; name: string; direction: 'CALL'|'PUT'; timeframe: string; rules: RuleDef[] }

interface ScannerStat {
  scanner: string; n_trades: number; wins: number; losses: number
  win_rate: number; avg_option_profit: number; expectancy: number; grade: string
}
interface WealthReplay {
  model: string; completed: boolean; flow: string; wm_weeks_completed: number
  total_trades: number; win_rate_pct: number; start_capital: number; final_capital: number
  peak_capital: number; max_drawdown_pct: number; equity_curve: [string,number][]
  scanner_win_rates: Record<string, { total: number; wins: number; win_rate: number }>
}
interface BacktestResult {
  status: string; total_signals: number; scanner_stats: ScannerStat[]
  wealth_replay?: WealthReplay; error?: string
}
interface CatalogueData {
  built_in_scanners: BuiltInScanner[]; rule_types: RuleType[]
  symbols: string[]; timeframes: string[]; wealth_models: string[]
}
interface ProgressEvent {
  phase: 'loading'|'scanning'|'wealth_replay'|'done'|'error'|'heartbeat'
  pct: number; bar?: number; total?: number; signals?: number; scanned?: number
  eta_sec?: number; elapsed?: number; message?: string; result?: BacktestResult
}
interface AiStrategy {
  rank: number; name: string; direction: string; win_rate: number
  occurrences: number; tqs: number; wealth_flow: string; wealth_trades: number
  description: string; features: string[]; rule_set: Record<string, unknown>
}
interface DrillResult { condition: string; occurrences: number; win_rate: number; lift: number }
interface AmplifyResult {
  status: string; seed_signal: string; baseline_wr: number; baseline_count: number
  final_wr: number; final_count: number; per_year: number
  added_conditions: string[]; drill_results: DrillResult[]
  rule_set: Record<string, unknown>; interpretation: string; message?: string
}


// ─── Theme constants — exact wealth page tokens ───────────────────────────────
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

// ─── Helpers ─────────────────────────────────────────────────────────────────
function uid() { return Math.random().toString(36).slice(2,9) }
function fmt$(n: number) {
  return `$${n.toLocaleString('en-US',{minimumFractionDigits:0,maximumFractionDigits:0})}`
}
function fmtTime(sec?: number) {
  if (!sec) return '—'
  if (sec < 60) return `${sec}s`
  return `${Math.floor(sec/60)}m ${sec%60}s`
}

function flowColor(f: string) {
  return f==='happy' ? T.green : f==='medium' ? T.amber : f==='worst' ? T.red : T.dim
}
function flowLabel(f: string) {
  return f==='happy' ? '🏆 HAPPY FLOW' : f==='medium' ? '✅ MEDIUM FLOW'
       : f==='worst' ? '⚠️ WORST FLOW' : f==='incomplete' ? '❌ INCOMPLETE' : f.toUpperCase()
}
function wrColor(wr: number) {
  return wr >= 85 ? T.green : wr >= 70 ? T.amber : wr >= 55 ? '#a78bfa' : T.red
}
function gradeColor(g: string) {
  return g.includes('GOLD') ? T.amber : g.includes('SOLID') ? T.green
       : g.includes('MARG') ? T.amber : T.red
}
function tqsColor(t: number) {
  return t >= 80 ? T.amber : t >= 65 ? T.green : t >= 50 ? T.amber : T.red
}

// ─── SectionHeader — gold label + separator line ──────────────────────────────
function SH({ label, right }: { label: string; right?: React.ReactNode }) {
  return (
    <div style={{ display:'flex', alignItems:'center', gap:6, marginBottom:6 }}>
      <span style={{ fontSize:8, color:T.gold, fontWeight:700, letterSpacing:'1px', textTransform:'uppercase', whiteSpace:'nowrap' }}>
        {label}
      </span>
      <div style={{ flex:1, height:1, background:`linear-gradient(90deg,${T.goldDim},transparent)` }} />
      {right}
    </div>
  )
}

// ─── CleanupButton — full reset of accumulated backtest data ─────────────────
function CleanupButton({ onClear }: { onClear: () => void }) {
  const [busy, setBusy]       = useState(false)
  const [done, setDone]       = useState(false)
  const [detail, setDetail]   = useState<{ removed: string[]; kept: string[] } | null>(null)
  const [expanded, setExpanded] = useState(false)

  async function cleanup() {
    setBusy(true); setDone(false); setDetail(null)
    try {
      const r = await fetch(apiUrl('/api/backtest/cleanup'), { method: 'POST' })
      const d = await r.json()
      // Also clear browser-side state
      localStorage.removeItem('bt_last_result')
      onClear()
      setDetail({ removed: d.removed ?? [], kept: d.kept ?? [] })
      setDone(true)
      setTimeout(() => setDone(false), 8000)
    } catch {
      setDetail({ removed: [], kept: [] })
      setDone(true)
    }
    finally { setBusy(false) }
  }

  return (
    <div style={{
      background: `linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`,
      border: `1px solid ${T.border}`, borderRadius: 10, padding: '12px 14px',
    }}>
      <SH label="🗑 Reset / Cleanup" />
      <div style={{ fontSize: 9, color: T.dim, marginBottom: 10, lineHeight: 1.6 }}>
        Removes accumulated output files from previous runs to keep the system light.
        <br />
        <span style={{ color: T.green }}>Keeps:</span> bar data, discovered strategies, system logs
        <br />
        <span style={{ color: T.red }}>Removes:</span> result JSONs, HTML reports, backtest logs, cached result
      </div>

      <button
        onClick={cleanup}
        disabled={busy}
        style={{
          width: '100%',
          background: busy ? T.bgPanel : `linear-gradient(135deg,#1a0a0a,#2a0d0d)`,
          border: `1px solid ${busy ? T.border : T.red}55`,
          borderRadius: 8, color: busy ? T.dim : '#f87171',
          padding: '9px 12px', fontSize: 11, fontWeight: 700,
          cursor: busy ? 'default' : 'pointer', fontFamily: T.font,
          display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 8,
          transition: 'all 0.2s',
        }}
        onMouseEnter={e => { if (!busy) e.currentTarget.style.background = '#2a0d0d' }}
        onMouseLeave={e => { if (!busy) e.currentTarget.style.background = 'linear-gradient(135deg,#1a0a0a,#2a0d0d)' }}
      >
        {busy
          ? <><span style={{ fontSize: 13 }}>⏳</span> Cleaning…</>
          : <><span style={{ fontSize: 13 }}>🗑</span> Clean Up Previous Runs</>
        }
      </button>

      {done && detail && (
        <div style={{ marginTop: 8 }}>
          <div style={{
            background: '#0d2010', border: `1px solid ${T.green}44`,
            borderRadius: 7, padding: '8px 12px',
          }}>
            <div style={{ fontSize: 10, color: T.green, fontWeight: 700, marginBottom: 4 }}>
              ✓ System cleaned — {detail.removed.length} files removed
            </div>
            <div style={{ fontSize: 9, color: T.dim }}>
              Browser cache cleared · In-memory result cleared
            </div>
            {detail.removed.length > 0 && (
              <div style={{ marginTop: 6 }}>
                <button
                  onClick={() => setExpanded(x => !x)}
                  style={{ background: 'none', border: 'none', color: T.dim, fontSize: 9, cursor: 'pointer', padding: 0 }}
                >
                  {expanded ? '▲ hide' : '▼ show'} removed files
                </button>
                {expanded && (
                  <div style={{ marginTop: 4, maxHeight: 120, overflowY: 'auto' }}>
                    {detail.removed.map(f => (
                      <div key={f} style={{ fontSize: 8, color: T.dim, fontFamily: T.font }}>✗ {f}</div>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  )
}

// ─── StatChip — small stat card matching wealth page ─────────────────────────
function StatChip({ label, value, color = T.txt }: { label: string; value: string; color?: string }) {
  return (
    <div style={{ background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:6, padding:'8px 10px', textAlign:'center' }}>
      <div style={{ fontSize:14, fontWeight:900, color, fontFamily:T.font, lineHeight:1.1 }}>{value}</div>
      <div style={{ fontSize:7, color:T.dim, fontWeight:700, letterSpacing:'0.5px', marginTop:3, textTransform:'uppercase' }}>{label}</div>
    </div>
  )
}

// ─── Mini equity curve canvas ─────────────────────────────────────────────────
function EquityMini({ curve, color }: { curve:[string,number][]; color:string }) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const c = ref.current; if (!c||curve.length<2) return
    const ctx = c.getContext('2d')!
    const w=c.width, h=c.height
    const vals = curve.map(r=>r[1])
    const mn=Math.min(...vals), mx=Math.max(...vals), rng=mx-mn||1
    ctx.clearRect(0,0,w,h)
    const grad = ctx.createLinearGradient(0,0,0,h)
    grad.addColorStop(0, color+'40'); grad.addColorStop(1, color+'00')
    ctx.beginPath()
    curve.forEach(([,v],i) => {
      const x=(i/(curve.length-1))*w, y=h-((v-mn)/rng)*(h-6)-3
      i===0 ? ctx.moveTo(x,y) : ctx.lineTo(x,y)
    })
    ctx.lineTo(w,h); ctx.lineTo(0,h); ctx.closePath()
    ctx.fillStyle=grad; ctx.fill()
    ctx.beginPath()
    curve.forEach(([,v],i) => {
      const x=(i/(curve.length-1))*w, y=h-((v-mn)/rng)*(h-6)-3
      i===0 ? ctx.moveTo(x,y) : ctx.lineTo(x,y)
    })
    ctx.strokeStyle=color; ctx.lineWidth=1.8; ctx.stroke()
  }, [curve, color])
  return <canvas ref={ref} width={320} height={72} style={{ width:'100%', height:72, borderRadius:6 }} />
}


// ─── EliteProgressPanel ──────────────────────────────────────────────────────
function EliteProgressPanel({ p, onCancel, startDate, endDate }: { p: ProgressEvent; onCancel: ()=>void; startDate?: string; endDate?: string }) {
  const [elapsed, setElapsed] = useState(0)
  const mountedAt = useRef(Date.now())

  // Live elapsed counter — ticks every second
  useEffect(() => {
    const interval = setInterval(() => {
      setElapsed(Math.floor((Date.now() - mountedAt.current) / 1000))
    }, 1000)
    return () => clearInterval(interval)
  }, [])

  const phases = [
    { key:'loading',       icon:'📦', label:'Load Data' },
    { key:'scanning',      icon:'🔍', label:'Replay Bars' },
    { key:'wealth_replay', icon:'💰', label:'Wealth Model' },
    { key:'done',          icon:'✅', label:'Complete' },
  ]
  const order = ['loading','scanning','wealth_replay','done']
  const cur = order.indexOf(p.phase)
  const barW = Math.min(p.pct, 100)

  // Expected time estimates based on benchmark (48.9s per 3-month for 6 sniper scanners)
  const EXPECTED_MINUTES = 7  // ~6-7 min for 2-year run
  const progressMin = barW > 0 ? Math.round((elapsed / barW) * (100 - barW) / 60) : null

  return (
    <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.gold}44`, borderRadius:10, padding:'20px 24px', marginBottom:10, boxShadow:`0 0 20px ${T.gold}11` }}>
      {/* Header row */}
      <div style={{ display:'flex', justifyContent:'space-between', alignItems:'center', marginBottom:18 }}>
        <div>
          <div style={{ fontSize:13, fontWeight:800, color:T.gold, letterSpacing:'0.5px', display:'flex', alignItems:'center', gap:8 }}>
            <span style={{ display:'inline-block', width:8, height:8, borderRadius:'50%', background:T.gold, animation:'pulse 1.5s ease infinite', boxShadow:`0 0 6px ${T.gold}` }} />
            Backtest Running
          </div>
          <div style={{ fontSize:10, color:T.muted, marginTop:3 }}>
            {startDate && endDate ? `${startDate} → ${endDate}` : 'selected date range'} · zero lookahead bias
          </div>
          {/* Time context */}
          <div style={{ fontSize:10, color:T.dim, marginTop:4, display:'flex', gap:12 }}>
            <span>⏱ Elapsed: <strong style={{ color:T.txt }}>{Math.floor(elapsed/60)}m {elapsed%60}s</strong></span>
            {p.phase === 'loading' && (
              <span style={{ color:T.amber }}>Loading ~230k bars from disk — first run only (60-90s typical)</span>
            )}
            {p.phase === 'scanning' && progressMin !== null && progressMin > 0 && (
              <span>ETA: <strong style={{ color:T.cyan }}>~{progressMin}m remaining</strong></span>
            )}
            {p.phase === 'scanning' && progressMin === null && (
              <span style={{ color:T.muted }}>Typical: {EXPECTED_MINUTES} min total for 2-year range</span>
            )}
          </div>
        </div>
        <button onClick={onCancel} style={{ background:'transparent', border:`1px solid ${T.red}55`, borderRadius:6, color:T.red, padding:'6px 14px', cursor:'pointer', fontSize:10, fontFamily:T.font, fontWeight:700 }}>
          ⏹ Cancel
        </button>
      </div>

      {/* Phase stepper */}
      <div style={{ display:'flex', alignItems:'center', marginBottom:18 }}>
        {phases.map((ph,idx) => {
          const done=idx<cur, active=idx===cur, color=done?T.green:active?T.gold:T.darkest
          return (
            <div key={ph.key} style={{ display:'flex', alignItems:'center', flex:1 }}>
              <div style={{ textAlign:'center', flex:1 }}>
                <div style={{ width:32, height:32, borderRadius:'50%', margin:'0 auto 5px', background:done?'#0d2010':active?'#1a1a08':T.bgPanel, border:`2px solid ${color}`, display:'flex', alignItems:'center', justifyContent:'center', fontSize:13, boxShadow:active?`0 0 10px ${color}66`:'none', transition:'all 0.3s' }}>
                  {done ? '✓' : ph.icon}
                </div>
                <div style={{ fontSize:8, color:active?T.txt:done?T.green:T.darkest, fontWeight:active?800:400 }}>{ph.label}</div>
              </div>
              {idx<phases.length-1 && (
                <div style={{ height:1, flex:'0 0 20px', background:done?T.green:T.border, margin:'0 0 16px', transition:'background 0.5s' }} />
              )}
            </div>
          )
        })}
      </div>

      {/* Progress bar */}
      <div style={{ marginBottom:14 }}>
        <div style={{ display:'flex', justifyContent:'space-between', marginBottom:5 }}>
          <span style={{ fontSize:9, color:T.dim }}>
            {p.phase==='loading'?'Loading bar data from disk — please wait (up to 90s on first run)…':p.phase==='scanning'?`Scanning ${p.scanned?.toLocaleString() ?? '...'} bars…`:p.phase==='wealth_replay'?'Running wealth model…':'Processing…'}
          </span>
          <span style={{ fontSize:13, fontWeight:900, color:T.gold, fontFamily:T.font }}>
            {barW > 0 ? `${barW.toFixed(0)}%` : `${elapsed}s`}
          </span>
        </div>
        <div style={{ background:T.bgPanel, borderRadius:6, height:10, overflow:'hidden' }}>
          {barW > 0
            ? <div style={{ height:'100%', width:`${barW}%`, background:`linear-gradient(90deg,${T.gold},${T.amber})`, borderRadius:6, transition:'width 0.8s ease', boxShadow:`0 0 8px ${T.gold}55` }} />
            : <div style={{ height:'100%', width:'30%', background:`linear-gradient(90deg,${T.gold}44,${T.gold}88,${T.gold}44)`, borderRadius:6, animation:'shimmer 2s infinite' }} />
          }
        </div>
      </div>

      {/* Live stats — scanning phase */}
      {p.phase==='scanning' && (
        <div style={{ display:'grid', gridTemplateColumns:'repeat(4,1fr)', gap:8, marginBottom:10 }}>
          {[
            { label:'Bars Scanned',  val: p.scanned?.toLocaleString()??'—',  color:T.txt },
            { label:'Signals Found', val: p.signals?.toLocaleString()??'—',  color:T.gold },
            { label:'Elapsed',       val: fmtTime(elapsed),                  color:T.muted },
            { label:'ETA',           val: p.eta_sec ? fmtTime(p.eta_sec) : (progressMin ? `~${progressMin}m` : '~7m'),  color:T.cyan },
          ].map(s => (
            <div key={s.label} style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:8, padding:'10px 12px' }}>
              <div style={{ fontSize:14, fontWeight:900, color:s.color, fontFamily:T.font }}>{s.val}</div>
              <div style={{ fontSize:8, color:T.dim, marginTop:2, textTransform:'uppercase', letterSpacing:'0.5px' }}>{s.label}</div>
            </div>
          ))}
        </div>
      )}

      {/* Mono detail line */}
      {p.phase==='scanning' && p.bar && p.total && (
        <div style={{ background:T.bgPanel, border:`1px solid ${T.borderDim}`, borderRadius:6, padding:'7px 12px', fontSize:9, color:T.dim, fontFamily:T.font }}>
          Bar {p.bar?.toLocaleString()} / {p.total?.toLocaleString()} &nbsp;·&nbsp;
          {((p.bar/p.total)*100).toFixed(1)}% complete &nbsp;·&nbsp;
          {p.signals} trade signals recorded
        </div>
      )}
    </div>
  )
}


// ─── Failure Analysis + Time-of-Day Heatmap (REQ-3.7) ─────────────────────
function FailureAnalysisPanel({ result, onTheatre }: {
  result: BacktestResult
  onTheatre?: (et: string, dir: string, sc: string) => void
}) {
  const elite = (result as any).elite as undefined | {
    trades_for_validation?: Array<{
      scanner_name: string; direction: string; entry_time: string;
      outcome: string; option_profit_est: number; regime: string;
    }>
  }
  const trades = elite?.trades_for_validation ?? []
  if (!trades.length) return null

  // Hour-of-day WR breakdown
  const hourMap: Record<number, { n: number; wins: number }> = {}
  const dowMap: Record<number, { n: number; wins: number }> = {}
  const vixBuckets = [
    { label:'< 15',  key:'vix_lt_15' },
    { label:'15–20', key:'vix_15_20' },
    { label:'20–25', key:'vix_20_25' },
    { label:'> 25',  key:'vix_gt_25' },
  ]
  const worstTrades = [...trades]
    .filter(t => t.outcome === 'loss')
    .sort((a, b) => a.option_profit_est - b.option_profit_est)
    .slice(0, 10)

  trades.forEach(t => {
    if (t.outcome !== 'win' && t.outcome !== 'loss') return
    try {
      const d = new Date(t.entry_time)
      const h = d.getHours()
      const dow = d.getDay()
      if (!hourMap[h]) hourMap[h] = { n: 0, wins: 0 }
      if (!dowMap[dow]) dowMap[dow] = { n: 0, wins: 0 }
      hourMap[h].n++; if (t.outcome === 'win') hourMap[h].wins++
      dowMap[dow].n++; if (t.outcome === 'win') dowMap[dow].wins++
    } catch { /* ignore parse errors */ }
  })

  const hours = Object.entries(hourMap)
    .map(([h, v]) => ({ h: Number(h), wr: v.n ? (v.wins/v.n)*100 : 0, n: v.n }))
    .sort((a,b) => a.h - b.h)
  const maxHourN = Math.max(...hours.map(h => h.n), 1)
  const dowLabels = ['Sun','Mon','Tue','Wed','Thu','Fri','Sat']
  const dows = Object.entries(dowMap)
    .map(([d, v]) => ({ d: Number(d), label: dowLabels[Number(d)], wr: v.n ? (v.wins/v.n)*100 : 0, n: v.n }))
    .sort((a,b) => a.d - b.d)

  return (
    <div style={{ display:'grid', gap:10, marginBottom:10 }}>
      {/* Hour-of-day heatmap */}
      <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
        <SH label="⏰ Hour-of-Day Performance Heatmap" right={<span style={{ fontSize:8, color:T.dim }}>bar height = trades, colour = win rate</span>} />
        <div style={{ display:'flex', alignItems:'flex-end', gap:4, height:100, marginBottom:8 }}>
          {hours.map(({ h, wr, n }) => {
            const barH = Math.max(6, (n / maxHourN) * 80)
            const col = wrColor(wr)
            return (
              <div key={h} style={{ flex:1, display:'flex', flexDirection:'column', alignItems:'center', gap:2 }}>
                <div style={{ fontSize:8, color:col, fontWeight:700 }}>{wr.toFixed(0)}%</div>
                <div style={{ width:'100%', height:barH, background:`linear-gradient(to top,${col}99,${col})`, borderRadius:'3px 3px 0 0', minWidth:6 }} title={`${h}:00 — WR ${wr.toFixed(1)}% (n=${n})`} />
                <div style={{ fontSize:7, color:T.dim }}>{h}</div>
              </div>
            )
          })}
          {hours.length === 0 && (
            <div style={{ color:T.dim, fontSize:10, padding:'0 8px' }}>No timestamped trades available</div>
          )}
        </div>
        {/* Day-of-week row */}
        {dows.length > 0 && (
          <>
            <SH label="📅 Day-of-Week Breakdown" />
            <div style={{ display:'flex', gap:8, flexWrap:'wrap' }}>
              {dows.map(({ label, wr, n }) => (
                <div key={label} style={{ background:T.bgPanel, border:`1px solid ${wrColor(wr)}33`, borderRadius:8, padding:'8px 12px', textAlign:'center', minWidth:64 }}>
                  <div style={{ fontSize:11, fontWeight:800, color:wrColor(wr), fontFamily:T.font }}>{wr.toFixed(1)}%</div>
                  <div style={{ fontSize:9, color:T.txt, marginTop:2 }}>{label}</div>
                  <div style={{ fontSize:8, color:T.dim }}>n={n}</div>
                </div>
              ))}
            </div>
          </>
        )}
      </div>

      {/* Top 10 worst trades */}
      {worstTrades.length > 0 && (
        <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.red}33`, borderRadius:10, padding:'14px 18px' }}>
          <SH label="💀 Top 10 Worst Trades — click 🎬 to audit in Theatre Mode"
            right={<span style={{ fontSize:8, color:T.dim }}>biggest losses first</span>} />
          <div className="wealth-table-wrap" style={{ maxHeight:340 }}>
            <table className="wealth-table">
              <thead>
                <tr>
                  {['#','Time','Scanner','Dir','Opt%','Regime',''].map(h => (
                    <th key={h} style={{ color:T.darker, fontSize:9 }}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {worstTrades.map((t, i) => (
                  <tr key={i}>
                    <td style={{ color:T.dim, fontSize:10 }}>{i+1}</td>
                    <td style={{ color:T.txt, fontSize:10, fontFamily:T.font }}>{t.entry_time}</td>
                    <td style={{ color:T.txt, fontWeight:600 }}>{t.scanner_name}</td>
                    <td style={{ color:t.direction==='CALL'?T.green:T.red, fontWeight:700 }}>{t.direction}</td>
                    <td style={{ color:T.red, fontWeight:800, fontFamily:T.font }}>
                      {t.option_profit_est.toFixed(1)}%
                    </td>
                    <td style={{ color:T.cyan, fontSize:9 }}>{(t.regime||'').replace(/_/g,' ')}</td>
                    <td>
                      {onTheatre && (
                        <button onClick={() => onTheatre(t.entry_time, t.direction, t.scanner_name)}
                          style={{ background:T.bgPanel, border:`1px solid ${T.goldDim}`, color:T.gold, borderRadius:5, padding:'2px 8px', fontSize:9, fontWeight:700, cursor:'pointer' }}>
                          🎬
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  )
}


// ─── Scanner Leaderboard (sortable) ──────────────────────────────────────────
function ScannerLeaderboard({ result }: { result: BacktestResult }) {
  const [sortCol, setSortCol] = useState<'win_rate'|'n_trades'|'avg_option_profit'|'expectancy'>('win_rate')
  const [sortDir, setSortDir] = useState<1|-1>(-1)
  const sorted = [...result.scanner_stats].sort((a,b) => (a[sortCol]-b[sortCol])*sortDir)
  const maxWR = Math.max(...result.scanner_stats.map(s=>s.win_rate), 1)
  const maxTrades = Math.max(...result.scanner_stats.map(s=>s.n_trades), 1)
  function colHead(col: typeof sortCol, label: string) {
    const active = sortCol === col
    return (
      <th key={col} onClick={() => { if (active) setSortDir(d => (d * -1) as 1|-1); else { setSortCol(col); setSortDir(-1) } }}
        style={{ color:active?T.gold:T.darker, cursor:'pointer', userSelect:'none', whiteSpace:'nowrap' }}>
        {label} {active ? (sortDir===-1?'↓':'↑') : ''}
      </th>
    )
  }
  return (
    <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
      <SH label={`📊 Scanner Leaderboard · ${result.total_signals.toLocaleString()} total signals`}
        right={<span style={{ fontSize:8, color:T.dim }}>click any column header to sort</span>} />
      <div className="wealth-table-wrap" style={{ maxHeight:480 }}>
        <table className="wealth-table">
          <thead>
            <tr>
              <th style={{ color:T.darker }}>#</th>
              <th style={{ color:T.darker }}>Scanner</th>
              {colHead('n_trades', 'Trades')}
              {colHead('win_rate', 'Win Rate')}
              {colHead('avg_option_profit', 'Avg Opt%')}
              {colHead('expectancy', 'Expectancy')}
              <th style={{ color:T.darker }}>Grade</th>
            </tr>
          </thead>
          <tbody>
            {sorted.map((s,i) => (
              <tr key={s.scanner} style={{ borderBottom:`1px solid ${T.borderDim}` }}>
                <td style={{ color:T.dim }}>{i+1}</td>
                <td style={{ color:T.txt, fontWeight:700 }}>{s.scanner}</td>
                <td>
                  <div style={{ display:'flex', alignItems:'center', gap:6 }}>
                    <div style={{ flex:1, height:6, background:T.bgDeep, borderRadius:3, overflow:'hidden', minWidth:40 }}>
                      <div style={{ height:'100%', width:`${(s.n_trades/maxTrades)*100}%`, background:`${T.cyan}88`, borderRadius:3 }} />
                    </div>
                    <span style={{ fontFamily:T.font, fontSize:11 }}>{s.n_trades}</span>
                  </div>
                </td>
                <td>
                  <div style={{ display:'flex', alignItems:'center', gap:6 }}>
                    <div style={{ flex:1, height:6, background:T.bgDeep, borderRadius:3, overflow:'hidden', minWidth:60 }}>
                      <div style={{ height:'100%', width:`${(s.win_rate/maxWR)*100}%`, background:`linear-gradient(90deg,${wrColor(s.win_rate)}66,${wrColor(s.win_rate)})`, borderRadius:3 }} />
                    </div>
                    <span style={{ fontWeight:800, color:wrColor(s.win_rate), fontFamily:T.font, minWidth:38 }}>{s.win_rate.toFixed(1)}%</span>
                  </div>
                </td>
                <td style={{ color:s.avg_option_profit>=25?T.green:s.avg_option_profit>=10?T.amber:T.red, fontFamily:T.font }}>
                  {s.avg_option_profit>=0?'+':''}{s.avg_option_profit.toFixed(1)}%
                </td>
                <td style={{ color:s.expectancy>0?T.green:T.red, fontFamily:T.font }}>
                  {s.expectancy>=0?'+':''}{s.expectancy.toFixed(2)}%
                </td>
                <td style={{ fontWeight:700, color:gradeColor(s.grade) }}>{s.grade}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  )
}


// ─── BacktestResults panel ────────────────────────────────────────────────────
function BacktestResults({ result, onTheatre }: {
  result: BacktestResult
  onTheatre?: (entry_time: string, direction: string, scanner_name: string) => void
}) {
  const wr = result.wealth_replay
  const eliteAny = (result as any).elite as undefined | {
    n: number; wins: number; trades_for_validation?: Array<{
      scanner_name: string; direction: string; entry_time: string; outcome: string;
      option_profit_est: number; regime: string;
    }>
  }
  const recentTrades = eliteAny?.trades_for_validation?.slice(0, 25) ?? []
  return (
    <div>
      {/* Wealth replay hero */}
      {wr && (
        <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${flowColor(wr.flow)}44`, borderRadius:10, padding:'14px 18px', marginBottom:10 }}>
          <SH label="💰 Wealth Simulation Result" right={<span style={{ fontSize:8, color:T.dim }}>{wr.model} · $5K start</span>} />

          {/* Diagnosis FIRST — most important info */}
          {(wr as any).diagnosis && (() => {
            const d = (wr as any).diagnosis as { headline:string; issues:string[]; suggestions:string[] }
            const hasIssues = (d.issues?.length ?? 0) > 0
            return (
              <div style={{
                background: hasIssues ? `${T.amber}11` : `${T.green}11`,
                border: `1px solid ${hasIssues ? T.amber : T.green}44`,
                borderRadius: 8, padding: '10px 14px', marginBottom: 10,
              }}>
                <div style={{ fontSize:12, fontWeight:700, color: hasIssues ? T.amber : T.green, marginBottom: 6 }}>
                  {d.headline}
                </div>
                {hasIssues && d.issues.map((m, i) => (
                  <div key={`i${i}`} style={{ fontSize: 10, color: T.txt, paddingLeft: 8, marginBottom: 3 }}>
                    <span style={{ color: T.amber }}>{'! '}</span>{m}
                  </div>
                ))}
                {(d.suggestions?.length ?? 0) > 0 && (
                  <div style={{ marginTop: hasIssues ? 6 : 0, paddingTop: hasIssues ? 6 : 0, borderTop: hasIssues ? `1px solid ${T.amber}33` : 'none' }}>
                    {d.suggestions.map((s, i) => (
                      <div key={`s${i}`} style={{ fontSize: 10, color: T.dim, paddingLeft: 8, marginBottom: 3 }}>
                        <span style={{ color: T.cyan }}>{'→ '}</span>{s}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )
          })()}

          <div style={{ display:'flex', gap:8, marginBottom:12, alignItems:'stretch' }}>
            <div style={{ flex:1.5, background:T.bgPanel, border:`1px solid ${flowColor(wr.flow)}33`, borderRadius:8, padding:'10px 14px' }}>
              <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>Wealth Journey Result</div>
              <div style={{ fontSize:18, fontWeight:900, color:flowColor(wr.flow), fontFamily:T.font }}>{flowLabel(wr.flow)}</div>
              <div style={{ fontSize:8, color:T.muted, marginTop:4 }}>
                {wr.wm_weeks_completed}/25 weeks completed · {wr.total_trades} trades · {wr.win_rate_pct.toFixed(1)}% win rate
              </div>
              <div style={{ fontSize:8, color:T.dim, marginTop:3 }}>
                Happy = completed all 25 weeks in ≤150 trades · Medium = completed but took more trades · Incomplete = ran out of signals
              </div>
            </div>
            {[
              { label:'Capital Journey', value:`${fmt$(wr.start_capital)} → ${fmt$(wr.final_capital)}`, color:T.green },
              { label:'Peak Reached',    value:fmt$(wr.peak_capital),    color:T.cyan },
              { label:'Max Drawdown',    value:`${wr.max_drawdown_pct.toFixed(1)}%`, color:wr.max_drawdown_pct>25?T.red:T.amber },
            ].map(s => (
              <div key={s.label} style={{ flex:1, background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:8, padding:'10px 14px' }}>
                <div style={{ fontSize:8, color:T.dim, marginBottom:3 }}>{s.label}</div>
                <div style={{ fontSize:12, fontWeight:800, color:s.color, fontFamily:T.font }}>{s.value}</div>
              </div>
            ))}
          </div>
          {wr.equity_curve.length>2 && <EquityMini curve={wr.equity_curve} color={flowColor(wr.flow)} />}
        </div>
      )}

      {/* Phase-aware breakdown — only if phase_aware was on */}
      {wr && (wr as any).phase_aware && (() => {
        const fp = (wr as any).foundation_phase as { trades:number; wins:number; win_rate:number }
        const lp = (wr as any).lock_phase as { trades:number; wins:number; win_rate:number }
        const transition = (wr as any).phase_transition_trade as number
        return (
          <div style={{ background:T.bgPanel, border:`1px solid ${T.gold}44`, borderRadius:10, padding:'14px 18px', marginBottom:10 }}>
            <SH label="🛡️ Foundation → Lock Phase Behavior" right={
              <span style={{ fontSize:9, color:T.dim }}>
                {transition>0 ? `phase switch at trade #${transition}` : 'never reached lock phase'}
              </span>
            } />
            <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:10 }}>
              <div style={{ background:T.bgDeep, border:`1px solid ${T.cyan}44`, borderRadius:8, padding:'10px 14px' }}>
                <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>FOUNDATION (build)</div>
                <div style={{ fontSize:18, fontWeight:800, color:T.cyan, fontFamily:T.font }}>
                  {fp.trades} trades · {fp.win_rate.toFixed(1)}% WR
                </div>
                <div style={{ fontSize:9, color:T.muted, marginTop:3 }}>
                  full sizing · standard targets · {fp.wins} wins
                </div>
              </div>
              <div style={{ background:T.bgDeep, border:`1px solid ${T.gold}44`, borderRadius:8, padding:'10px 14px' }}>
                <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>🔒 LOCK (protect)</div>
                <div style={{ fontSize:18, fontWeight:800, color:T.gold, fontFamily:T.font }}>
                  {lp.trades} trades · {lp.win_rate.toFixed(1)}% WR
                </div>
                <div style={{ fontSize:9, color:T.muted, marginTop:3 }}>
                  0.7× sizing · 5% accept · tight 10% stop · {lp.wins} wins
                </div>
              </div>
            </div>
          </div>
        )
      })()}

      {/* Recent trades — click to open Theatre Mode */}
      {recentTrades.length > 0 && (
        <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px', marginBottom:10 }}>
          <SH label="🎬 Recent Trades — click any row for Theatre Mode" right={
            <span style={{ fontSize:8, color:T.dim }}>showing first {recentTrades.length} of {eliteAny?.n ?? 0}</span>
          } />
          <div className="wealth-table-wrap" style={{ maxHeight:380 }}>
            <table className="wealth-table">
              <thead>
                <tr>
                  {['#','Time','Scanner','Dir','Outcome','Opt%','Regime',''].map(h => (
                    <th key={h} style={{ color:T.darker, fontSize:9 }}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {recentTrades.map((t, i) => (
                  <tr key={i} style={{ borderBottom:`1px solid ${T.borderDim}` }}>
                    <td style={{ color:T.dim, fontSize:10 }}>{i+1}</td>
                    <td style={{ color:T.txt, fontSize:10, fontFamily:T.font }}>{t.entry_time}</td>
                    <td style={{ color:T.txt, fontWeight:600 }}>{t.scanner_name}</td>
                    <td style={{ color:t.direction==='CALL'?T.green:T.red, fontWeight:700 }}>{t.direction}</td>
                    <td style={{ color:t.outcome==='win'?T.green:t.outcome==='loss'?T.red:T.dim, fontWeight:700 }}>
                      {t.outcome==='win'?'✓':t.outcome==='loss'?'✗':'~'} {t.outcome}
                    </td>
                    <td style={{ color:t.option_profit_est>0?T.green:T.red, fontFamily:T.font }}>
                      {t.option_profit_est>=0?'+':''}{t.option_profit_est.toFixed(1)}%
                    </td>
                    <td style={{ color:T.cyan, fontSize:9 }}>{(t.regime||'').replace(/_/g,' ')}</td>
                    <td>
                      {onTheatre && (
                        <button
                          onClick={() => onTheatre(t.entry_time, t.direction, t.scanner_name)}
                          style={{
                            background: T.bgPanel, border:`1px solid ${T.goldDim}`,
                            color:T.gold, borderRadius:5, padding:'2px 8px',
                            fontSize:9, fontWeight:700, cursor:'pointer', fontFamily:T.font,
                          }}
                          title="Open Theatre Mode"
                        >
                          🎬
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Scanner leaderboard */}
      <FailureAnalysisPanel result={result} onTheatre={onTheatre} />
      <ScannerLeaderboard result={result} />
    </div>
  )
}


// ─── Strategy Wizard — guided 3-step strategy builder ────────────────────────
// Step 1: Pick trigger (instrument + EMA cross + timeframe)
// Step 2: Pick Veera conditions (checkboxes — any combination)
// Step 3: Review + Run
function StrategyWizard({ catalogue, onRun, startDate, endDate }: {
  catalogue: CatalogueData | null
  onRun: (rs: RuleSet) => void
  startDate: string
  endDate: string
}) {
  const SYMS_W = ['SPX','ES','NQ','SPY','QQQ','VIX']
  const TFS_W  = ['1 min','2 mins','5 mins','10 mins','30 mins','1 hr']

  const [step, setStep]         = useState(1)
  const [direction, setDir]     = useState<'CALL'|'PUT'>('CALL')
  const [trigSym, setTrigSym]   = useState('SPX')
  const [trigTf, setTrigTf]     = useState('10 mins')
  const [trigFast, setTrigFast] = useState(5)
  const [trigSlow, setTrigSlow] = useState(12)
  const [stratName, setName]    = useState('')

  // Veera conditions — each is a checkbox
  const VEERA_OPTIONS = [
    { id:'veera_spy_ema',    label:'SPY 21>200 EMA (5m)',    desc:'Primary trend filter — SPY must be in uptrend (CALL) or downtrend (PUT)',  tf:'5 mins' },
    { id:'veera_vix_ema',    label:'VIX 5<12 EMA (5m)',      desc:'Fear gauge aligned — VIX falling (CALL) or rising (PUT)',                  tf:'5 mins' },
    { id:'veera_macd',       label:'MACD Fast>Slow (10m)',   desc:'SPX momentum confirmed — MACD above signal (CALL) or below (PUT)',         tf:'10 mins' },
    { id:'veera_ema_slope',  label:'EMA21 Slope (5m)',       desc:'SPX EMA21 trending in direction — not flat',                               tf:'5 mins' },
    { id:'veera_adx',        label:'ADX > 20 (5m)',          desc:'Trend strength confirmed — not chop',                                      tf:'5 mins' },
    { id:'veera_es_align',   label:'ES 5>12 EMA (10m)',      desc:'ES futures confirming direction',                                          tf:'10 mins' },
    { id:'veera_nq_align',   label:'NQ 5>12 EMA (10m)',      desc:'NQ tech futures confirming direction',                                     tf:'10 mins' },
    { id:'veera_qqq_align',  label:'QQQ 5>12 EMA (10m)',     desc:'QQQ ETF confirming direction',                                             tf:'10 mins' },
    { id:'veera_vix_21_200', label:'VIX 21<200 EMA (5m)',    desc:'VIX in long-term downtrend — low fear environment',                        tf:'5 mins' },
    { id:'veera_stoch',      label:'Stochastic K>D (10m)',   desc:'SPX stochastic momentum aligned',                                          tf:'10 mins' },
    { id:'veera_vix_12_5',   label:'VIX 12>5 EMA (10m)',     desc:'VIX falling on 10-min — fear dropping (CALL)',                             tf:'10 mins' },
  ]
  const [selected, setSelected] = useState<Set<string>>(new Set(['veera_spy_ema','veera_vix_ema','veera_macd','veera_ema_slope','veera_adx']))

  function toggle(id: string) {
    setSelected(prev => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id); else next.add(id)
      return next
    })
  }

  function buildRuleSet(): RuleSet {
    const name = stratName.trim() || `${trigSym} EMA${trigFast}×${trigSlow} ${direction} + ${selected.size} Veera`
    const rules: RuleDef[] = [
      // Trigger: EMA cross on chosen instrument
      { id: uid(), type: 'ema_cross', name: `${trigSym} EMA${trigFast}×${trigSlow}`, params: {
        symbol: trigSym, timeframe: trigTf,
        period_a: trigFast, period_b: trigSlow,
        operator: direction === 'CALL' ? 'crosses_above' : 'crosses_below',
      }},
      // Selected Veera conditions
      ...VEERA_OPTIONS.filter(v => selected.has(v.id)).map(v => ({
        id: uid(), type: v.id, name: v.label, params: { timeframe: v.tf }
      }))
    ]
    return { id: uid(), name, direction, timeframe: trigTf, rules }
  }

  const sel = (val: string, opts: string[], set: (v: string) => void, color?: string) => (
    <select value={val} onChange={e => set(e.target.value)}
      style={{ background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:6, color:color||T.txt, padding:'6px 10px', fontSize:12, fontFamily:T.font, width:'100%' }}>
      {opts.map(o => <option key={o}>{o}</option>)}
    </select>
  )

  return (
    <div style={{ display:'grid', gap:10 }}>
      {/* Header */}
      <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.gold}44`, borderRadius:10, padding:'16px 20px' }}>
        <div style={{ fontSize:13, fontWeight:800, color:T.gold, marginBottom:4 }}>🧙 Strategy Wizard</div>
        <div style={{ fontSize:10, color:T.muted }}>
          Build any strategy in 3 steps: pick your trigger → add Veera conditions → simulate with wealth model
        </div>
        {/* Step indicator */}
        <div style={{ display:'flex', gap:0, marginTop:14, alignItems:'center' }}>
          {[1,2,3].map(s => (
            <div key={s} style={{ display:'flex', alignItems:'center', flex:1 }}>
              <div onClick={() => s < step && setStep(s)} style={{
                width:32, height:32, borderRadius:'50%', display:'flex', alignItems:'center', justifyContent:'center',
                background: step===s ? T.gold : step>s ? T.green : T.bgPanel,
                color: step===s ? '#0f172a' : step>s ? '#0f172a' : T.dim,
                fontSize:13, fontWeight:800, cursor: s < step ? 'pointer' : 'default',
                border: `2px solid ${step===s ? T.gold : step>s ? T.green : T.border}`,
                boxShadow: step===s ? `0 0 12px ${T.gold}66` : 'none',
                transition:'all 0.2s', flexShrink:0,
              }}>
                {step > s ? '✓' : s}
              </div>
              <div style={{ marginLeft:8, flex:1 }}>
                <div style={{ fontSize:10, fontWeight:700, color: step===s ? T.gold : step>s ? T.green : T.dim }}>
                  {s===1 ? 'Trigger Signal' : s===2 ? 'Veera Conditions' : 'Review & Run'}
                </div>
                <div style={{ fontSize:8, color:T.dim }}>
                  {s===1 ? 'Instrument + EMA cross' : s===2 ? 'Filter conditions' : 'Simulate + validate'}
                </div>
              </div>
              {s < 3 && <div style={{ width:24, height:1, background:step>s?T.green:T.border, margin:'0 8px', flexShrink:0 }} />}
            </div>
          ))}
        </div>
      </div>

      {/* Step 1 — Trigger */}
      {step === 1 && (
        <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'16px 20px' }}>
          <SH label="Step 1 — Choose your trigger signal" />
          <div style={{ fontSize:10, color:T.muted, marginBottom:16 }}>
            This is the primary entry signal. The EMA cross on your chosen instrument fires the trade.
          </div>

          {/* Direction */}
          <div style={{ marginBottom:14 }}>
            <div style={{ fontSize:9, color:T.dim, marginBottom:6 }}>Trade Direction</div>
            <div style={{ display:'flex', gap:8 }}>
              {(['CALL','PUT'] as const).map(d => (
                <button key={d} onClick={() => setDir(d)} style={{
                  flex:1, padding:'10px', borderRadius:8, cursor:'pointer', fontWeight:800, fontSize:13,
                  background: direction===d ? (d==='CALL'?'#0d2010':'#200d0d') : T.bgPanel,
                  border: `2px solid ${direction===d ? (d==='CALL'?T.green:T.red) : T.border}`,
                  color: direction===d ? (d==='CALL'?T.green:T.red) : T.dim,
                  boxShadow: direction===d ? `0 0 10px ${d==='CALL'?T.green:T.red}44` : 'none',
                }}>
                  {d==='CALL' ? '↑ CALL (Bullish)' : '↓ PUT (Bearish)'}
                </button>
              ))}
            </div>
          </div>

          {/* Instrument + timeframe */}
          <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:12, marginBottom:14 }}>
            <div>
              <div style={{ fontSize:9, color:T.dim, marginBottom:6 }}>Instrument</div>
              {sel(trigSym, SYMS_W, setTrigSym)}
              <div style={{ fontSize:8, color:T.dim, marginTop:4 }}>
                {trigSym==='SPX'?'S&P 500 cash index':trigSym==='ES'?'S&P 500 futures':trigSym==='NQ'?'Nasdaq futures':trigSym==='VIX'?'Volatility index':trigSym==='SPY'?'S&P 500 ETF':'Nasdaq ETF'}
              </div>
            </div>
            <div>
              <div style={{ fontSize:9, color:T.dim, marginBottom:6 }}>Timeframe</div>
              {sel(trigTf, TFS_W, setTrigTf)}
            </div>
          </div>

          {/* EMA periods */}
          <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:12, marginBottom:16 }}>
            <div>
              <div style={{ fontSize:9, color:T.dim, marginBottom:6 }}>Fast EMA period</div>
              <input type="number" value={trigFast} onChange={e=>setTrigFast(Number(e.target.value))}
                style={{ background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'6px 10px', fontSize:12, width:'100%', fontFamily:T.font }} />
            </div>
            <div>
              <div style={{ fontSize:9, color:T.dim, marginBottom:6 }}>Slow EMA period</div>
              <input type="number" value={trigSlow} onChange={e=>setTrigSlow(Number(e.target.value))}
                style={{ background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'6px 10px', fontSize:12, width:'100%', fontFamily:T.font }} />
            </div>
          </div>

          {/* Preview */}
          <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:8, padding:'10px 14px', marginBottom:16, fontSize:10, color:T.muted }}>
            <span style={{ color:T.dim }}>Signal fires when: </span>
            <span style={{ color:direction==='CALL'?T.green:T.red, fontWeight:700 }}>
              {trigSym} EMA{trigFast} crosses {direction==='CALL'?'above':'below'} EMA{trigSlow} on {trigTf}
            </span>
          </div>

          <button onClick={() => setStep(2)} style={{
            background:`linear-gradient(135deg,${T.gold},${T.amber})`, border:'none', borderRadius:8,
            color:'#0f172a', padding:'10px 28px', fontSize:12, fontWeight:800, cursor:'pointer', fontFamily:T.font,
          }}>
            Next: Add Veera Conditions →
          </button>
        </div>
      )}

      {/* Step 2 — Veera conditions */}
      {step === 2 && (
        <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'16px 20px' }}>
          <SH label="Step 2 — Add Veera conditions (AND logic)" right={
            <span style={{ fontSize:9, color:T.dim }}>{selected.size} selected</span>
          } />
          <div style={{ fontSize:10, color:T.muted, marginBottom:14 }}>
            Each condition you check must ALSO be true for the signal to fire. More conditions = fewer but higher-quality signals.
            Start with the top 5 (pre-selected) — these are your proven Veera Rules.
          </div>

          {/* Quick presets */}
          <div style={{ display:'flex', gap:8, marginBottom:14, flexWrap:'wrap' }}>
            <button onClick={() => setSelected(new Set(['veera_spy_ema','veera_vix_ema','veera_macd','veera_ema_slope','veera_adx']))}
              style={{ fontSize:9, background:`${T.gold}15`, border:`1px solid ${T.goldDim}`, borderRadius:6, color:T.gold, padding:'4px 10px', cursor:'pointer' }}>
              ⭐ Standard (5 rules)
            </button>
            <button onClick={() => setSelected(new Set(['veera_spy_ema','veera_vix_ema','veera_macd','veera_ema_slope','veera_adx','veera_es_align','veera_nq_align']))}
              style={{ fontSize:9, background:`${T.cyan}15`, border:`1px solid ${T.cyan}44`, borderRadius:6, color:T.cyan, padding:'4px 10px', cursor:'pointer' }}>
              🏆 Elite (7 rules + ES/NQ)
            </button>
            <button onClick={() => setSelected(new Set(['veera_vix_ema','veera_adx']))}
              style={{ fontSize:9, background:`${T.green}15`, border:`1px solid ${T.green}44`, borderRadius:6, color:T.green, padding:'4px 10px', cursor:'pointer' }}>
              🔓 Minimal (2 rules)
            </button>
            <button onClick={() => setSelected(new Set())}
              style={{ fontSize:9, background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:6, color:T.dim, padding:'4px 10px', cursor:'pointer' }}>
              Clear all
            </button>
          </div>

          <div style={{ display:'grid', gap:6, marginBottom:16 }}>
            {VEERA_OPTIONS.map(v => {
              const on = selected.has(v.id)
              return (
                <div key={v.id} onClick={() => toggle(v.id)}
                  style={{ background: on ? `${T.gold}0d` : T.bgPanel, border:`1px solid ${on?T.goldDim:T.border}`,
                    borderRadius:8, padding:'10px 14px', cursor:'pointer', display:'flex', alignItems:'flex-start', gap:10, transition:'all 0.15s' }}>
                  <div style={{ width:18, height:18, borderRadius:4, border:`2px solid ${on?T.gold:T.darker}`,
                    background:on?T.gold:'transparent', flexShrink:0, marginTop:1,
                    display:'flex', alignItems:'center', justifyContent:'center', fontSize:11, color:'#0f172a', fontWeight:900 }}>
                    {on ? '✓' : ''}
                  </div>
                  <div style={{ flex:1 }}>
                    <div style={{ fontSize:11, fontWeight:700, color:on?T.gold:T.txt }}>{v.label}</div>
                    <div style={{ fontSize:9, color:T.dim, marginTop:2 }}>{v.desc}</div>
                  </div>
                  <div style={{ fontSize:8, color:T.dim, flexShrink:0, marginTop:2 }}>{v.tf}</div>
                </div>
              )
            })}
          </div>

          <div style={{ display:'flex', gap:8 }}>
            <button onClick={() => setStep(1)} style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:8, color:T.muted, padding:'10px 20px', fontSize:11, cursor:'pointer' }}>
              ← Back
            </button>
            <button onClick={() => setStep(3)} style={{
              background:`linear-gradient(135deg,${T.gold},${T.amber})`, border:'none', borderRadius:8,
              color:'#0f172a', padding:'10px 28px', fontSize:12, fontWeight:800, cursor:'pointer', fontFamily:T.font, flex:1,
            }}>
              Next: Review & Run →
            </button>
          </div>
        </div>
      )}

      {/* Step 3 — Review + Run */}
      {step === 3 && (
        <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'16px 20px' }}>
          <SH label="Step 3 — Review your strategy" />

          {/* Strategy summary */}
          <div style={{ background:T.bgPanel, border:`1px solid ${T.gold}33`, borderRadius:10, padding:'14px 18px', marginBottom:14 }}>
            <div style={{ display:'flex', alignItems:'center', gap:10, marginBottom:10 }}>
              <span style={{ fontSize:16, fontWeight:900, color:direction==='CALL'?T.green:T.red }}>
                {direction==='CALL'?'↑':'↓'} {direction}
              </span>
              <span style={{ fontSize:13, fontWeight:700, color:T.txt }}>
                {trigSym} EMA{trigFast}×{trigSlow} on {trigTf}
              </span>
            </div>
            <div style={{ fontSize:10, color:T.muted, marginBottom:10 }}>
              <span style={{ color:T.dim }}>Fires when: </span>
              {trigSym} EMA{trigFast} crosses {direction==='CALL'?'above':'below'} EMA{trigSlow} on {trigTf}
            </div>
            <div style={{ fontSize:10, color:T.dim, marginBottom:6 }}>AND all these conditions are true:</div>
            <div style={{ display:'flex', flexWrap:'wrap', gap:6 }}>
              {VEERA_OPTIONS.filter(v => selected.has(v.id)).map(v => (
                <span key={v.id} style={{ fontSize:9, background:`${T.gold}15`, border:`1px solid ${T.goldDim}`, borderRadius:4, padding:'2px 8px', color:T.gold }}>
                  {v.label}
                </span>
              ))}
              {selected.size === 0 && <span style={{ fontSize:9, color:T.dim }}>No conditions — signal fires on EMA cross alone</span>}
            </div>
          </div>

          {/* Name input */}
          <div style={{ marginBottom:14 }}>
            <div style={{ fontSize:9, color:T.dim, marginBottom:6 }}>Strategy name (optional)</div>
            <input value={stratName} onChange={e => setName(e.target.value)}
              placeholder={`${trigSym} EMA${trigFast}×${trigSlow} ${direction} + ${selected.size} Veera`}
              style={{ background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'8px 12px', fontSize:12, width:'100%', fontFamily:T.font }} />
          </div>

          {/* What happens next */}
          <div style={{ background:`${T.cyan}0d`, border:`1px solid ${T.cyan}33`, borderRadius:8, padding:'10px 14px', marginBottom:14, fontSize:10, color:T.muted }}>
            <div style={{ color:T.cyan, fontWeight:700, marginBottom:6 }}>What happens when you click Run:</div>
            <div style={{ lineHeight:1.8 }}>
          <span style={{ color:T.gold }}>1.</span> Replays every trading day from {startDate} to {endDate} using real IBKR bar data (~15 min)<br/>
              <span style={{ color:T.gold }}>2.</span> Counts every time your signal fired — and whether the trade would have won or lost<br/>
              <span style={{ color:T.gold }}>3.</span> Simulates the WM235K wealth journey: starting at $5,000, does it reach the goal?<br/>
              <span style={{ color:T.gold }}>4.</span> Scores the strategy 0-100 — tells you if it's ready to trade live
            </div>
          </div>

          <div style={{ display:'flex', gap:8 }}>
            <button onClick={() => setStep(2)} style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:8, color:T.muted, padding:'10px 20px', fontSize:11, cursor:'pointer' }}>
              ← Back
            </button>
            <button onClick={() => {
              const rs = buildRuleSet()
              onRun(rs)
            }} style={{
              background:`linear-gradient(135deg,${T.gold},${T.amber})`, border:'none', borderRadius:8,
              color:'#0f172a', padding:'12px 0', fontSize:13, fontWeight:900, cursor:'pointer', fontFamily:T.font, flex:1,
              boxShadow:`0 0 20px ${T.gold}44`,
            }}>
              ▶ Run Simulation + Wealth Model ({startDate} → {endDate})
            </button>
          </div>
        </div>
      )}
    </div>
  )
}


// ─── AI Discovery Panel ───────────────────────────────────────────────────────
function AiDiscoveryPanel({ hasData, onLoad, startDate, endDate }: { hasData:boolean; onLoad:(rs:Record<string,unknown>)=>void; startDate:string; endDate:string }) {
  const [running, setRunning] = useState(false)
  const [strategies, setStrategies] = useState<AiStrategy[]>([])
  const [error, setError] = useState('')
  const [minWR, setMinWR] = useState(70)
  const [targetPct, setTargetPct] = useState(0.07)
  const [customAsk, setCustomAsk] = useState('')
  const [cachedRange, setCachedRange] = useState<string>('')

  useEffect(() => {
    fetch(apiUrl('/api/backtest/discover/cached')).then(r=>r.json())
      .then(d => {
        if (d.strategies?.length>0) {
          setStrategies(d.strategies)
          setCachedRange(d.date_range || '')
        }
      }).catch(()=>{})
  }, [])

  // Compute date range label
  const dateLabel = (() => {
    if (!startDate || !endDate) return '2yr dataset'
    const s = new Date(startDate), e = new Date(endDate)
    const months = Math.round((e.getTime() - s.getTime()) / (30 * 86400000))
    return `${months}mo dataset (${startDate} → ${endDate})`
  })()

  async function run() {
    setRunning(true); setError('')
    try {
      const r = await fetch(apiUrl('/api/backtest/discover'), {
        method:'POST', headers:{'Content-Type':'application/json'},
        body: JSON.stringify({
          min_win_rate_pct: minWR,
          target_move_pct: targetPct,
          min_occurrences: 20,
          custom_prompt: customAsk.trim() || null,
          start_date: startDate,
          end_date: endDate,
        })
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail||'Discovery failed')
      setStrategies(d.strategies)
      setCachedRange(`${startDate} → ${endDate}`)
    } catch(e:unknown) { setError(e instanceof Error?e.message:String(e)) }
    finally { setRunning(false) }
  }

  return (
    <div>
      {/* Config bar */}
      <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.goldDim}`, borderRadius:10, padding:'14px 18px', marginBottom:10 }}>
        <SH label="🤖 AI Strategy Discovery" />
        <div style={{ fontSize:9, color:T.muted, marginBottom:12 }}>
          AI pattern search reads {dateLabel} · finds indicator combinations with ≥{minWR}% WR · validates through WM235K
          {cachedRange && cachedRange !== `${startDate} → ${endDate}` && (
            <span style={{ color:T.amber, marginLeft:8 }}>⚠ Cached results from {cachedRange} — re-run for current range</span>
          )}
        </div>
        <div style={{ display:'flex', gap:10, alignItems:'flex-end', flexWrap:'wrap' }}>
          {[
            { label:'Min WR %', val:minWR, set:(v:number)=>setMinWR(v), step:1 },
            { label:'Target move %', val:targetPct, set:(v:number)=>setTargetPct(v), step:0.01 },
          ].map(f => (
            <div key={f.label}>
              <div style={{ fontSize:8, color:T.dim, marginBottom:3 }}>{f.label}</div>
              <input type="number" step={f.step} value={f.val}
                onChange={e=>f.set(Number(e.target.value))}
                style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'5px 8px', fontSize:11, fontFamily:T.font, width:80 }} />
            </div>
          ))}
          <button onClick={run} disabled={running||!hasData} style={{
            background:running?T.bgPanel:`linear-gradient(135deg,${T.gold},${T.amber})`,
            border:`1px solid ${T.goldDim}`, borderRadius:8, color:running?T.dim:'#0f172a',
            padding:'7px 18px', fontSize:11, fontWeight:800, cursor:running||!hasData?'default':'pointer',
            fontFamily:T.font, opacity:running||!hasData?0.6:1
          }}>
            {running ? '⏳ Analysing…' : strategies.length>0 ? '↺ Re-run' : '⚡ Discover'}
          </button>
        </div>
        {/* Custom AI question */}
        <div style={{ marginTop:10 }}>
          <div style={{ fontSize:8, color:T.dim, marginBottom:3 }}>
            Custom Ask (optional) — e.g. "find bullish patterns that work in trend days with VIX above 18"
          </div>
          <div style={{ display:'flex', gap:8 }}>
            <input
              value={customAsk}
              onChange={e => setCustomAsk(e.target.value)}
              placeholder="Describe what you're looking for in plain English…"
              style={{ flex:1, background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'6px 10px', fontSize:11, fontFamily:T.font }}
              onKeyDown={e => e.key === 'Enter' && !running && hasData && run()}
            />
            {customAsk.trim() && (
              <button onClick={() => setCustomAsk('')} style={{ background:'none', border:`1px solid ${T.border}`, borderRadius:6, color:T.dim, padding:'5px 10px', cursor:'pointer', fontSize:10 }}>✕ clear</button>
            )}
          </div>
        </div>
        {error && <div style={{ color:T.red, fontSize:10, marginTop:8 }}>✗ {error}</div>}
      </div>

      {strategies.length===0 && !running && (
        <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10, padding:40, textAlign:'center', color:T.dim }}>
          <div style={{ fontSize:36, marginBottom:10 }}>🔬</div>
          <div style={{ fontSize:13, fontWeight:700, color:T.muted }}>No strategies discovered yet</div>
          <div style={{ fontSize:10, marginTop:6 }}>Click "Discover" to run AI pattern search on {dateLabel}</div>
        </div>
      )}

      {strategies.length>0 && (
        <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
          <SH label={`${strategies.length} Discovered Strategies — ranked by TQS`}
            right={<span style={{ fontSize:8, color:T.dim }}>Click Load → to add to Rule Builder</span>} />
          {strategies.map(s => {
            const fc = flowColor(s.wealth_flow)
            const tc = tqsColor(s.tqs)
            return (
              <div key={s.rank} style={{ background:T.bgPanel, border:`1px solid ${tc}22`, borderRadius:8, padding:'12px 14px', marginBottom:8 }}>
                <div style={{ display:'flex', gap:12, alignItems:'flex-start' }}>
                  <div style={{ background:`${tc}22`, borderRadius:8, padding:'6px 10px', textAlign:'center', minWidth:50 }}>
                    <div style={{ fontSize:18, fontWeight:900, color:tc, fontFamily:T.font }}>{s.tqs.toFixed(0)}</div>
                    <div style={{ fontSize:7, color:T.dim }}>TQS</div>
                  </div>
                  <div style={{ flex:1 }}>
                    <div style={{ display:'flex', gap:8, alignItems:'center', marginBottom:4 }}>
                      <span style={{ fontSize:11, fontWeight:700, color:T.txt }}>#{s.rank} {s.name}</span>
                      <span style={{ fontSize:9, fontWeight:700, padding:'2px 6px', borderRadius:4, background:s.direction==='CALL'?'#0d2010':'#200d0d', color:s.direction==='CALL'?T.green:T.red }}>
                        {s.direction}
                      </span>
                    </div>
                    <div style={{ fontSize:9, color:T.muted, marginBottom:6 }}>{s.description}</div>
                    <div style={{ display:'flex', gap:14, flexWrap:'wrap', fontSize:9 }}>
                      <span><span style={{ color:T.dim }}>WR: </span><span style={{ fontWeight:800, color:wrColor(s.win_rate), fontFamily:T.font }}>{s.win_rate.toFixed(1)}%</span></span>
                      <span><span style={{ color:T.dim }}>Occ: </span><span style={{ color:T.txt }}>{s.occurrences}×/2yr</span></span>
                      <span><span style={{ color:T.dim }}>Wealth: </span><span style={{ fontWeight:700, color:fc }}>{flowLabel(s.wealth_flow)}</span></span>
                    </div>
                    <div style={{ display:'flex', gap:5, flexWrap:'wrap', marginTop:8 }}>
                      {s.features.map(f => (
                        <span key={f} style={{ fontSize:8, background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:3, padding:'1px 6px', color:T.dim }}>{f}</span>
                      ))}
                    </div>
                  </div>
                  <button onClick={()=>onLoad(s.rule_set)} style={{
                    background:`${T.gold}22`, border:`1px solid ${T.goldDim}`, borderRadius:7,
                    color:T.gold, padding:'7px 12px', fontSize:10, fontWeight:700,
                    cursor:'pointer', whiteSpace:'nowrap', fontFamily:T.font
                  }}>Load →</button>
                </div>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}


// ─── Strategy Amplifier Panel ─────────────────────────────────────────────────
const SYMS = ['SPX','ES','NQ','SPY','QQQ','VIX']
const TFS  = ['1 min','2 mins','5 mins','10 mins','30 mins','1 hr']

function AmplifierPanel({ hasData, onLoad, startDate, endDate }: { hasData:boolean; onLoad:(rs:Record<string,unknown>)=>void; startDate:string; endDate:string }) {
  const [sym, setSym] = useState('SPX')
  const [tf, setTf]   = useState('10 mins')
  const [fast, setFast]   = useState(5)
  const [slow, setSlow]   = useState(12)
  const [dir, setDir]     = useState<'CALL'|'PUT'>('CALL')
  const [targetWR, setTargetWR] = useState(75)
  const [running, setRunning] = useState(false)
  const [result, setResult]   = useState<AmplifyResult|null>(null)
  const [error, setError]     = useState('')

  const dateLabel = (() => {
    if (!startDate || !endDate) return '2yr data'
    const months = Math.round((new Date(endDate).getTime() - new Date(startDate).getTime()) / (30 * 86400000))
    return `${months}mo data (${startDate} → ${endDate})`
  })()

  async function run() {
    setRunning(true); setError(''); setResult(null)
    try {
      const r = await fetch(apiUrl('/api/backtest/amplify'), {
        method:'POST', headers:{'Content-Type':'application/json'},
        body: JSON.stringify({ seed_symbol:sym, seed_timeframe:tf, seed_ema_fast:fast, seed_ema_slow:slow, seed_direction:dir, target_wr:targetWR, min_occurrences:20, start_date:startDate, end_date:endDate })
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail||'Amplify failed')
      setResult(d)
    } catch(e:unknown) { setError(e instanceof Error?e.message:String(e)) }
    finally { setRunning(false) }
  }

  const sel = (val:string|number, set:(v:any)=>void, opts:string[]) => (
    <select value={String(val)} onChange={e=>set(e.target.value)}
      style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'5px 8px', fontSize:11, fontFamily:T.font, width:'100%' }}>
      {opts.map(o=><option key={o}>{o}</option>)}
    </select>
  )
  const num = (val:number, set:(v:number)=>void) => (
    <input type="number" value={val} onChange={e=>set(Number(e.target.value))}
      style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'5px 8px', fontSize:11, fontFamily:T.font, width:'100%' }} />
  )

  return (
    <div>
      <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.green}33`, borderRadius:10, padding:'14px 18px', marginBottom:10 }}>
        <SH label="⚡ Strategy Amplifier" />
        <div style={{ fontSize:9, color:T.muted, marginBottom:12 }}>
          Give a seed signal → AI drills {dateLabel} → finds conditions that boost WR to {targetWR}%+
        </div>
        <div style={{ display:'grid', gridTemplateColumns:'repeat(6,1fr)', gap:10, marginBottom:12 }}>
          {[
            { label:'Symbol',   node: sel(sym, setSym, SYMS) },
            { label:'Timeframe',node: sel(tf,  setTf,  TFS) },
            { label:'Fast EMA', node: num(fast, setFast) },
            { label:'Slow EMA', node: num(slow, setSlow) },
            { label:'Direction',node: (
              <select value={dir} onChange={e=>setDir(e.target.value as any)}
                style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:6, color:dir==='CALL'?T.green:T.red, padding:'5px 8px', fontSize:11, fontWeight:800, fontFamily:T.font, width:'100%' }}>
                <option value="CALL">↑ CALL</option>
                <option value="PUT">↓ PUT</option>
              </select>
            )},
            { label:'Target WR%', node: num(targetWR, setTargetWR) },
          ].map(f => (
            <div key={f.label}>
              <div style={{ fontSize:8, color:T.dim, marginBottom:3 }}>{f.label}</div>
              {f.node}
            </div>
          ))}
        </div>
        {/* Seed preview */}
        <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:6, padding:'7px 12px', marginBottom:12, fontSize:9, color:T.muted }}>
          <span style={{ color:T.dim }}>Seed: </span>
          <span style={{ color:dir==='CALL'?T.green:T.red, fontWeight:700 }}>
            {sym} EMA{fast} crosses {dir==='CALL'?'above':'below'} EMA{slow} on {tf} → {dir}
          </span>
          <span style={{ color:T.dim, marginLeft:10 }}>AI will find what else needs to be true to hit {targetWR}%+</span>
        </div>
        <button onClick={run} disabled={running||!hasData} style={{
          background:running?T.bgPanel:`linear-gradient(135deg,${T.green}99,${T.green})`,
          border:'none', borderRadius:8, color:running?T.dim:'#0f172a',
          padding:'8px 24px', fontSize:12, fontWeight:800, cursor:running||!hasData?'default':'pointer',
          fontFamily:T.font, opacity:running||!hasData?0.6:1
        }}>
          {running ? `⏳ Drilling ${dateLabel}…` : '⚡ Find Winning Conditions'}
        </button>
        {error && <div style={{ color:T.red, fontSize:10, marginTop:8 }}>✗ {error}</div>}
      </div>

      {result?.status==='ok' && (
        <div>
          {/* Summary hero */}
          <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${wrColor(result.final_wr)}44`, borderRadius:10, padding:'14px 18px', marginBottom:10 }}>
            <SH label="Amplifier Results" />
            <div style={{ display:'grid', gridTemplateColumns:'repeat(4,1fr)', gap:10, marginBottom:14 }}>
              {[
                { label:'Baseline WR',  val:`${result.baseline_wr.toFixed(1)}%`, sub:`${result.baseline_count} signals (seed only)`,   color:wrColor(result.baseline_wr) },
                { label:'Amplified WR', val:`${result.final_wr.toFixed(1)}%`,    sub:`${result.final_count} signals (with conditions)`, color:wrColor(result.final_wr) },
                { label:'Per Year',     val:`~${result.per_year}`,               sub:'signals/year',                                    color:T.txt },
                { label:'WR Lift',      val:`+${(result.final_wr-result.baseline_wr).toFixed(1)}pp`, sub:'win rate improvement',       color:T.green },
              ].map(s => <StatChip key={s.label} label={s.label} value={s.val} color={s.color} />)}
            </div>
            {result.added_conditions.length>0 && (
              <div style={{ display:'flex', gap:8, flexWrap:'wrap', marginBottom:12 }}>
                <span style={{ fontSize:9, background:'#0d2010', border:`1px solid ${T.green}44`, borderRadius:5, padding:'3px 8px', color:T.green, fontWeight:700 }}>
                  SEED: {sym} EMA{fast}×{slow} {dir}
                </span>
                {result.added_conditions.map(c => (
                  <span key={c} style={{ fontSize:9, background:T.bgPanel, border:`1px solid ${T.goldDim}`, borderRadius:5, padding:'3px 8px', color:T.gold }}>
                    AND: {c.replace(/_/g,' ')}
                  </span>
                ))}
              </div>
            )}
            <div style={{ fontSize:10, color:result.final_wr>=85?T.green:T.amber, marginBottom:12 }}>{result.interpretation}</div>
            <button onClick={()=>onLoad(result.rule_set)} style={{ background:`${T.gold}22`, border:`1px solid ${T.goldDim}`, borderRadius:7, color:T.gold, padding:'7px 16px', fontSize:11, fontWeight:700, cursor:'pointer', fontFamily:T.font }}>
              Load into Rule Builder →
            </button>
          </div>

          {result.drill_results.length>0 && (
            <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
              <SH label="All Conditions Tested — ranked by WR when added to seed" />
              <div className="wealth-table-wrap" style={{ maxHeight:320 }}>
                <table className="wealth-table">
                  <thead><tr>
                    {['Condition','N (when seed fires)','Win Rate','Lift vs baseline'].map(h => <th key={h}>{h}</th>)}
                  </tr></thead>
                  <tbody>
                    {result.drill_results.map(d => (
                      <tr key={d.condition} style={{ borderBottom:`1px solid ${T.borderDim}` }}>
                        <td style={{ color:T.cyan, fontFamily:T.font }}>{d.condition.replace(/_/g,' ')}</td>
                        <td style={{ color:T.muted }}>{d.occurrences}×</td>
                        <td style={{ fontWeight:800, color:wrColor(d.win_rate), fontFamily:T.font }}>{d.win_rate.toFixed(1)}%</td>
                        <td style={{ fontWeight:700, color:d.lift>5?T.green:d.lift>0?T.amber:T.dim, fontFamily:T.font }}>+{d.lift.toFixed(1)}pp</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>
      )}
      {result?.status==='insufficient' && (
        <div style={{ background:T.bgPanel, border:`1px solid ${T.red}44`, borderRadius:10, padding:'14px 18px' }}>
          <div style={{ fontSize:12, fontWeight:700, color:T.red, marginBottom:6 }}>Not Enough Signals</div>
          <div style={{ fontSize:10, color:T.muted }}>{result.message}</div>
        </div>
      )}
    </div>
  )
}


// ─── RuleSetEditor ────────────────────────────────────────────────────────────
function RuleSetEditor({ rs, catalogue, onUpdate, onRemove, onAddRule, onRemoveRule, onUpdateParam }:
  { rs:RuleSet; catalogue:CatalogueData|null; onUpdate:(p:Partial<RuleSet>)=>void; onRemove:()=>void
    onAddRule:(rt:RuleType)=>void; onRemoveRule:(id:string)=>void
    onUpdateParam:(ruleId:string,key:string,val:string|number)=>void }) {
  const [pick, setPick] = useState(false)
  const sel = (v:string, opts:string[], set:(s:string)=>void, color?:string) => (
    <select value={v} onChange={e=>set(e.target.value)}
      style={{ background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:5, color:color||T.txt, padding:'4px 8px', fontSize:11, fontFamily:T.font }}>
      {opts.map(o=><option key={o}>{o}</option>)}
    </select>
  )
  return (
    <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10, padding:'12px 14px', marginBottom:10 }}>
      <div style={{ display:'flex', gap:8, marginBottom:10, alignItems:'center' }}>
        <input value={rs.name} onChange={e=>onUpdate({name:e.target.value})}
          style={{ background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'5px 10px', fontSize:12, fontWeight:700, flex:1, fontFamily:T.font }} placeholder="Strategy name" />
        {sel(rs.direction, ['CALL','PUT'], v=>onUpdate({direction:v as any}), rs.direction==='CALL'?T.green:T.red)}
        {sel(rs.timeframe, catalogue?.timeframes??TFS, v=>onUpdate({timeframe:v}))}
        <button onClick={onRemove} style={{ background:'none', border:`1px solid ${T.red}44`, color:T.red, borderRadius:6, padding:'4px 10px', cursor:'pointer', fontSize:11 }}>✕</button>
      </div>

      {rs.rules.length===0 && (
        <div style={{ color:T.dim, fontSize:10, padding:'6px 0' }}>No rules yet — all rules use AND logic</div>
      )}
      {rs.rules.map((rule,idx) => {
        const rt = catalogue?.rule_types.find(r=>r.type===rule.type)
        return (
          <div key={rule.id} style={{ background:T.bgDeep, borderRadius:7, padding:'9px 11px', marginBottom:7, border:`1px solid ${T.border}` }}>
            <div style={{ display:'flex', alignItems:'center', gap:8, marginBottom:7 }}>
              <span style={{ fontSize:9, color:T.dim, background:T.bgPanel, borderRadius:3, padding:'1px 5px' }}>AND {idx+1}</span>
              <span style={{ fontSize:11, fontWeight:700, color:T.gold, flex:1 }}>{rt?.label??rule.type}</span>
              <button onClick={()=>onRemoveRule(rule.id)} style={{ background:'none', border:'none', color:T.dim, cursor:'pointer', fontSize:13, padding:'0 4px' }}>✕</button>
            </div>
            <div style={{ display:'flex', flexWrap:'wrap', gap:10 }}>
              {(rt?.params??[]).map(p => (
                <div key={p.name} style={{ minWidth:110 }}>
                  <div style={{ fontSize:9, color:T.dim, marginBottom:3 }}>{p.label??p.name}</div>
                  {p.type==='select'||p.type==='symbol_select'||p.type==='tf_select' ? (
                    <select value={String(rule.params[p.name]??p.default)} onChange={e=>onUpdateParam(rule.id,p.name,e.target.value)}
                      style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:5, color:T.txt, padding:'4px 8px', fontSize:10, fontFamily:T.font }}>
                      {(p.type==='symbol_select'?SYMS:p.type==='tf_select'?TFS:p.options??[]).map(o=><option key={o}>{o}</option>)}
                    </select>
                  ) : (
                    <input type="number" value={String(rule.params[p.name]??p.default)} onChange={e=>onUpdateParam(rule.id,p.name,Number(e.target.value))}
                      style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:5, color:T.txt, padding:'4px 8px', fontSize:10, fontFamily:T.font, width:72 }} />
                  )}
                </div>
              ))}
            </div>
          </div>
        )
      })}

      <div style={{ position:'relative', marginTop:6 }}>
        <button onClick={()=>setPick(!pick)} style={{ background:T.bgDeep, border:`1px dashed ${T.border}`, borderRadius:7, color:T.dim, padding:'6px 14px', cursor:'pointer', fontSize:10, width:'100%', fontFamily:T.font }}>
          + Add indicator rule
        </button>
        {pick && (
          <div style={{ position:'absolute', top:'110%', left:0, right:0, zIndex:100, background:T.bgAlt, border:`1px solid ${T.border}`, borderRadius:10, padding:10, maxHeight:280, overflowY:'auto' }}>
            {(catalogue?.rule_types??[]).map(rt => (
              <div key={rt.type} onClick={()=>{onAddRule(rt);setPick(false)}}
                style={{ padding:'7px 10px', borderRadius:6, cursor:'pointer', marginBottom:3 }}
                onMouseEnter={e=>(e.currentTarget.style.background=T.bgPanel)}
                onMouseLeave={e=>(e.currentTarget.style.background='transparent')}>
                <div style={{ fontSize:11, fontWeight:700, color:T.txt }}>{rt.label}</div>
                <div style={{ fontSize:9, color:T.dim }}>{rt.description}</div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  )
}

  // ── input/select helpers ───────────────────────────────────────────────────
  const inp = (val:string|number, set:(v:any)=>void, type='text', step?:number) => (
    <input type={type} step={step} value={String(val)} onChange={e=>set(type==='number'?Number(e.target.value):e.target.value)}
      style={{ background:'#0a0f1a', border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'6px 10px', fontSize:11, width:'100%', fontFamily:T.font }} />
  )


// ─── Main Page ────────────────────────────────────────────────────────────────
export function BacktestSimulatorPage() {
  const [catalogue, setCatalogue] = useState<CatalogueData|null>(null)
  const [ruleSets, setRuleSets]   = useState<RuleSet[]>([])
  const [tab, setTab]             = useState<'library'|'builder'|'wizard'|'results'|'discover'|'amplify'|'ask'|'dna'|'validate'|'track'>('wizard')
  const [loading, setLoading]     = useState(false)
  const [result, setResultRaw]    = useState<BacktestResult|null>(() => {
    // Restore last result from localStorage on mount — survives page navigation
    try {
      const saved = localStorage.getItem('bt_last_result')
      return saved ? JSON.parse(saved) : null
    } catch { return null }
  })
  // Wrapper that also persists to localStorage
  function setResult(r: BacktestResult | null) {
    setResultRaw(r)
    try {
      if (r) localStorage.setItem('bt_last_result', JSON.stringify(r))
      else localStorage.removeItem('bt_last_result')
    } catch { /* storage full — ignore */ }
  }
  const [error, setError]         = useState('')
  const [progress, setProgress]   = useState<ProgressEvent|null>(null)
  const [coverage, setCoverage]   = useState<{available_symbols:string[]}|null>(null)
  const abortRef = useRef<AbortController|null>(null)
  const pendingRunRef = useRef<RuleSet[]|null>(null)  // fix wizard race condition
  const [startDate, setStartDate] = useState('2024-04-01')
  const [endDate, setEndDate]     = useState('2026-04-30')
  const [applyVeera, setApply]    = useState(true)
  const [wModel, setWModel]       = useState('WM235K')
  const [minWR, setMinWR]         = useState(85)
  const [maxTrades, setMaxTrades] = useState(150)
  const [targetMove, setTarget]   = useState(0.07)
  const [stopMove, setStop]       = useState(0.14)
  const [selScanners, setSelScan] = useState<string[]>([])
  // Elite v4.0 toggles
  const [tagRegime, setTagRegime]               = useState(true)
  const [applyBlocks, setApplyBlocks]           = useState(true)
  const [useRealOption, setUseRealOption]       = useState(true)
  const [enabledBlocks, setEnabledBlocks]       = useState<Record<string, boolean>>({})
  const [crossMarketVeera, setCrossMarketVeera] = useState(false)
  const [useDeltaModel, setUseDeltaModel]       = useState(true)   // ON by default
  const [minProfitTarget, setMinProfitTarget]   = useState(30.0)   // 30% = Veera's target
  // Phase-aware wealth replay
  const [phaseAware, setPhaseAware]             = useState(false)
  const [lockAfterWins, setLockAfterWins]       = useState(5)
  // Theatre Mode modal state
  const [theatre, setTheatre] = useState<null | { entry_time: string; direction: string; scanner_name: string }>(null)
  // Always-on confidence score — updated whenever Validate panel computes
  const [headerConfidence, setHeaderConfidence] = useState<{ score: number; verdict: string } | null>(null)

  const [backendRunning, setBackendRunning] = useState(false)
  const [askAIPreFill, setAskAIPreFill] = useState('')  // pre-fill for re-research
  // Sidebar advanced filters toggle
  const [showAdvanced, setShowAdvanced] = useState(false)
  // AI Tools sub-tab
  const [aiTool, setAiTool] = useState<'discover'|'amplify'|'ask'|'dna'>('discover')

  // Fix wizard race condition: run backtest after ruleSets state has settled
  useEffect(() => {
    if (pendingRunRef.current && ruleSets.length > 0 && !loading) {
      pendingRunRef.current = null
      runBacktest()
    }
  }, [ruleSets])  // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    fetch(apiUrl('/api/backtest/scanners')).then(r=>r.json()).then(setCatalogue).catch(()=>{})
    fetch(apiUrl('/api/backtest/data')).then(r=>r.json()).then(setCoverage).catch(()=>{})
    // On mount: check if a backtest completed while we were away
    fetch(apiUrl('/api/backtest/status')).then(r=>r.json()).then(st => {
      if (st.running) {
        setBackendRunning(true)
      } else if (st.phase === 'done' || st.phase === 'idle') {
        // Backend has a completed result — fetch it
        fetch(apiUrl('/api/backtest/result')).then(r=>r.json()).then(d => {
          if (d?.status !== 'no_result' && d?.total_signals != null) {
            setResult(d as BacktestResult)
            setTab('results')
          }
        }).catch(()=>{})
      }
    }).catch(()=>{})
  }, [])

  function addRS() {
    setRuleSets(rs=>[...rs,{id:uid(),name:'My Strategy',direction:'CALL' as const,timeframe:'5 mins',rules:[]}])
    setTab('builder')
  }
  function removeRS(id:string) { setRuleSets(rs=>rs.filter(r=>r.id!==id)) }
  function updateRS(id:string, p:Partial<RuleSet>) { setRuleSets(rs=>rs.map(r=>r.id===id?{...r,...p}:r)) }
  function addRule(rsId:string, rt:RuleType) {
    const params:Record<string,string|number>={}
    rt.params.forEach(p=>{params[p.name]=p.default})
    setRuleSets(rs=>rs.map(r=>r.id!==rsId?r:{...r,rules:[...r.rules,{id:uid(),type:rt.type,name:rt.label,params}]}))
  }
  function removeRule(rsId:string,ruleId:string) {
    setRuleSets(rs=>rs.map(r=>r.id!==rsId?r:{...r,rules:r.rules.filter(ru=>ru.id!==ruleId)}))
  }
  function updateParam(rsId:string,ruleId:string,key:string,val:string|number) {
    setRuleSets(rs=>rs.map(r=>r.id!==rsId?r:{...r,rules:r.rules.map(ru=>ru.id!==ruleId?ru:{...ru,params:{...ru.params,[key]:val}})}))
  }

  async function runBacktest() {
    // Validate dates before sending
    if (!startDate || !endDate) {
      setError('Please set both start and end dates before running.')
      return
    }
    const s = new Date(startDate), e = new Date(endDate)
    if (isNaN(s.getTime()) || isNaN(e.getTime())) {
      setError('Invalid date format. Use YYYY-MM-DD (e.g. 2024-04-01).')
      return
    }
    if (e <= s) {
      setError(`End date (${endDate}) must be after start date (${startDate}).`)
      return
    }
    setLoading(true); setError(''); setResult(null)
    setProgress({phase:'loading',pct:0})
    const abort = new AbortController(); abortRef.current = abort
    const useCustom = ruleSets.length>0 && tab==='builder'
    const enabledBlockIds = Object.entries(enabledBlocks)
      .filter(([_,v]) => v !== false).map(([k]) => k)
    const body: Record<string,unknown> = {
      start_date:startDate, end_date:endDate, apply_veera:applyVeera,
      wealth_model:wModel, min_win_rate_pct:minWR, happy_threshold:maxTrades,
      run_wealth_replay:true, target_move_pct:targetMove, stop_move_pct:stopMove,
      tag_regime: tagRegime,
      apply_failure_blocks: applyBlocks,
      enabled_failure_blocks: applyBlocks ? enabledBlockIds : [],
      use_realistic_option_model: useRealOption,
      use_delta_model: useDeltaModel,
      min_profit_target_pct: minProfitTarget,
      enable_cross_market_veera: crossMarketVeera,
      phase_aware_replay: phaseAware,
      foundation_lock_after_wins: lockAfterWins,
    }
    if (useCustom) {
      body.rule_sets = ruleSets.map(rs=>({
        name:rs.name, direction:rs.direction, timeframe:rs.timeframe,
        rules:rs.rules.map(r=>({type:r.type,name:r.name,params:r.params}))
      }))
    } else { body.scanners = selScanners }

    // Fallback: if SSE stream drops the done event, fetch from the /result cache endpoint.
    // This is cheaper and correct — backend already computed and stored the result.
    async function fetchResultFallback() {
      try {
        const r = await fetch(apiUrl('/api/backtest/result'))
        if (!r.ok) return
        const data = await r.json()
        if (data?.status !== 'no_result' && data?.status !== 'error' && data?.total_signals != null) {
          setResult(data); setTab('results'); setLoading(false); setProgress(null)
          return true
        }
      } catch { /* ignore */ }
      return false
    }

    try {
      const resp = await fetch(apiUrl('/api/backtest/run/stream'), {
        method:'POST', headers:{'Content-Type':'application/json'},
        body:JSON.stringify(body), signal:abort.signal,
      })
      if (!resp.ok) {
        const e = await resp.json().catch(()=>({detail:'Failed'}))
        throw new Error(e.detail)
      }
      const reader=resp.body!.getReader(), dec=new TextDecoder()
      let buf=''
      let gotResult = false
      let lastMsgAt = Date.now()
      while(true) {
        const {done,value}=await reader.read()
        if (done) {
          // Stream closed. If we never got a result, the done event was dropped.
          // Poll the backend status to check if it actually finished.
          if (!gotResult) {
            try {
              const st = await fetch(apiUrl('/api/backtest/status')).then(r=>r.json())
              if (st.running === false) {
                // Backend finished — fetch cached result
                setProgress({ phase:'loading', pct:99 })
                const ok = await fetchResultFallback()
                if (!ok) {
                  setError('Backtest completed but result could not be retrieved. Try a shorter date range.')
                  setLoading(false); setProgress(null)
                }
              } else {
                setError('Connection closed unexpectedly. Check logs/main.log.')
                setLoading(false); setProgress(null)
              }
            } catch {
              setError('Connection closed unexpectedly.')
              setLoading(false); setProgress(null)
            }
          }
          break
        }
        buf+=dec.decode(value,{stream:true})
        lastMsgAt = Date.now()
        const lines=buf.split('\n'); buf=lines.pop()??''
        for(const line of lines) {
          if(!line.startsWith('data: ')) continue
          try {
            const evt:ProgressEvent=JSON.parse(line.slice(6))
            if(evt.phase==='heartbeat') continue
            setProgress(evt)
            if(evt.phase==='done'&&evt.result) {
              gotResult = true
              setResult(evt.result); setTab('results'); setLoading(false); setProgress(null)
            }
            if(evt.phase==='error') {
              setError(evt.message??'Failed'); setLoading(false); setProgress(null)
            }
          } catch { /* skip malformed */ }
        }
        // Watchdog: no data for 90s → check status
        if (Date.now() - lastMsgAt > 90000) {
          const st = await fetch(apiUrl('/api/backtest/status')).then(r=>r.json()).catch(()=>({running:true}))
          if (!st.running) {
            await fetchResultFallback()
          } else {            setError('No response from backend for 90 seconds. Cancelling.')
            await fetch(apiUrl('/api/backtest/cancel'), { method:'POST' }).catch(()=>{})
          }
          setLoading(false); setProgress(null)
          break
        }
      }
    } catch(e:unknown) {
      if((e as Error).name!=='AbortError') setError(e instanceof Error?e.message:String(e))
      setLoading(false); setProgress(null)
    }
  }

  function cancel() {
    abortRef.current?.abort()
    // Tell the backend to abort the worker thread too
    fetch(apiUrl('/api/backtest/cancel'), { method: 'POST' }).catch(() => {})
    setLoading(false); setProgress(null)
  }
  function loadToBuilder(rs:Record<string,unknown>) {
    const withId = {
      ...(rs as any),
      id: uid(),
      name: (rs as any).name || 'Discovered Strategy',
      direction: (rs as any).direction || 'CALL',
      timeframe: (rs as any).timeframe || '5 mins',
      rules: ((rs as any).rules ?? []).map((r: any) => ({ ...r, id: uid(), params: r.params ?? {} })),
    }
    setRuleSets(prev => [...prev, withId])
    setTab('builder')
  }

  const avail = coverage?.available_symbols??[]
  const hasData = avail.length>0
  const eliteInputs = (() => {
    const elite = (result as any)?.elite as undefined | {
      n: number; wins: number; win_rate: number; avg_option_profit_on_wins: number;
      regime_breakdown: Record<string, { n: number; win_rate: number }>;
      trades_for_validation: Array<{
        scanner_name:string; direction:string; entry_time:string; outcome:string;
        option_profit_est:number; move_pct:number; regime:string;
      }>
    }
    if (!result || !elite) return null
    const wr = elite.win_rate ?? 0
    const wealth = result.wealth_replay
    const flow = wealth?.flow ?? 'incomplete'
    // Dynamic walk-forward split: last 25% of the date range is OOS
    const d1 = new Date(startDate), d2 = new Date(endDate)
    const totalMs = d2.getTime() - d1.getTime()
    const trainEndMs = d1.getTime() + totalMs * 0.75
    const trainEndDate = new Date(trainEndMs).toISOString().slice(0, 10)
    return {
      trades: elite.trades_for_validation as any,
      win_rate: wr,
      occurrences: elite.n,
      wealth_flows: flow ? { [wealth?.model ?? wModel]: flow } : {},
      max_drawdown_pct: wealth?.max_drawdown_pct ?? 0,
      avg_option_profit: elite.avg_option_profit_on_wins,
      regime_breakdown: elite.regime_breakdown,
      scanner_patterns_call: selScanners.filter(s => s.includes('CALL')),
      scanner_patterns_put: selScanners.filter(s => s.includes('PUT')),
      veera_rules_enabled: applyVeera ? ['spy_ema','vix_ema','macd','ema_slope','adx_5m'] : [],
      failure_blocks_enabled: applyBlocks
        ? Object.entries(enabledBlocks).filter(([_,v]) => v !== false).map(([k]) => k)
        : [],
      target_pct: targetMove,
      stop_pct: stopMove,
      wealth_model: wModel,
      discovered_via: ruleSets.length>0 ? 'custom_rule_builder' : 'scanner_library',
      train_end_date: trainEndDate,
      wm_weeks_completed: wealth?.wm_weeks_completed ?? 0,
    }
  })()

  // ── Preset configs ────────────────────────────────────────────────────────
  function applyPreset(p: 'conservative'|'standard'|'aggressive') {
    if (p === 'conservative') { setTarget(0.05); setStop(0.10); setMinWR(80); setMaxTrades(200); setCrossMarketVeera(false) }
    if (p === 'standard')     { setTarget(0.07); setStop(0.14); setMinWR(85); setMaxTrades(150); setCrossMarketVeera(false) }
    if (p === 'aggressive')   { setTarget(0.10); setStop(0.20); setMinWR(70); setMaxTrades(120); setCrossMarketVeera(true) }
  }

  // ── Tab navigation groups ─────────────────────────────────────────────────
  type TabId = 'library'|'builder'|'wizard'|'results'|'discover'|'amplify'|'ask'|'dna'|'validate'|'track'
  interface TabGroup { label: string; tabs: Array<{ id: TabId; label: string; badge?: string }> }
  const tabGroups: TabGroup[] = [
    {
      label: 'SETUP',
      tabs: [
        { id: 'wizard',  label: '🧙 Strategy Wizard' },
        { id: 'library', label: '📚 Scanners' },
        { id: 'builder', label: `🔧 Build${ruleSets.length>0?` (${ruleSets.length})`:''}` },
      ],
    },
    {
      label: 'DISCOVER',
      tabs: [
        { id: 'discover', label: '🤖 AI Discovery' },
        { id: 'amplify',  label: '⚡ Amplifier' },
        { id: 'ask',      label: '💬 Ask AI' },
        { id: 'dna',      label: '🧬 DNA' },
      ],
    },
    {
      label: 'VALIDATE',
      tabs: [
        { id: 'results',  label: `📊 Results${result?` ✓`:''}` },
        { id: 'validate', label: `🛡️ Validate${result?' ★':''}` },
      ],
    },
    {
      label: 'LIVE',
      tabs: [
        { id: 'track', label: '📡 Live Track' },
      ],
    },
  ]

  const inpStyle = { background:'#0a0f1a', border:`1px solid ${T.border}`, borderRadius:6, color:T.txt, padding:'5px 8px', fontSize:11, width:'100%', fontFamily:T.font } as React.CSSProperties

  // ── Post-run "what next" guidance ─────────────────────────────────────────
  function PostRunGuide() {
    if (!result) return null
    const elite = (result as any)?.elite
    const topScanner = result.scanner_stats.length > 0
      ? [...result.scanner_stats].sort((a,b)=>b.win_rate-a.win_rate)[0]
      : null
    return (
      <div style={{ background:`${T.gold}0d`, border:`1px solid ${T.gold}33`, borderRadius:8, padding:'10px 14px', marginBottom:8 }}>
        <div style={{ fontSize:10, fontWeight:700, color:T.gold, marginBottom:6 }}>✅ Backtest Complete — What to do next</div>
        <div style={{ display:'flex', flexDirection:'column', gap:4 }}>
          {topScanner && (
            <div style={{ fontSize:10, color:T.txt }}>
              <span style={{ color:T.amber }}>1.</span> Best scanner: <strong style={{ color:T.gold }}>{topScanner.scanner}</strong> at <strong style={{ color:wrColor(topScanner.win_rate) }}>{topScanner.win_rate.toFixed(1)}% WR</strong>
            </div>
          )}
          <div style={{ fontSize:10, color:T.txt }}>
            <span style={{ color:T.amber }}>2.</span>{' '}
            <button onClick={()=>setTab('validate')} style={{ background:'none', border:'none', color:T.cyan, cursor:'pointer', fontSize:10, padding:0, textDecoration:'underline' }}>
              Open Validate tab
            </button>{' '}to see 8-gate Confidence Score
          </div>
          {elite && (
            <div style={{ fontSize:10, color:T.txt }}>
              <span style={{ color:T.amber }}>3.</span> If Confidence ≥ 70 → click{' '}
              <span style={{ color:T.green, fontWeight:700 }}>🏆 Onboard Genome</span> to go live
            </div>
          )}
          {result.wealth_replay?.flow === 'incomplete' && (
            <div style={{ fontSize:10, color:T.amber }}>
              <span>⚠</span> Wealth replay incomplete — try lowering Min Win Rate % or adding more scanners
            </div>
          )}
        </div>
      </div>
    )
  }

  return (
    <div style={{ background:T.bgPage, minHeight:'100vh', padding:'0 0 24px', fontFamily:T.font, color:T.txt }}>
      <AppPageHeader title="⚡ Backtest Simulator" subtitle={`Strategy → Backtest → Validate → Go Live  ·  ${startDate} to ${endDate}`}>
        {hasData
          ? <PageHeaderChip tone="live">{'✓ '}{avail.length}{' symbols loaded'}</PageHeaderChip>
          : <PageHeaderChip tone="offline">{'⚠ No data'}</PageHeaderChip>}
        <PageHeaderChip tone="neutral">{startDate}{' → '}{endDate}</PageHeaderChip>
        {result && <PageHeaderChip tone="live">{result.total_signals.toLocaleString()}{' signals'}</PageHeaderChip>}
        {headerConfidence && (() => {
          const v = headerConfidence.verdict
          const tone = v==='ELITE'?'warn':v==='STRONG'?'live':v==='PROVISIONAL'?'neutral':'offline'
          return <PageHeaderChip tone={tone}>🛡️ {headerConfidence.score.toFixed(0)} {v}</PageHeaderChip>
        })()}
        {loading && <PageHeaderChip tone="warn">⏳ Running…</PageHeaderChip>}
        {/* ── Quick nav to sister pages — now handled by Labs sub-nav above ── */}
      </AppPageHeader>

      <div style={{ padding:'10px 14px' }}>
        <div style={{ display:'grid', gridTemplateColumns:'260px 1fr', gap:12 }}>

          {/* ── Left sidebar ─────────────────────────────────────────────── */}
          <div style={{ display:'flex', flexDirection:'column', gap:10 }}>

            {/* RUN button — prominent, always visible */}
            <button onClick={loading ? cancel : runBacktest} disabled={!hasData}
              style={{
                background: loading
                  ? `${T.red}22`
                  : `linear-gradient(135deg,${T.gold},${T.amber})`,
                border: loading ? `1px solid ${T.red}44` : 'none',
                borderRadius:10, color: loading ? T.red : '#0f172a',
                padding:'14px 18px', fontSize:13, fontWeight:900,
                cursor: !hasData ? 'default' : 'pointer',
                fontFamily:T.font, letterSpacing:'0.5px',
                opacity: !hasData ? 0.5 : 1,
                boxShadow: loading ? 'none' : `0 0 20px ${T.gold}44`,
                transition:'all 0.2s',
              }}>
              {loading ? '⏹ Cancel Run' : '▶ Run Backtest'}
            </button>
            {/* Active mode indicator */}
            {!loading && (
              <div style={{ textAlign:'center', fontSize:9, color:T.dim, marginTop:-4 }}>
                {ruleSets.length > 0
                  ? <span>Mode: <span style={{ color:T.gold }}>Custom Rules ({ruleSets.length} strategy)</span></span>
                  : selScanners.length > 0
                  ? <span>Mode: <span style={{ color:T.cyan }}>{selScanners.length} scanner{selScanners.length>1?'s':''} selected</span></span>
                  : <span style={{ color:T.dim }}>Mode: <span style={{ color:T.muted }}>All 29 scanners (21 research + 8 live)</span></span>
                }
              </div>
            )}

            {/* ══ PROVEN STRATEGIES — one-click load & run ══ */}
            <div style={{ background:'linear-gradient(135deg,#0a1a0a,#0a120a)', border:`2px solid ${T.green}55`, borderRadius:10, padding:'12px 14px', boxShadow:`0 0 16px ${T.green}11` }}>
              <SH label="✅ Proven Strategies" right={<span style={{ fontSize:9, color:T.green }}>data-mined · live</span>} />
              <div style={{ fontSize:9, color:T.dim, marginBottom:10 }}>Click any to pre-load and run immediately</div>
              <div style={{ display:'grid', gap:6 }}>

                {/* Sniper Pack — 6 proven scanners */}
                <button onClick={() => {
                  setSelScan(['ES_5PT_MOVE_CALL','ES_5PT_MOVE_PUT','SPY_5PT_MOVE_CALL','SPY_5PT_MOVE_PUT','ES_8PT_MOVE_CALL','ES_8PT_MOVE_PUT'])
                  setTarget(0.05); setStop(0.12); setMinWR(70); setMaxTrades(200)
                  setApply(true); setUseDeltaModel(true); setMinProfitTarget(30)
                  setRuleSets([]); setTab('library')
                  setTimeout(() => runBacktest(), 100)
                }} disabled={loading || !hasData}
                  style={{
                    background:'#0d2010', border:`1px solid ${T.green}55`,
                    borderRadius:8, padding:'10px 12px', cursor: loading || !hasData ? 'not-allowed' : 'pointer',
                    fontFamily:T.font, textAlign:'left' as const, opacity: loading || !hasData ? 0.6 : 1,
                  }}
                  onMouseEnter={e => { if (!loading && hasData) e.currentTarget.style.background='#0d2a15' }}
                  onMouseLeave={e => e.currentTarget.style.background='#0d2010'}
                >
                  <div style={{ display:'flex', justifyContent:'space-between', alignItems:'center' }}>
                    <span style={{ fontSize:11, fontWeight:800, color:T.green }}>🎯 Sniper Pack (6)</span>
                    <span style={{ fontSize:9, color:`${T.green}cc`, fontWeight:700 }}>92-97% WR</span>
                  </div>
                  <div style={{ fontSize:9, color:`${T.green}88`, marginTop:3 }}>ES/SPY 5pt+8pt · Δ20/35/50 · WM235K</div>
                </button>

                {/* ES 5/12 Curl */}
                <button onClick={() => {
                  setSelScan(['ES_512_CURL_CALL','ES_512_CURL_PUT'])
                  setTarget(0.03); setStop(0.08); setMinWR(65); setMaxTrades(200)
                  setApply(true); setUseDeltaModel(false); setMinProfitTarget(35)
                  setRuleSets([]); setTab('library')
                  setTimeout(() => runBacktest(), 100)
                }} disabled={loading || !hasData}
                  style={{
                    background:'#14073a', border:`1px solid #a78bfa55`,
                    borderRadius:8, padding:'10px 12px', cursor: loading || !hasData ? 'not-allowed' : 'pointer',
                    fontFamily:T.font, textAlign:'left' as const, opacity: loading || !hasData ? 0.6 : 1,
                  }}
                  onMouseEnter={e => { if (!loading && hasData) e.currentTarget.style.background='#1a0a4a' }}
                  onMouseLeave={e => e.currentTarget.style.background='#14073a'}
                >
                  <div style={{ display:'flex', justifyContent:'space-between', alignItems:'center' }}>
                    <span style={{ fontSize:11, fontWeight:800, color:'#a78bfa' }}>💎 ES 5/12 Curl</span>
                    <span style={{ fontSize:9, color:'#a78bfacc', fontWeight:700 }}>92% WR@35%</span>
                  </div>
                  <div style={{ fontSize:9, color:'#a78bfa88', marginTop:3 }}>Morning + VIX 16-25 · 1.9/wk</div>
                </button>

                {/* All Combined */}
                <button onClick={() => {
                  setSelScan(['ES_5PT_MOVE_CALL','ES_5PT_MOVE_PUT','SPY_5PT_MOVE_CALL','SPY_5PT_MOVE_PUT','ES_8PT_MOVE_CALL','ES_8PT_MOVE_PUT','ES_512_CURL_CALL','ES_512_CURL_PUT'])
                  setTarget(0.05); setStop(0.12); setMinWR(65); setMaxTrades(200)
                  setApply(true); setUseDeltaModel(true); setMinProfitTarget(30)
                  setRuleSets([]); setTab('library')
                  setTimeout(() => runBacktest(), 100)
                }} disabled={loading || !hasData}
                  style={{
                    background:'#1a1200', border:`1px solid ${T.gold}44`,
                    borderRadius:8, padding:'10px 12px', cursor: loading || !hasData ? 'not-allowed' : 'pointer',
                    fontFamily:T.font, textAlign:'left' as const, opacity: loading || !hasData ? 0.6 : 1,
                  }}
                  onMouseEnter={e => { if (!loading && hasData) e.currentTarget.style.background='#241800' }}
                  onMouseLeave={e => e.currentTarget.style.background='#1a1200'}
                >
                  <div style={{ display:'flex', justifyContent:'space-between', alignItems:'center' }}>
                    <span style={{ fontSize:11, fontWeight:800, color:T.gold }}>⚡ All Combined (8)</span>
                    <span style={{ fontSize:9, color:`${T.gold}cc`, fontWeight:700 }}>Max WM Speed</span>
                  </div>
                  <div style={{ fontSize:9, color:`${T.gold}88`, marginTop:3 }}>Sniper + Curl · 4.2/wk · WM235K</div>
                </button>

              </div>
            </div>

            {/* Quick Start presets — target/stop calibration */}
            <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'12px 14px' }}>
              <SH label="Target Calibration" />
              <div style={{ display:'grid', gap:8 }}>
                {([
                  ['conservative', '🛡️ Safe',     T.cyan,  '0.05 target · 80% WR · fewer signals, safer'],
                  ['standard',     '⚖️ Standard',  T.gold,  '0.07 target · 85% WR · balanced (recommended)'],
                  ['aggressive',   '⚡ Aggressive', T.amber, '0.10 target · 70% WR · more signals, higher risk'],
                ] as const).map(([id, label, color, sub]) => (
                  <button key={id} onClick={()=>applyPreset(id)}
                    style={{
                      background:`${color}12`, border:`1px solid ${color}44`,
                      borderRadius:8, color, padding:'10px 14px', fontSize:11, fontWeight:700,
                      cursor:'pointer', fontFamily:T.font, textAlign:'left' as const,
                      transition:'all 0.15s',
                    }}
                    onMouseEnter={e => e.currentTarget.style.background = `${color}20`}
                    onMouseLeave={e => e.currentTarget.style.background = `${color}12`}
                  >
                    <div>{label}</div>
                    <div style={{ fontSize:9, color, opacity:0.7, marginTop:2, fontWeight:400 }}>{sub}</div>
                  </button>
                ))}
              </div>
            </div>

            {/* Parameters — compact essential view */}
            <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'12px 14px' }}>
              <SH label="Parameters" />
              <div style={{ display:'grid', gap:8 }}>
                {/* Date range - single row */}
                <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:6 }}>
                  <div>
                    <div style={{ fontSize:10, color:T.muted, marginBottom:4, fontWeight:600 }}>From</div>
                    <input type="date" style={inpStyle} value={startDate} onChange={e=>setStartDate(e.target.value)} />
                  </div>
                  <div>
                    <div style={{ fontSize:10, color:T.muted, marginBottom:4, fontWeight:600 }}>To</div>
                    <input type="date" style={inpStyle} value={endDate} onChange={e=>setEndDate(e.target.value)} />
                  </div>
                </div>
                {/* Date range summary */}
                {startDate && endDate && (() => {
                  const s = new Date(startDate), e = new Date(endDate)
                  const days = Math.round((e.getTime() - s.getTime()) / 86400000)
                  const months = Math.round(days / 30)
                  const valid = days > 0
                  return (
                    <div style={{ padding:'5px 8px', borderRadius:6, background: valid ? `${T.green}11` : `${T.red}11`, border:`1px solid ${valid ? T.green : T.red}33`, fontSize:9, color: valid ? T.green : T.red }}>
                      {valid ? `✓ ${months} months (${days} days)` : '⚠ End must be after start'}
                    </div>
                  )
                })()}
                {/* Wealth model */}
                <div>
                  <div style={{ fontSize:10, color:T.muted, marginBottom:4, fontWeight:600 }}>Wealth Model</div>
                  <select style={{ ...inpStyle, color:T.gold, fontWeight:700 }} value={wModel} onChange={e=>setWModel(e.target.value)}>
                    {(catalogue?.wealth_models??['WM231K','WM232K','WM235K','WM2310K','WM2320K']).map(m=><option key={m}>{m}</option>)}
                  </select>
                </div>
              </div>
            </div>

            {/* Elite Filters — collapsed by default, expandable */}
            <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'12px 14px' }}>
              <button onClick={() => setShowAdvanced(v => !v)}
                style={{ background:'none', border:'none', width:'100%', textAlign:'left' as const, cursor:'pointer', padding:0 }}>
                <SH label={`${showAdvanced ? '▼' : '▶'} Advanced Filters`} right={
                  <span style={{ fontSize:9, color:T.dim }}>
                    {[applyVeera, applyBlocks, tagRegime, useRealOption, useDeltaModel, crossMarketVeera].filter(Boolean).length} active
                  </span>
                } />
              </button>
              {showAdvanced && (
                <div style={{ display:'grid', gap:8, marginTop:8 }}>
                  {([
                    ['vg', applyVeera, setApply, 'Veera Rules gate', 'SPY/VIX EMA + MACD + ADX'],
                    ['fb', applyBlocks, setApplyBlocks, 'Failure Blocks', '9 hard-rejection conditions'],
                    ['rg', tagRegime, setTagRegime, 'Tag Regime', 'Trend/chop/pinning'],
                    ['rom', useRealOption, setUseRealOption, 'Realistic Options', 'γ-aware + theta + spreads'],
                    ['dm', useDeltaModel, setUseDeltaModel, '⭐ Delta Model', 'Δ20/35/50 — 30% profit target'],
                    ['cmv', crossMarketVeera, setCrossMarketVeera, '🏆 Cross-Market', 'ES+NQ+QQQ alignment'],
                  ] as [string, boolean, (v:boolean)=>void, string, string][]).map(([id, val, set, label, sub]) => (
                    <div key={id} style={{ display:'flex', alignItems:'flex-start', gap:8 }}>
                      <input type="checkbox" id={id} checked={val} onChange={e=>set(e.target.checked)}
                        style={{ marginTop:3, accentColor:T.gold }} />
                      <label htmlFor={id} style={{ cursor:'pointer' }}>
                        <div style={{ fontSize:11, color: val ? T.txt : T.muted, fontWeight: val ? 700 : 500 }}>{label}</div>
                        <div style={{ fontSize:9, color:T.dim }}>{sub}</div>
                      </label>
                    </div>
                  ))}
                  <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:6, borderTop:`1px solid ${T.border}`, paddingTop:8 }}>
                    <div>
                      <div style={{ fontSize:10, color:T.muted, marginBottom:4 }}>Target % (SPX)</div>
                      <input style={inpStyle} type="number" step={0.01} value={targetMove} onChange={e=>setTarget(Number(e.target.value))} />
                    </div>
                    <div>
                      <div style={{ fontSize:10, color:T.muted, marginBottom:4 }}>Stop %</div>
                      <input style={inpStyle} type="number" step={0.01} value={stopMove} onChange={e=>setStop(Number(e.target.value))} />
                    </div>
                    <div>
                      <div style={{ fontSize:10, color:T.muted, marginBottom:4 }}>Min Win Rate %</div>
                      <input style={inpStyle} type="number" value={minWR} onChange={e=>setMinWR(Number(e.target.value))} />
                    </div>
                    <div>
                      <div style={{ fontSize:10, color:T.muted, marginBottom:4 }}>Happy Flow</div>
                      <input style={inpStyle} type="number" value={maxTrades} onChange={e=>setMaxTrades(Number(e.target.value))} />
                    </div>
                  </div>
                </div>
              )}
            </div>
            {/* Failure Block toggles — pre-run config, right place */}
            {applyBlocks && (
              <FailureBlocksPanel
                enabled={enabledBlocks}
                onChange={(id, v) => setEnabledBlocks(prev => ({ ...prev, [id]: v }))}
              />
            )}

            {/* Data status */}
            {avail.length>0 && (
              <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.green}33`, borderRadius:10, padding:'10px 12px' }}>
                <SH label="Data Loaded" />
                {avail.map(s=><div key={s} style={{ fontSize:10, color:T.green, marginBottom:2 }}>{'✓ '}{s}</div>)}
              </div>
            )}

            {/* Cleanup button */}
            <CleanupButton onClear={() => { setResult(null); setProgress(null) }} />
          </div>

          {/* ── Right content ─────────────────────────────────────────────── */}
          <div>
            {/* Progress overlay */}
            {loading && progress && <EliteProgressPanel p={progress} onCancel={cancel} startDate={startDate} endDate={endDate} />}

            {/* Show reconnect banner even when loading=true but no meaningful progress yet — SSE stalled */}
            {loading && progress && progress.phase === 'loading' && progress.pct === 0 && (
              <div style={{
                margin: '8px 0', padding: '12px 16px', borderRadius: 10,
                background: 'linear-gradient(135deg,#1a1200,#0f172a)',
                border: `2px solid ${T.amber}`, display: 'flex', alignItems: 'center', gap: 14,
              }}>
                <span style={{ fontSize: 22 }}>⏳</span>
                <div style={{ flex: 1 }}>
                  <div style={{ fontSize: 12, fontWeight: 800, color: T.amber }}>Loading bar data — please wait</div>
                  <div style={{ fontSize: 10, color: T.muted, marginTop: 3 }}>
                    First run loads ~230k bars from disk. This takes 30-60 seconds. Subsequent runs are instant (cached).
                  </div>
                </div>
                <button onClick={cancel} style={{
                  background: '#f8717122', border: '1px solid #f8717166', borderRadius: 8,
                  color: '#f87171', padding: '6px 14px', fontSize: 11, fontWeight: 700,
                  cursor: 'pointer', fontFamily: T.font,
                }}>⏹ Cancel</button>
              </div>
            )}

            {/* Backend-running-without-SSE recovery banner — PROMINENT */}
            {!loading && backendRunning && (
              <div style={{
                background: 'linear-gradient(135deg,#1a1200,#0f172a)',
                border: `2px solid ${T.amber}`,
                borderRadius: 12, padding: '16px 20px', marginBottom: 12,
                display: 'flex', alignItems: 'center', justifyContent: 'space-between',
                boxShadow: `0 0 24px ${T.amber}22`,
              }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
                  <span style={{ fontSize: 28 }}>⚡</span>
                  <div>
                    <div style={{ fontSize: 13, fontWeight: 800, color: T.amber }}>Backtest Running in Background</div>
                    <div style={{ fontSize: 11, color: T.muted, marginTop: 3 }}>
                      The backend kept running after you navigated away. Reconnect to see live progress, or cancel to stop it.
                    </div>
                  </div>
                </div>
                <div style={{ display: 'flex', gap: 10, flexShrink: 0 }}>
                  <button onClick={() => {
                    fetch(apiUrl('/api/backtest/cancel'), { method: 'POST' }).catch(() => {})
                    setBackendRunning(false)
                  }} style={{
                    background: '#f8717122', border: '1px solid #f8717166',
                    borderRadius: 8, color: '#f87171', padding: '8px 16px',
                    fontSize: 11, fontWeight: 700, cursor: 'pointer', fontFamily: T.font, whiteSpace: 'nowrap',
                  }}>
                    ⏹ Cancel
                  </button>
                  <button onClick={() => {
                    setBackendRunning(false)
                    setLoading(true)
                    setProgress({ phase: 'scanning', pct: 90 })
                    const poll = setInterval(async () => {
                      try {
                        const st = await fetch(apiUrl('/api/backtest/status')).then(r => r.json())
                        if (!st.running) {
                          clearInterval(poll)
                          const d = await fetch(apiUrl('/api/backtest/result')).then(r => r.json())
                          if (d?.total_signals != null) { setResult(d as BacktestResult); setTab('results') }
                          setLoading(false); setProgress(null)
                        } else {
                          setProgress({ phase: 'scanning', pct: Math.min(99, 90 + (Date.now() % 9)) })
                        }
                      } catch { clearInterval(poll); setLoading(false); setProgress(null) }
                    }, 3000)
                  }} style={{
                    background: `linear-gradient(135deg,${T.amber},${T.gold})`,
                    border: 'none', borderRadius: 8, color: '#0f172a',
                    padding: '8px 18px', fontSize: 11, fontWeight: 800,
                    cursor: 'pointer', fontFamily: T.font, whiteSpace: 'nowrap',
                  }}>
                    ↺ Reconnect
                  </button>
                </div>
              </div>
            )}

            {/* Post-run what-next guide */}
            {!loading && result && <PostRunGuide />}
            {/* Clear stale results */}
            {!loading && result && (
              <div style={{ textAlign:'right', marginBottom:4 }}>
                <button onClick={() => { setResult(null); setHeaderConfidence(null) }}
                  style={{ background:'none', border:'none', color:T.dim, fontSize:9, cursor:'pointer', textDecoration:'underline' }}>
                  ✕ clear results
                </button>
              </div>
            )}

            {/* Clean 5-tab navigation — replaces the 4-group × 10-tab layout */}
            {!loading && (
              <div style={{ marginBottom:14 }}>
                <div style={{ display:'flex', gap:6, background:`${T.bgPanel}`, border:`1px solid ${T.border}`, borderRadius:10, padding:4 }}>
                  {[
                    { id: 'wizard' as const,   emoji: '🧙', label: 'Build',    sub: 'Strategy Wizard' },
                    { id: 'library' as const,  emoji: '📚', label: 'Pick',     sub: '29 Scanners' },
                    { id: 'results' as const,  emoji: '📊', label: 'Results',  sub: result ? '✓ ready' : 'run first' },
                    { id: 'validate' as const, emoji: '🛡️', label: 'Validate', sub: headerConfidence ? `${headerConfidence.score.toFixed(0)} ${headerConfidence.verdict}` : 'confidence score' },
                    { id: 'discover' as const, emoji: '🤖', label: 'AI Tools', sub: 'Discover + Amplify' },
                  ].map(t => {
                    const active = tab === t.id
                    return (
                      <button key={t.id} onClick={() => setTab(t.id)}
                        style={{
                          flex: 1, padding: '9px 6px', borderRadius: 8, cursor: 'pointer',
                          background: active ? `${T.gold}22` : 'transparent',
                          border: `1px solid ${active ? T.gold + '66' : 'transparent'}`,
                          color: active ? T.gold : T.darker,
                          fontFamily: T.font, textAlign: 'center' as const, transition: 'all 0.15s',
                        }}
                        onMouseEnter={e => { if (!active) e.currentTarget.style.background = `${T.border}` }}
                        onMouseLeave={e => { if (!active) e.currentTarget.style.background = 'transparent' }}
                      >
                        <div style={{ fontSize: 14 }}>{t.emoji}</div>
                        <div style={{ fontSize: 10, fontWeight: active ? 800 : 600, marginTop: 2 }}>{t.label}</div>
                        <div style={{ fontSize: 8, color: active ? T.gold + 'cc' : T.dim, marginTop: 1 }}>{t.sub}</div>
                      </button>
                    )
                  })}
                </div>
              </div>
            )}

            {/* ── Tab content ─────────────────────────────────────────────── */}
            {!loading && (
              <div>
                {tab==='wizard' && (
                  <div>
                    <StrategyWizard
                      catalogue={catalogue}
                      startDate={startDate}
                      endDate={endDate}
                      onRun={(rs) => {
                        // Fix race condition: store the rule set in a ref, then trigger via useEffect
                        const withId = { ...rs, id: uid(), rules: rs.rules.map(r => ({ ...r, id: uid() })) }
                        pendingRunRef.current = [withId]
                        setRuleSets([withId])
                        setTab('results')
                      }}
                    />
                    {/* Link to advanced rule builder */}
                    <div style={{ textAlign: 'center', marginTop: 8 }}>
                      <button onClick={() => setTab('builder')}
                        style={{ background: 'none', border: 'none', color: T.dim, fontSize: 10, cursor: 'pointer', textDecoration: 'underline' }}>
                        🔧 Advanced: Open Rule Builder
                      </button>
                    </div>
                  </div>
                )}

                {tab==='library' && (
                  <div style={{ background:`linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`, border:`1px solid ${T.border}`, borderRadius:10, padding:'14px 18px' }}>
                    <div style={{ display:'flex', justifyContent:'space-between', alignItems:'center', marginBottom:10 }}>
                      <SH label="Built-in Scanners" right={<span style={{ fontSize:9, color:T.dim }}>empty = all 29 · click to select specific</span>} />
                      <div style={{ display:'flex', gap:6, flexShrink:0, marginLeft:12 }}>
                        {/* Live proven quick-select — most important */}
                        <button onClick={()=>setSelScan(['ES_5PT_MOVE_CALL','ES_5PT_MOVE_PUT','SPY_5PT_MOVE_CALL','SPY_5PT_MOVE_PUT','ES_8PT_MOVE_CALL','ES_8PT_MOVE_PUT','ES_512_CURL_CALL','ES_512_CURL_PUT'])}
                          style={{ fontSize:9, background:`${T.green}20`, border:`1px solid ${T.green}55`, borderRadius:5, color:T.green, padding:'4px 10px', cursor:'pointer', fontWeight:700 }}>
                          🎯 Live Proven (8)
                        </button>
                        <button onClick={()=>setSelScan(catalogue?.built_in_scanners.filter(s=>s.name.includes('VEERA_DNA')).map(s=>s.name)??[])}
                          style={{ fontSize:9, background:`${T.amber}15`, border:`1px solid ${T.amber}44`, borderRadius:5, color:T.amber, padding:'4px 8px', cursor:'pointer' }}>
                          ⭐ DNA
                        </button>
                        <button onClick={()=>setSelScan(catalogue?.built_in_scanners.filter(s=>s.name.includes('CALL')).map(s=>s.name)??[])}
                          style={{ fontSize:9, background:`${T.green}15`, border:`1px solid ${T.green}44`, borderRadius:5, color:T.green, padding:'4px 8px', cursor:'pointer' }}>
                          CALL
                        </button>
                        <button onClick={()=>setSelScan(catalogue?.built_in_scanners.filter(s=>s.name.includes('PUT')).map(s=>s.name)??[])}
                          style={{ fontSize:9, background:`${T.red}15`, border:`1px solid ${T.red}44`, borderRadius:5, color:T.red, padding:'4px 8px', cursor:'pointer' }}>
                          PUT
                        </button>
                        <button onClick={()=>setSelScan([])}
                          style={{ fontSize:9, background:T.bgDeep, border:`1px solid ${T.border}`, borderRadius:5, color:T.dim, padding:'4px 8px', cursor:'pointer' }}>
                          Clear
                        </button>
                      </div>
                    </div>

                    {/* Live scanners section — shown first */}
                    <div style={{ marginBottom:12 }}>
                      <div style={{ fontSize:9, color:T.green, fontWeight:700, letterSpacing:1, marginBottom:6, display:'flex', alignItems:'center', gap:6 }}>
                        <span style={{ width:8, height:8, borderRadius:'50%', background:T.green, display:'inline-block', boxShadow:`0 0 6px ${T.green}` }} />
                        LIVE PROVEN — Running in paper trading, data-mined, walk-forward validated
                      </div>
                      <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:6 }}>
                        {(catalogue?.built_in_scanners??[]).filter(s => s.description.startsWith('🎯') || s.description.startsWith('💎')).map(sc => {
                          const isSel = selScanners.includes(sc.name)
                          const isCall = sc.name.includes('CALL')
                          const isCurl = sc.name.includes('512')
                          const color = isCurl ? '#a78bfa' : T.green
                          return (
                            <div key={sc.name}
                              onClick={()=>setSelScan(p=>isSel?p.filter(s=>s!==sc.name):[...p,sc.name])}
                              style={{
                                padding:'8px 12px', borderRadius:8, cursor:'pointer',
                                background: isSel ? `${color}18` : `${color}08`,
                                border: `1px solid ${isSel ? color + '88' : color + '33'}`,
                                transition:'all 0.15s',
                              }}>
                              <div style={{ display:'flex', alignItems:'center', gap:6 }}>
                                <span style={{ fontSize:10, color: isCurl ? '#a78bfa' : T.green, fontWeight:800, flex:1 }}>
                                  {isCurl ? '💎' : '🎯'} {sc.name}
                                </span>
                                <span style={{ fontSize:8, background: isCall ? '#0d2010' : '#200d0d', border:`1px solid ${isCall?T.green:T.red}44`, borderRadius:3, padding:'1px 5px', color: isCall ? T.green : T.red }}>
                                  {isCall ? 'CALL' : 'PUT'}
                                </span>
                              </div>
                              <div style={{ fontSize:8, color: isCurl ? '#a78bfa99' : T.green+'99', marginTop:2 }}>
                                {sc.description.replace('🎯 LIVE: ','').replace('💎 LIVE: ','')}
                              </div>
                            </div>
                          )
                        })}
                      </div>
                    </div>

                    {/* Research scanners section */}
                    <div>
                      <div style={{ fontSize:9, color:T.muted, fontWeight:700, letterSpacing:1, marginBottom:6 }}>
                        RESEARCH SCANNERS — Legacy patterns for discovery & exploration
                      </div>
                      <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:6 }}>
                        {(catalogue?.built_in_scanners??[]).filter(s => !s.description.startsWith('🎯') && !s.description.startsWith('💎')).map(sc => {
                          const isSel = selScanners.includes(sc.name)
                          const isCall = sc.name.includes('CALL')
                          const isPut  = sc.name.includes('PUT')
                          const isDNA  = sc.name.includes('VEERA_DNA')
                          const isHoly = sc.name.includes('CONSENSUS') || sc.name.includes('TRIPLE')
                          return (
                            <div key={sc.name}
                              onClick={()=>setSelScan(p=>isSel?p.filter(s=>s!==sc.name):[...p,sc.name])}
                              style={{ padding:'8px 12px', borderRadius:8, cursor:'pointer',
                                background: isSel ? (isDNA ? `${T.amber}20` : `${T.gold}15`) : T.bgPanel,
                                border: `1px solid ${isSel ? (isDNA ? T.amber : T.goldDim) : isDNA ? `${T.amber}33` : isHoly ? `${T.cyan}22` : T.border}`,
                                transition:'all 0.15s' }}>
                              <div style={{ display:'flex', alignItems:'center', gap:6 }}>
                                {isDNA && <span style={{ fontSize:11 }}>⭐</span>}
                                {isHoly && !isDNA && <span style={{ fontSize:11 }}>🏆</span>}
                                <span style={{ fontSize:10, fontWeight:700, color: isSel ? (isDNA ? T.amber : T.gold) : T.muted, flex:1 }}>{sc.name}</span>
                                {isCall && <span style={{ fontSize:8, background:'#0d2010', border:`1px solid ${T.green}44`, borderRadius:3, padding:'1px 5px', color:T.green }}>CALL</span>}
                                {isPut  && <span style={{ fontSize:8, background:'#200d0d', border:`1px solid ${T.red}44`, borderRadius:3, padding:'1px 5px', color:T.red }}>PUT</span>}
                              </div>
                              <div style={{ fontSize:8, color: isDNA ? `${T.amber}99` : T.dim, marginTop:2 }}>{sc.description}</div>
                            </div>
                          )
                        })}
                      </div>
                    </div>

                    {selScanners.length > 0 && (
                      <div style={{ marginTop:10, fontSize:9, color:T.muted }}>
                        {selScanners.length} scanner{selScanners.length>1?'s':''} selected
                        {' '}<button onClick={()=>{ setTab('builder'); }}
                          style={{ background:'none', border:'none', color:T.cyan, cursor:'pointer', fontSize:9, padding:0, textDecoration:'underline' }}>
                          or build custom rules →
                        </button>
                      </div>
                    )}
                  </div>
                )}

                {tab==='builder' && (
                  <div>
                    <div style={{ display:'flex', justifyContent:'flex-end', marginBottom:10 }}>
                      <button onClick={addRS} style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:8, color:T.muted, padding:'6px 14px', cursor:'pointer', fontSize:11, fontFamily:T.font }}>
                        + New Strategy
                      </button>
                    </div>
                    {ruleSets.length===0 && (
                      <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10, padding:40, textAlign:'center', color:T.dim }}>
                        <div style={{ fontSize:32, marginBottom:8 }}>🔧</div>
                        <div style={{ fontSize:13, color:T.muted }}>Click "+ New Strategy" to build a custom rule set</div>
                        <div style={{ fontSize:10, marginTop:6 }}>e.g. 5 consecutive red candles + RSI &lt; 35 + ATR expanding → PUT</div>
                        <div style={{ fontSize:10, color:T.dim, marginTop:4 }}>or use 💬 Ask AI to describe your setup in plain English</div>
                      </div>
                    )}
                    {ruleSets.map(rs=>(
                      <RuleSetEditor key={rs.id} rs={rs} catalogue={catalogue}
                        onUpdate={p=>updateRS(rs.id,p)} onRemove={()=>removeRS(rs.id)}
                        onAddRule={rt=>addRule(rs.id,rt)} onRemoveRule={rId=>removeRule(rs.id,rId)}
                        onUpdateParam={(rId,k,v)=>updateParam(rs.id,rId,k,v)} />
                    ))}
                  </div>
                )}

                {tab==='results' && (
                  <div>
                    {error && <div style={{ background:'#200d0d', border:`1px solid ${T.red}44`, borderRadius:8, padding:'10px 14px', fontSize:11, color:T.red, marginBottom:10 }}>{'✗ '}{error}</div>}
                    {!result && !error && (
                      <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10, padding:48, textAlign:'center', color:T.dim }}>
                        <div style={{ fontSize:36 }}>📊</div>
                        <div style={{ fontSize:13, color:T.muted, marginTop:10 }}>Run a backtest to see results here</div>
                        <div style={{ fontSize:10, color:T.dim, marginTop:6 }}>Pick scanners on the 📚 Scanners tab (or build custom rules), then click ▶ Run Backtest in the sidebar</div>
                      </div>
                    )}
                    {result && <BacktestResults result={result} onTheatre={(et, dir, sc) => setTheatre({ entry_time: et, direction: dir, scanner_name: sc })} />}
                  </div>
                )}

                {tab==='discover' && (
                  <div>
                    {/* AI Tools sub-nav — 4 tools in one panel */}
                    <div style={{ display:'flex', gap:6, marginBottom:14 }}>
                      {([
                        ['discover' as const, '🤖 AI Discovery', 'Find patterns automatically'],
                        ['amplify'  as const, '⚡ Amplifier',   'Boost a signal\'s win rate'],
                        ['ask'      as const, '💬 Ask AI',      'Describe your strategy'],
                        ['dna'      as const, '🧬 DNA',         'Genome explorer'],
                      ] as const).map(([id, label, sub]) => {
                        const active = aiTool === id
                        return (
                          <button key={id} onClick={() => setAiTool(id)}
                            style={{
                              padding: '8px 14px', borderRadius: 8, cursor: 'pointer',
                              background: active ? `${T.cyan}18` : T.bgPanel,
                              border: `1px solid ${active ? T.cyan + '55' : T.border}`,
                              color: active ? T.cyan : T.darker, fontFamily: T.font,
                            }}>
                            <div style={{ fontSize: 11, fontWeight: active ? 800 : 600 }}>{label}</div>
                            <div style={{ fontSize: 9, color: active ? T.cyan + 'aa' : T.dim, marginTop: 2 }}>{sub}</div>
                          </button>
                        )
                      })}
                    </div>
                    {aiTool === 'discover' && <AiDiscoveryPanel hasData={hasData} onLoad={loadToBuilder} startDate={startDate} endDate={endDate} />}
                    {aiTool === 'amplify' && <AmplifierPanel hasData={hasData} onLoad={loadToBuilder} startDate={startDate} endDate={endDate} />}
                    {aiTool === 'ask' && <AskAIPanel preFill={askAIPreFill} onLoad={(rs) => { loadToBuilder(rs as any); setAskAIPreFill('') }} />}
                    {aiTool === 'dna' && <DnaPanel />}
                  </div>
                )}

                {tab==='validate' && (
                  <div style={{ display:'grid', gap:10 }}>
                    {eliteInputs ? (
                      <ValidatePanel
                        inputs={eliteInputs as any}
                        onResult={(score, verdict) => setHeaderConfidence({ score, verdict })}
                        onOnboarded={() => {
                          setTimeout(() => setTab('track'), 800)
                        }}
                      />
                    ) : (
                      <div style={{ background:T.bgPanel, border:`1px solid ${T.border}`, borderRadius:10,
                                    padding:48, textAlign:'center', color:T.dim }}>
                        <div style={{ fontSize:36 }}>🛡️</div>
                        <div style={{ fontSize:13, color:T.muted, marginTop:10 }}>
                          Run a backtest first to compute the Confidence Score
                        </div>
                        <div style={{ fontSize:10, color:T.dim, marginTop:6 }}>
                          All 8 gates appear after the run completes
                        </div>
                      </div>
                    )}
                  </div>
                )}

                {tab==='track' && (
                  <LiveTrackPanel
                    onReResearch={(_id, name) => {
                      setAskAIPreFill(`Re-research strategy: ${name}. Find what conditions would improve its win rate based on recent market behavior.`)
                      setTab('ask')
                    }}
                  />
                )}
              </div>
            )}
          </div>
        </div>
        <div style={{ textAlign:'center', color:T.darkest, fontSize:8, marginTop:16, paddingTop:8, borderTop:`1px solid ${T.border}` }}>
          Intellect Finance Lab — Backtest Strategy Simulator v4.0
        </div>
      </div>

      {/* Theatre Mode modal */}
      {theatre && (
        <TheatreModal
          entryTime={theatre.entry_time}
          direction={theatre.direction}
          scannerName={theatre.scanner_name}
          onClose={() => setTheatre(null)}
        />
      )}
    </div>
  )
}

export default BacktestSimulatorPage
