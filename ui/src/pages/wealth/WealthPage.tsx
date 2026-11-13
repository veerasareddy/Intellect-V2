// Wealth Milestone Tracker — same layout, colours and glyphs as V1 WealthPage.tsx (owner's favourite page),
// on V2 data (WealthPlanView). Font sizes are raised to a readable minimum; everything else follows V1.
import { useMemo, useState } from 'react'
import { useTopic } from '../../client'
import type { WealthLadderRow, WealthPlanView } from '../../contract/live'
import { ConfirmBox, PageHeader, run } from '../../app/Shell'
import { EliteWealthChart, type ChartTrade } from '../../dna/EliteWealthChart'
import { etTime, money, signColor } from '../../dna/components'

const fmt = (v: number) => `$${Math.round(v).toLocaleString('en-US')}`
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))
const MONO = "'JetBrains Mono', ui-monospace, monospace"
const phaseColor = (p: string) => (p.startsWith('Build') ? '#34d399' : p.startsWith('Scale') ? '#f472b6' : p.startsWith('Protect') ? '#60a5fa' : '#a78bfa')
const card = (extra: React.CSSProperties = {}): React.CSSProperties => ({ background: 'linear-gradient(135deg, #131a2b 0%, #0f172a 100%)', border: '1px solid #1e293b', borderRadius: 10, padding: '10px 14px', ...extra })
const cap = (c: string): React.CSSProperties => ({ fontSize: 10.5, color: c, fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase' })

function grade(pct: number, hasTarget: boolean) {
  return pct >= 120 ? { g: 'S', label: 'Elite', c: '#f59e0b', bg: '#2a1f00' }
    : pct >= 100 ? { g: 'A', label: 'On Track', c: '#22d3ee', bg: '#001a20' }
    : pct >= 70 ? { g: 'B', label: 'Close', c: '#4ade80', bg: '#001a0a' }
    : pct >= 50 ? { g: 'C', label: 'Mid', c: '#a78bfa', bg: '#1a0a2a' }
    : pct >= 30 ? { g: 'D', label: 'Behind', c: '#fb923c', bg: '#1a0a00' }
    : hasTarget ? { g: 'F', label: 'Early', c: '#ef4444', bg: '#1a0000' }
    : { g: '—', label: 'No target', c: '#475569', bg: '#0b1120' }
}

export default function WealthPage() {
  const plans = useTopic<WealthPlanView[]>('wealth')
  const [sel, setSel] = useState<string | null>(null)
  const [wd, setWd] = useState<string | null>(null)
  const active = plans?.find((p) => p.active)
  const w = plans?.find((p) => p.plan === (sel ?? active?.plan)) ?? active
  const rows = w?.ladder ?? []
  const row = w ? rows[w.week - 1] : undefined

  const s = useMemo(() => {
    if (!w || !row) return null
    const sizing = Number(w.sizing), book = Number(w.book)
    const capital = Math.max(sizing, row.tradeStart)
    const pnlPosts = w.journal.filter((j) => j.kind === 'TRADE_PNL')
    const weekPnl = pnlPosts.reduce((a, j) => a + Number(j.amount), 0)
    const trades = new Set(pnlPosts.map((j) => j.ref)).size
    const ladder = capital >= row.t3 ? 'T3' : capital >= row.t2 ? 'T2' : capital >= row.t1 ? 'T1' : 'Start'
    const next = capital < row.t1 ? { label: 'T1', value: row.t1 } : capital < row.t2 ? { label: 'T2', value: row.t2 } : { label: 'T3', value: row.t3 }
    const pct = ((capital - row.tradeStart) / ((row.t3 - row.tradeStart) || 1)) * 100
    const overall = ((w.week - 1 + clamp(pct, 0, 100) / 100) / rows.length) * 100
    return { sizing, book, capital, weekPnl, trades, ladder, next, pct, overall, remaining: Math.max(0, next.value - capital), floored: sizing < row.tradeStart }
  }, [w, row, rows.length])

  if (!w || !row || !s) return <div className="page"><div className="empty">Wealth plans loading…</div></div>
  const wg = grade(row.profit > 0 ? (s.weekPnl / row.profit) * 100 : 0, row.profit > 0)
  const weekPct = row.profit > 0 ? (s.weekPnl / row.profit) * 100 : 0
  const done = rows.filter((r) => r.week < w.week).length
  const last = rows[rows.length - 1]!
  const ringC = 2 * Math.PI * 52, ringP = (clamp(s.overall, 0, 100) / 100) * ringC
  const trades: ChartTrade[] = rows.filter((r) => r.week <= w.week).map((r) => ({ stage: r.week, to: r.week < w.week ? r.t3 : s.capital }))

  return (
    <div className="page wealth-v1" data-testid="wealth-page">
      <PageHeader title="Wealth Milestone Tracker" subtitle={`Model ${w.plan}`}>
        <span className="grow" />
        <select className="input" value={w.plan} onChange={(e) => setSel(e.target.value)} aria-label="Wealth plan" data-testid="plan-select" style={{ color: '#c9a84c', fontWeight: 700, borderColor: '#c9a84c55' }}>
          {(plans ?? []).map((p) => <option key={p.plan} value={p.plan}>{p.plan}{p.active ? ' ●' : ''}</option>)}
        </select>
        {!w.active && <button type="button" className="btn gold" onClick={() => run('wealth_active', { plan: w.plan }, `${w.plan} active from the next trade`)}>Make active</button>}
        <button type="button" className="btn gold" onClick={() => setWd('')} data-testid="withdraw-open">Record withdrawal</button>
      </PageHeader>

      {/* Hero strip */}
      <div style={{ display: 'flex', gap: 8, marginBottom: 8, alignItems: 'stretch' }} data-testid="wealth-hero">
        <div style={card({ flex: 1.3, background: 'linear-gradient(135deg, #1a1f2e 0%, #0f172a 100%)', border: '1px solid #c9a84c44', boxShadow: '0 0 20px #c9a84c0a' })}>
          <div style={cap('#c9a84c')}>Sizing Capital</div>
          <div style={{ fontSize: 24, fontWeight: 900, color: '#c9a84c', fontFamily: MONO, letterSpacing: '-0.5px' }}>{fmt(s.sizing)}</div>
          <div style={{ fontSize: 11, color: '#64748b' }}>{w.plan} · PAPER{s.floored && <span style={{ color: '#f59e0b', marginLeft: 6 }}>⚠ floored</span>}</div>
        </div>
        <div style={card({ flex: 1 })}>
          <div style={cap('#64748b')}>Stage · Ladder</div>
          <div style={{ fontSize: 21, fontWeight: 800, color: '#e2e8f0', fontFamily: MONO }}>S{w.week} <span style={{ color: '#c9a84c', fontSize: 15 }}>·</span> {s.ladder}</div>
          <div style={{ fontSize: 11, color: '#475569' }}>{row.phase}</div>
        </div>
        <div style={card({ flex: 1, background: 'linear-gradient(135deg, #0d1f14 0%, #0f172a 100%)', border: '1px solid #22c55e33' })}>
          <div style={cap('#4ade80')}>Book Capital</div>
          <div style={{ fontSize: 21, fontWeight: 800, color: '#4ade80', fontFamily: MONO }}>{fmt(s.book)}</div>
          <div style={{ fontSize: 11, color: '#475569' }}>Ledger money: capital − sizing credit</div>
        </div>
        <div style={card({ flex: 1, background: 'linear-gradient(135deg, #1a1f2e 0%, #0f172a 100%)', border: '1px solid #c9a84c33' })}>
          <div style={cap('#c9a84c')}>Next Target</div>
          <div style={{ fontSize: 20, fontWeight: 800, color: '#c9a84c', fontFamily: MONO }}><span style={{ fontSize: 13, opacity: 0.7 }}>{s.next.label} </span>{fmt(s.next.value)}</div>
          <div style={{ fontSize: 11, color: '#f59e0b' }}>↑ {fmt(s.remaining)} to go</div>
        </div>
        <div style={card({ flex: 1.1, background: `linear-gradient(135deg, ${wg.bg}, #0f172a)`, border: `1px solid ${wg.c}33` })} data-testid="week-grade">
          <div style={{ display: 'flex', justifyContent: 'space-between' }}><div style={cap(wg.c)}>Week Grade</div><div style={{ fontSize: 24, fontWeight: 900, color: wg.c, fontFamily: MONO, lineHeight: 1 }}>{wg.g}</div></div>
          <div style={{ height: 4, background: '#1e293b', borderRadius: 2, margin: '8px 0 5px' }}><div style={{ height: '100%', width: `${clamp(weekPct, 0, 100)}%`, background: wg.c, borderRadius: 2 }} /></div>
          <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10.5 }}><span style={{ color: wg.c }}>{s.weekPnl >= 0 ? '+' : ''}{fmt(s.weekPnl)}</span><span style={{ color: '#475569' }}>{s.trades}t · {weekPct.toFixed(0)}%</span><span style={{ color: '#475569' }}>/{fmt(row.profit)}</span></div>
        </div>
        <div style={card({ flexShrink: 0, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', padding: '8px 12px' })}>
          <div style={{ position: 'relative', width: 64, height: 64 }}>
            <svg viewBox="0 0 120 120" style={{ transform: 'rotate(-90deg)', width: 64, height: 64 }}>
              <circle cx="60" cy="60" r="52" fill="none" stroke="#1e293b" strokeWidth="12" />
              <circle cx="60" cy="60" r="52" fill="none" stroke="url(#ringGrad)" strokeWidth="12" strokeDasharray={`${ringP.toFixed(1)} ${(ringC - ringP).toFixed(1)}`} strokeLinecap="round" />
              <defs><linearGradient id="ringGrad" x1="0%" y1="0%" x2="100%" y2="0%"><stop offset="0%" stopColor="#c9a84c" /><stop offset="100%" stopColor="#f59e0b" /></linearGradient></defs>
            </svg>
            <div style={{ position: 'absolute', top: '50%', left: '50%', transform: 'translate(-50%,-50%)', textAlign: 'center' }}>
              <div style={{ fontSize: 14, fontWeight: 900, color: '#f59e0b', lineHeight: 1 }}>{Math.round(s.overall)}%</div>
              <div style={{ fontSize: 8.5, color: '#64748b', marginTop: 2 }}>S{w.week}/{rows.length}</div>
            </div>
          </div>
          <div style={{ fontSize: 9, color: '#64748b', marginTop: 3, textTransform: 'uppercase', letterSpacing: '1px', fontWeight: 700 }}>Overall</div>
        </div>
      </div>

      {/* Stage progress bar */}
      <StageBar row={row} capital={s.capital} pct={s.pct} remaining={s.remaining} next={s.next} week={w.week} weekPnl={s.weekPnl} ladder={s.ladder} />

      {/* Table + right panels */}
      <div style={{ display: 'grid', gridTemplateColumns: '1.5fr 1fr', gap: 8, marginBottom: 8, alignItems: 'stretch' }}>
        <div style={card({ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', display: 'flex', flexDirection: 'column' })}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
            <span style={{ ...cap('#c9a84c'), fontSize: 12, fontWeight: 800 }}>💰 Wealth Growth Plan</span>
            <div style={{ flex: 1, height: 1, background: 'linear-gradient(90deg, #c9a84c33, transparent)' }} />
            {done > 0 && <span style={{ background: 'linear-gradient(135deg, #1a1500, #0f172a)', border: '1px solid #f59e0b44', borderRadius: 5, padding: '2px 8px', fontSize: 11, color: '#f59e0b', fontWeight: 700 }}>🔥 {done}w done</span>}
            <span style={{ fontSize: 11, color: '#475569', fontWeight: 600 }}>{rows.length} stages</span>
          </div>
          <div className="wealth-table-wrap" style={{ maxHeight: 560, flex: 1 }}>
            <table className="wealth-table" data-testid="wealth-table">
              <thead><tr>
                <th style={{ textAlign: 'left' }}>Stage</th><th style={{ color: '#c9a84c' }}>Start</th><th style={{ color: '#c9a84c' }}>T1</th><th style={{ color: '#c9a84c' }}>T2</th><th style={{ color: '#c9a84c' }}>T3</th>
                <th>Profit</th><th>Withdraw</th><th style={{ color: '#f59e0b' }}>Cum W/D</th><th style={{ color: '#22d3ee' }}>Total</th><th style={{ textAlign: 'left' }}>Phase</th><th>MS</th>
              </tr></thead>
              <tbody>{rows.map((r) => <PlanRow key={r.week} r={r} week={w.week} capital={s.capital} />)}</tbody>
            </table>
          </div>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 8, minHeight: 0 }}>
          <div style={card({ background: `linear-gradient(135deg, ${wg.bg}, #0b1120)`, border: `1px solid ${wg.c}33` })} data-testid="week-tracker">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}>
              <span style={cap('#64748b')}>📊 Week P&amp;L Tracker</span><div style={{ flex: 1, height: 1, background: '#1e293b' }} />
              <span style={{ fontSize: 20, fontWeight: 900, color: wg.c, fontFamily: MONO, lineHeight: 1 }}>{wg.g}</span><span style={{ fontSize: 11, color: wg.c, opacity: 0.8 }}>{wg.label}</span>
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline', marginBottom: 8 }}>
              <span style={{ fontSize: 19, fontWeight: 800, color: s.weekPnl >= 0 ? '#4ade80' : '#ef4444', fontFamily: MONO }}>{s.weekPnl >= 0 ? '+' : ''}{fmt(s.weekPnl)}</span>
              <span style={{ fontSize: 11, color: '#64748b' }}>{s.trades} trade{s.trades !== 1 ? 's' : ''} · target {fmt(row.profit)}</span>
            </div>
            <div style={{ position: 'relative', height: 7, background: '#1e293b', borderRadius: 4, marginBottom: 20 }}>
              <div style={{ height: '100%', width: `${clamp(weekPct, 0, 100)}%`, background: `linear-gradient(90deg, ${wg.c}88, ${wg.c})`, borderRadius: 4 }} />
              {[{ l: 'T1', p: 33, c: '#22c55e' }, { l: 'T2', p: 66, c: '#3b82f6' }, { l: 'T3', p: 100, c: '#a78bfa' }].map((m) => (
                <div key={m.l}><div style={{ position: 'absolute', left: `${m.p}%`, top: -3, transform: 'translateX(-50%)', width: 1, height: 13, background: `${m.c}55` }} /><div style={{ position: 'absolute', left: `${clamp(m.p, 4, 96)}%`, top: 11, transform: 'translateX(-50%)', fontSize: 9.5, color: `${m.c}bb` }}>{m.l}</div></div>
              ))}
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 11.5 }}>
              <span style={{ color: '#64748b' }}>Progress: <b style={{ color: wg.c }}>{weekPct.toFixed(0)}%</b></span>
              <span style={{ color: '#64748b' }}>Remaining: <b style={{ color: '#f59e0b' }}>{fmt(Math.max(0, row.profit - s.weekPnl))}</b></span>
            </div>
          </div>

          <div style={card({ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)' })} data-testid="phase-breakdown">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}><span style={cap('#64748b')}>Phase Breakdown</span><div style={{ flex: 1, height: 1, background: '#1e293b' }} /></div>
            <table style={{ width: '100%', borderCollapse: 'collapse' }}>
              <thead><tr style={{ borderBottom: '1px solid #1e293b' }}>{['Phase', 'Stages', 'Start', 'End', 'Profit'].map((h) => <th key={h} style={{ padding: '4px 6px', textAlign: 'left', color: '#475569', fontSize: 10, fontWeight: 700 }}>{h}</th>)}</tr></thead>
              <tbody>{phases(rows, w.week).map(([name, d]) => (
                <tr key={name} style={{ borderBottom: '1px solid #1e293b22', background: d.active ? `${d.color}10` : 'transparent' }}>
                  <td style={{ padding: '5px 6px', color: d.color, fontWeight: d.active ? 800 : 600, fontSize: 12 }}>{d.active ? '⚡ ' : ''}{name}</td>
                  <td style={{ padding: '5px 6px', color: '#a9b7d4', fontSize: 12 }}>{d.count}</td>
                  <td style={{ padding: '5px 6px', color: '#94a3b8', fontFamily: MONO, fontSize: 11.5 }}>{fmt(d.start)}</td>
                  <td style={{ padding: '5px 6px', color: '#94a3b8', fontFamily: MONO, fontSize: 11.5 }}>{fmt(d.end)}</td>
                  <td style={{ padding: '5px 6px', color: '#4ade80', fontWeight: 600, fontFamily: MONO, fontSize: 11.5 }}>{fmt(d.profit)}</td>
                </tr>))}</tbody>
            </table>
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1.2fr', gap: 8, flex: 1, alignItems: 'stretch' }}>
            <div style={card({ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', display: 'flex', flexDirection: 'column' })} data-testid="plan-summary">
              <div style={{ ...cap('#64748b'), marginBottom: 8 }}>Plan Summary</div>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6, flex: 1 }}>
                {[
                  { l: 'Done', v: `${done}/${rows.length}`, c: '#4ade80' },
                  { l: 'Growth', v: `${(last.total / (rows[0]!.tradeStart || 1)).toFixed(1)}x`, c: '#22d3ee' },
                  { l: 'Profit', v: fmt(rows.reduce((a, r) => a + r.profit, 0)), c: '#4ade80' },
                  { l: 'W/D', v: fmt(last.cumWithdraw), c: '#f59e0b' },
                  { l: 'Weeks', v: `~${rows.length - w.week + 1}w`, c: '#a78bfa' },
                  { l: 'Final', v: fmt(last.total), c: '#22d3ee' },
                ].map((x) => (
                  <div key={x.l} style={{ background: '#0a0f1a', border: '1px solid #1e293b', borderRadius: 7, padding: '9px 6px', textAlign: 'center', display: 'flex', flexDirection: 'column', justifyContent: 'center' }}>
                    <div style={{ color: x.c, fontSize: 16, fontWeight: 900, fontFamily: MONO, lineHeight: 1.1 }}>{x.v}</div>
                    <div style={{ color: '#475569', fontSize: 9.5, fontWeight: 700, letterSpacing: '0.6px', marginTop: 4, textTransform: 'uppercase' }}>{x.l}</div>
                  </div>
                ))}
              </div>
            </div>
            <div style={card({ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', display: 'flex', flexDirection: 'column', minHeight: 230 })} data-testid="wealth-curve">
              <div style={{ ...cap('#64748b'), marginBottom: 6 }}>Wealth Curve</div>
              <div style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }}>
                <EliteWealthChart rows={rows} trades={[...trades].reverse()} currentStage={w.week} uid="real" fillContainer />
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* Stats strip */}
      <div style={{ display: 'flex', gap: 8, marginBottom: 8 }} data-testid="wealth-stats">
        {[
          { l: 'Stage', v: `S${w.week}` }, { l: 'Ladder', v: s.ladder }, { l: 'Done', v: `${done}/${rows.length}` },
          { l: 'Held', v: fmt(row.heldAmt) }, { l: 'Cum W/D', v: fmt(rows[w.week - 2]?.cumWithdraw ?? 0) }, { l: 'Book Capital', v: fmt(s.book), wide: true },
        ].map((x) => (
          <div key={x.l} style={{ flex: x.wide ? 1.4 : 1, background: '#131a2b', border: '1px solid #1e293b', borderRadius: 8, padding: '8px 10px', textAlign: 'center' }}>
            <div style={{ fontSize: 16, fontWeight: 800, color: '#e2e8f0', fontFamily: MONO }}>{x.v}</div>
            <div style={{ fontSize: 9.5, color: '#475569', textTransform: 'uppercase', letterSpacing: '0.6px', marginTop: 2 }}>{x.l}</div>
          </div>
        ))}
      </div>

      {/* V2 addition: the wealth journal, so every capital change is visible */}
      <div style={card({ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)' })} data-testid="wealth-journal">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}><span style={cap('#64748b')}>Wealth journal · every capital change</span><div style={{ flex: 1, height: 1, background: '#1e293b' }} /></div>
        <table className="wealth-table" style={{ minWidth: 0 }}><thead><tr><th style={{ textAlign: 'left' }}>Time</th><th style={{ textAlign: 'left' }}>Kind</th><th>Amount</th><th style={{ textAlign: 'left' }}>Source</th><th style={{ textAlign: 'left' }}>Trade</th></tr></thead>
          <tbody>{w.journal.slice(0, 12).map((j) => (
            <tr key={j.postingId}><td>{etTime(j.ts)}</td><td style={{ textAlign: 'left', color: j.kind === 'TRADE_PNL' ? '#22d3ee' : j.kind === 'WITHDRAWAL' ? '#f59e0b' : j.kind === 'PLAN_FLOOR_CREDIT' ? '#a78bfa' : '#94a3b8' }}>{j.kind.replace(/_/g, ' ')}</td>
              <td style={{ color: signColor(j.amount), fontWeight: 700 }}>{money(j.amount, { sign: true })}</td><td style={{ textAlign: 'left', color: j.structure === 'SPREAD' ? '#a78bfa' : '#94a3b8' }}>{j.structure === 'SPREAD' ? 'spread' : j.structure === 'SINGLE' ? 'single-leg' : ''} {j.lane ?? ''}</td><td style={{ textAlign: 'left', color: '#c9a84c' }}>{j.ref ?? j.note}</td></tr>))}</tbody></table>
      </div>
      <div style={{ textAlign: 'center', color: '#334155', fontSize: 11, marginTop: 10 }}>Intellect Finance Lab — Wealth Milestone Tracker</div>

      {wd !== null && (
        <ConfirmBox title={`Record withdrawal · ${w.plan}`} okText="Record withdrawal" onCancel={() => setWd(null)}
          onOk={async () => { const n = Number(wd); if (n > 0) await run('wealth_withdraw', { plan: w.plan, amount: n.toFixed(2) }, `Withdrawal ${fmt(n)} recorded`); setWd(null) }}
          text={<><div className="row" style={{ marginBottom: 8 }}><span>Amount $</span><input className="input grow" autoFocus value={wd} onChange={(e) => setWd(e.target.value.replace(/[^\d.]/g, ''))} aria-label="Withdrawal amount" data-testid="withdraw-amount" /></div>
            Book and sizing capital drop to {fmt(s.book - (Number(wd) || 0))} / {fmt(s.sizing - (Number(wd) || 0))}. No money moves at the broker.</>} />
      )}
    </div>
  )
}

function StageBar({ row, capital, pct, remaining, next, week, weekPnl, ladder }: { row: WealthLadderRow; capital: number; pct: number; remaining: number; next: { label: string; value: number }; week: number; weekPnl: number; ladder: string }) {
  const bar = clamp(pct, 0, 100)
  const range = row.t3 - row.tradeStart || 1
  const markers = [
    { l: 'Start', v: row.tradeStart, p: 0, c: '#475569' }, { l: 'T1', v: row.t1, p: ((row.t1 - row.tradeStart) / range) * 100, c: '#22c55e' },
    { l: 'T2', v: row.t2, p: ((row.t2 - row.tradeStart) / range) * 100, c: '#3b82f6' }, { l: 'T3', v: row.t3, p: 100, c: '#a78bfa' },
  ]
  const avg = row.profit / 3
  return (
    <div style={card({ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', marginBottom: 8, padding: '10px 16px 6px' })} data-testid="stage-bar">
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span style={{ color: '#c9a84c', fontSize: 13, fontWeight: 800 }}>S{week} · {row.phase}</span>
          <span style={{ background: '#c9a84c22', border: '1px solid #c9a84c44', borderRadius: 4, padding: '1px 7px', fontSize: 11, color: '#c9a84c', fontWeight: 700 }}>{ladder}</span>
          {weekPnl !== 0 && <span style={{ fontSize: 11.5, color: weekPnl > 0 ? '#4ade80' : '#ef4444', fontFamily: MONO, fontWeight: 700 }}>{weekPnl > 0 ? '+' : ''}{fmt(weekPnl)} this week</span>}
        </div>
        <span style={{ color: '#f59e0b', fontSize: 13, fontWeight: 900, fontFamily: MONO }}>{Math.round(pct)}%</span>
      </div>
      <div style={{ position: 'relative', height: 9, background: '#1e293b', borderRadius: 5, marginBottom: 48, marginTop: 14 }}>
        <div style={{ height: '100%', width: `${bar}%`, background: 'linear-gradient(90deg, #c9a84c, #f59e0b)', borderRadius: 5, boxShadow: '0 0 8px #f59e0b44', transition: 'width .6s' }} />
        <div style={{ position: 'absolute', left: `${bar}%`, top: -17, transform: 'translateX(-50%)', fontSize: 24, lineHeight: 1, zIndex: 2, filter: 'drop-shadow(0 0 6px #f59e0b88)' }}>🛫</div>
        <div style={{ position: 'absolute', left: `${clamp(bar, 4, 92)}%`, top: 14, transform: 'translateX(-50%)', fontSize: 10.5, fontWeight: 700, color: remaining > 0 ? '#f59e0b' : '#4ade80', whiteSpace: 'nowrap', zIndex: 3, background: '#0b1120', padding: '1px 6px', borderRadius: 4, border: `1px solid ${remaining > 0 ? '#f59e0b33' : '#4ade8033'}` }}>
          {remaining > 0 ? `${fmt(remaining)} to ${next.label}` : `✓ ${next.label} reached`}
        </div>
        {markers.map((m) => {
          const reached = capital >= m.v
          const need = !reached && m.l !== 'Start' && avg > 0 ? Math.ceil((m.v - capital) / avg) : null
          return (
            <div key={m.l} style={{ position: 'absolute', left: `${clamp(m.p, 0, 100)}%`, transform: 'translateX(-50%)', textAlign: 'center', top: 30, zIndex: 1 }}>
              <div style={{ width: 1, height: 6, background: reached ? m.c : '#334155', margin: '0 auto 2px' }} />
              <div style={{ fontSize: 11, fontWeight: 700, color: reached ? m.c : '#64748b', whiteSpace: 'nowrap' }}>{reached && m.l !== 'Start' ? '✓ ' : ''}{m.l}</div>
              <div style={{ fontSize: 10, color: reached ? m.c : '#475569', whiteSpace: 'nowrap' }}>{fmt(m.v)}</div>
              {need && <div style={{ fontSize: 9, color: '#f59e0bbb', marginTop: 1 }}>~{need}t</div>}
            </div>
          )
        })}
      </div>
    </div>
  )
}

function PlanRow({ r, week, capital }: { r: WealthLadderRow; week: number; capital: number }) {
  const isActive = r.week === week, isPast = r.week < week
  const rCap = isActive ? Math.max(capital, r.tradeStart) : isPast ? r.t3 : 0
  const ms = [r.t1, r.t2, r.t3].map((t, i) => isPast ? 'done' : isActive && rCap >= t ? 'done' : isActive && (i === 0 || rCap >= [r.t1, r.t2][i - 1]!) ? 'current' : 'upcoming')
  const glyphs = ms.map((m) => (m === 'done' ? { t: '🏆', c: '#4ade80', cls: '' } : m === 'current' ? { t: '⚡', c: '#c9a84c', cls: 'pulse' } : { t: '○', c: '#334155', cls: '' }))
  const pin = isActive ? (rCap >= r.t3 ? 't3' : rCap >= r.t2 ? 't2' : rCap >= r.t1 ? 't1' : 'start') : null
  const tgt = isActive ? (pin === 'start' ? 't1' : pin === 't1' ? 't2' : pin === 't2' ? 't3' : null) : null
  const cell = (k: 't1' | 't2' | 't3', v: number) => (
    <td style={{ color: isPast ? '#4ade80' : pin === k ? '#4ade80' : tgt === k ? '#c9a84c' : '#94a3b8' }}>{fmt(v)}{isPast ? ' ✓' : pin === k ? ' 📌' : tgt === k ? ' 🎯' : ''}</td>
  )
  return (
    <tr className={isActive ? 'wealth-row-active' : isPast ? 'wealth-row-past' : ''}>
      <td style={isActive ? { color: '#c9a84c', fontWeight: 800 } : undefined}>{isActive ? `⚡ S${r.week}` : isPast ? `S${r.week} ✓` : `S${r.week}`}</td>
      <td style={isActive ? { color: pin === 'start' ? '#4ade80' : '#c9a84c', fontWeight: 800 } : undefined}>{fmt(r.tradeStart)}{pin === 'start' ? ' 📌' : ''}</td>
      {cell('t1', r.t1)}{cell('t2', r.t2)}{cell('t3', r.t3)}
      <td style={{ color: '#4ade80' }}>{fmt(r.profit)}</td>
      <td>{fmt(r.withdraw)}</td>
      <td style={{ color: '#f59e0b' }}>{fmt(r.cumWithdraw)}</td>
      <td style={{ color: '#22d3ee', fontWeight: 600 }}>{fmt(r.total)}</td>
      <td style={{ textAlign: 'left', color: phaseColor(r.phase), fontWeight: 600 }}>{r.phase || '—'}</td>
      <td style={{ textAlign: 'center', letterSpacing: 2 }}>{glyphs.map((g, i) => <span key={i} className={g.cls} style={{ color: g.c }}>{g.t} </span>)}</td>
    </tr>
  )
}

function phases(rows: WealthLadderRow[], week: number) {
  const out: Record<string, { count: number; start: number; end: number; profit: number; color: string; active: boolean }> = {}
  for (const r of rows) {
    const p = r.phase || 'Unknown'
    out[p] ??= { count: 0, start: r.tradeStart, end: 0, profit: 0, color: phaseColor(p), active: false }
    out[p].count++; out[p].end = r.t3; out[p].profit += r.profit
    if (r.week === week) out[p].active = true
  }
  return Object.entries(out)
}
