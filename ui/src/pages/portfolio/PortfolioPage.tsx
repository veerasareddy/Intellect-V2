// Portfolio (docs/ui/wireframes/portfolio.md, REQ-UI-032, REQ-UI-033).
// Where the money is and whether the plan is on track. DRY-book trades never count here.
import { useState } from 'react'
import { useTopic } from '../../client'
import { VENUE_LABEL } from '../../contract/instrument'
import type { VenueView, WealthPlanView } from '../../contract/live'
import { ConfirmBox, PageHeader, run } from '../../app/Shell'
import { useUi } from '../../app/store'
import { Bar, Btn, etTime, money, SectionCard, signColor, StatusBadge } from '../../dna/components'

export default function PortfolioPage() {
  const venues = useTopic<VenueView[]>('venues')
  const plans = useTopic<WealthPlanView[]>('wealth')
  const go = useUi((s) => s.setPage), set = useUi((s) => s.set)
  const [sel, setSel] = useState<string | null>(null)
  const [amt, setAmt] = useState('')
  const [confirm, setConfirm] = useState(false)
  const [ladder, setLadder] = useState(false)
  const active = plans?.find((p) => p.active)
  const w = plans?.find((p) => p.plan === (sel ?? active?.plan)) ?? active
  const row = w ? w.ladder[w.week - 1] : undefined
  const pnlRows = w ? w.journal.filter((j) => j.kind === 'TRADE_PNL') : []
  const week = pnlRows.reduce((s, j) => s + Number(j.amount), 0)
  const fromSpreads = pnlRows.filter((j) => j.structure === 'SPREAD').reduce((s, j) => s + Number(j.amount), 0)
  const n = Number(amt) || 0
  return (
    <div className="page" data-testid="portfolio-page">
      <PageHeader title="Portfolio" />
      <div className="grid" style={{ gridTemplateColumns: 'repeat(4, minmax(0,1fr))', marginBottom: 8 }} data-testid="broker-cards">
        {(venues ?? []).map((v) => {
          const a = v.accounts[0]
          return (
            <SectionCard key={v.venue} title={`${VENUE_LABEL[v.venue]}${a ? ` ····${a.account.slice(-4)}` : ''}`} right={<StatusBadge tone={v.state === 'READY' ? 'green' : v.state === 'NOT_LINKED' ? 'dim' : 'red'}>{v.state.replace('_', ' ')}</StatusBadge>} testId={`broker-card-${v.venue}`} style={{ opacity: a ? 1 : 0.6 }}>
              {a ? (
                <div className="kv">
                  <span>Net liq</span><span style={{ fontWeight: 800 }}>{money(a.netLiq)}</span><span>Cash</span><span>{money(a.cash)}</span>
                  <span>Buying power</span><span>{money(a.buyingPower)}</span><span>Today</span><span style={{ color: signColor(a.todayPnl) }}>{money(a.todayPnl, { sign: true })}</span>
                  <span>Positions</span><span>{a.positions}</span><span>Day trades left</span><span>{a.dayTrades}</span>
                </div>
              ) : <div className="dim">Not linked. <button type="button" className="btn sm" onClick={() => { set({ configSection: 'brokers_and_routing' }); go('config') }}>Link in Config →</button></div>}
            </SectionCard>
          )
        })}
      </div>

      {!w || !row ? <div className="empty">Wealth plans loading…</div> : <>
        <SectionCard title="Wealth plan" testId="wealth-plan" right={<span className="row">
          <select className="input" value={w.plan} onChange={(e) => setSel(e.target.value)} aria-label="Wealth plan" data-testid="plan-select">{(plans ?? []).map((p) => <option key={p.plan} value={p.plan}>{p.plan}{p.active ? ' (active)' : ''}</option>)}</select>
          {!w.active && <Btn size="sm" tone="gold" onClick={() => run('wealth_active', { plan: w.plan }, `${w.plan} is the active plan from the next trade`)}>Make active</Btn>}</span>}>
          <div className="row wrap" style={{ gap: 22, alignItems: 'flex-end' }}>
            <div><div className="hero-label">Week</div><div className="hero-value" style={{ fontSize: 20 }}>{w.week} <span className="dim" style={{ fontSize: 12 }}>of {w.ladder.length} · grade {w.grade}</span></div></div>
            <div data-testid="week-vs-plan"><div className="hero-label">This week · actual vs plan</div><div className="hero-value" style={{ fontSize: 20, color: signColor(week) }}>{money(week.toFixed(2), { sign: true })} <span className="dim" style={{ fontSize: 12 }}>vs {money(String(row.profit))} {week >= row.profit ? '✓ ahead' : `· ${money((row.profit - week).toFixed(2))} to go`}</span></div>
              <div className="dim">single-leg {money((week - fromSpreads).toFixed(2), { sign: true })} · spreads {money(fromSpreads.toFixed(2), { sign: true })}</div></div>
            <div><div className="hero-label">Book</div><div className="hero-value" style={{ fontSize: 20 }}>{money(w.book)}</div></div>
            <div><div className="hero-label">Sizing</div><div className="hero-value" style={{ fontSize: 20 }}>{money(w.sizing)}</div></div>
            <div><div className="hero-label">Credit</div><div className="hero-value" style={{ fontSize: 20 }}>{money(w.credit)}</div></div>
          </div>
          <div className="dim" style={{ marginTop: 6 }}>Sizing = book + plan-floor credit. The credit is a sizing allowance, not money. Next level: {w.level === 'T3' ? 'week advances' : `${w.level === 'trade_start' ? 'T1' : w.level === 'T1' ? 'T2' : 'T3'} at ${money(String(w.level === 'trade_start' ? row.t1 : w.level === 'T1' ? row.t2 : row.t3))}`}.</div>
          <Curve w={w} />
          <div className="row wrap" style={{ marginTop: 6, gap: 4 }} data-testid="milestones">
            <span className="label">Milestones</span>
            {w.ladder.slice(Math.max(0, w.week - 3), w.week + 5).map((l) => <span key={l.week} className={`badge ${l.week < w.week ? 'green' : l.week === w.week ? 'gold' : 'dim'}`}>W{l.week} {money(String(l.endWeek)).replace('.00', '')} {l.week < w.week ? '✓' : l.week === w.week ? '↗' : ''}</span>)}
          </div>
        </SectionCard>
        <div className="grid" style={{ gridTemplateColumns: 'minmax(0,1.5fr) minmax(0,1fr)', marginTop: 8 }}>
          <SectionCard title="Wealth journal" testId="wealth-journal">
            <div className="scroll" style={{ maxHeight: 300 }}>
              <table className="tbl"><thead><tr><th>Time</th><th>Kind</th><th className="r">Amount</th><th>Source</th><th>Trade</th></tr></thead>
                <tbody>{w.journal.map((j) => <tr key={j.postingId}><td>{etTime(j.ts)}</td><td><span className={`badge ${j.kind === 'TRADE_PNL' ? 'cyan' : j.kind === 'WITHDRAWAL' ? 'amber' : j.kind === 'PLAN_FLOOR_CREDIT' ? 'purple' : 'dim'}`}>{j.kind}</span></td><td className="r" style={{ color: signColor(j.amount) }}>{money(j.amount, { sign: true })}</td><td>{j.structure === 'SPREAD' ? <span className="badge purple">spread</span> : j.structure === 'SINGLE' ? <span className="badge dim">single</span> : ''} <span className="dim">{j.lane ?? ''}</span></td><td className="dim">{j.ref ?? j.note}</td></tr>)}</tbody></table>
            </div>
          </SectionCard>
          <SectionCard title="Withdrawal" testId="withdraw-card">
            <div className="row"><span className="label">Amount $</span><input className="input grow" value={amt} onChange={(e) => setAmt(e.target.value.replace(/[^\d.]/g, ''))} aria-label="Withdrawal amount" data-testid="withdraw-amount" /></div>
            <div className="kv" style={{ marginTop: 8 }}><span>New book</span><span>{money((Number(w.book) - n).toFixed(2))}</span><span>New sizing</span><span>{money((Number(w.sizing) - n).toFixed(2))}</span></div>
            <div style={{ marginTop: 6 }}><Bar value={Number(w.book) - n} max={Number(w.book) || 1} color={n > Number(w.book) ? 'var(--red)' : 'var(--gold)'} /></div>
            <div className="row" style={{ marginTop: 8, justifyContent: 'flex-end' }}><Btn tone="primary" disabled={n <= 0 || n > Number(w.book)} onClick={() => setConfirm(true)} testId="withdraw-submit">Record withdrawal</Btn></div>
            <div className="dim" style={{ marginTop: 6 }}>Records a WITHDRAWAL posting on {w.plan}. No money moves at the broker.</div>
          </SectionCard>
        </div>
        <SectionCard title="Ladder" style={{ marginTop: 8 }} testId="ladder" right={<Btn size="sm" onClick={() => setLadder((x) => !x)}>{ladder ? '▾ hide' : '▸ show'} {w.ladder.length} weeks</Btn>}>
          {ladder ? (
            <div className="scroll" style={{ maxHeight: 360 }}>
              <table className="tbl"><thead><tr><th>Week</th><th className="r">Start</th><th className="r">Trade start</th><th className="r">T1</th><th className="r">T2</th><th className="r">T3</th><th className="r">Profit</th><th className="r">End week</th><th className="r">Withdraw</th><th>Phase</th></tr></thead>
                <tbody>{w.ladder.map((l) => <tr key={l.week} style={l.week === w.week ? { background: 'var(--gold-soft)', color: 'var(--gold)' } : undefined}><td>{l.week}</td><td className="r">{l.start.toLocaleString()}</td><td className="r">{l.tradeStart.toLocaleString()}</td><td className="r">{l.t1.toLocaleString()}</td><td className="r">{l.t2.toLocaleString()}</td><td className="r">{l.t3.toLocaleString()}</td><td className="r">{l.profit.toLocaleString()}</td><td className="r">{l.endWeek.toLocaleString()}</td><td className="r">{l.withdraw.toLocaleString()}</td><td className="dim">{l.phase}</td></tr>)}</tbody></table>
            </div>
          ) : <div className="dim">Current week {w.week}: start {money(String(row.tradeStart))} · T1 {money(String(row.t1))} · T2 {money(String(row.t2))} · T3 {money(String(row.t3))}</div>}
        </SectionCard>
        {confirm && <ConfirmBox title={`Withdraw ${money(n.toFixed(2))} from ${w.plan}?`} okText="Record withdrawal" onCancel={() => setConfirm(false)} onOk={async () => { const r = await run('wealth_withdraw', { plan: w.plan, amount: n.toFixed(2) }, `Withdrawal ${money(n.toFixed(2))} recorded`); if (r.ok) setAmt(''); setConfirm(false) }} text={`Book and sizing capital drop to ${money((Number(w.book) - n).toFixed(2))}. Position sizing uses the new value from the next trade.`} />}
      </>}
    </div>
  )
}

/** Plan (gold) vs actual (green) by week. The mock only has this week's actual history. */
function Curve({ w }: { w: WealthPlanView }) {
  const weeks = w.ladder.slice(0, Math.min(w.ladder.length, Math.max(12, w.week + 6)))
  const plan = [w.ladder[0]!.start, ...weeks.map((l) => l.endWeek)]
  const actual = [w.ladder[0]!.start, ...w.ladder.slice(0, w.week - 1).map((l) => l.endWeek), Number(w.book)]
  const W = 900, H = 170, P = 8
  const hi = Math.max(...plan, ...actual), lo = Math.min(...plan, ...actual)
  const x = (i: number) => P + (i / (plan.length - 1)) * (W - 2 * P)
  const y = (v: number) => P + (1 - (v - lo) / (hi - lo || 1)) * (H - 2 * P)
  const path = (vs: number[]) => vs.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(' ')
  return (
    <div style={{ marginTop: 10 }} data-testid="compounding-curve">
      <div className="row"><span className="label">Compounding curve</span><span className="row" style={{ gap: 10 }}><span className="gold">── plan</span><span className="green">── actual</span></span></div>
      <svg viewBox={`0 0 ${W} ${H}`} width="100%" height={H} role="img" aria-label="Plan versus actual by week">
        <line x1={x(w.week)} x2={x(w.week)} y1={0} y2={H} stroke="#334155" strokeDasharray="3 3" />
        <text x={x(w.week) + 4} y={12} fill="#64748b" fontSize="10" fontFamily="JetBrains Mono, monospace">NOW W{w.week}</text>
        <path d={path(plan)} fill="none" stroke="#c9a84c" strokeWidth="1.6" />
        <path d={path(actual)} fill="none" stroke="#4ade80" strokeWidth="2" />
        <circle cx={x(actual.length - 1)} cy={y(actual[actual.length - 1]!)} r="4" fill="#4ade80" />
      </svg>
    </div>
  )
}
