// Dashboard (docs/ui/wireframes/dashboard.md, REQ-UI-011 … REQ-UI-014)
// "Is it safe, and how is today going?" in 5 seconds. Every card links to its owning page.
import { useMemo, useState } from 'react'
import { useTopic } from '../../client'
import { VENUE_LABEL } from '../../contract/instrument'
import type { AlertView, ConfigSectionView, HealthView, ReceiptView, VenueView, WealthPlanView } from '../../contract/live'
import { ConfirmBox, PageHeader, run, useMode, useSystem } from '../../app/Shell'
import { useUi } from '../../app/store'
import { Bar, Btn, etTime, money, SectionCard, signColor, StatusBadge } from '../../dna/components'
import { latestReceipts, useOrders, usePositions, useSpreads } from '../shared'

interface EventRow { seq: number; ts: number; stream: string; type: string; text: string; trade: string | null }
const NOISE = /LedgerEntryPosted|CommissionReported|OrderStateChanged|OrderCreated|TradePlanned|BrokerPositionQueried/
const FILTERS = { Key: (e: EventRow) => !NOISE.test(e.type), All: () => true, Fills: (e: EventRow) => e.type === 'ExecutionConfirmed', Exits: (e: EventRow) => /StopLadder|ShieldStateChanged|ReceiptIssued/.test(e.type) || /EXITING|CLOSED/.test(e.text), Signals: (e: EventRow) => e.type === 'DecisionRecorded', Risk: (e: EventRow) => /Protection|Policy|Kill|FeedQuality|Venue/.test(e.type) || /KILL/.test(e.text), System: (e: EventRow) => /ModeChanged|Config|Venue/.test(e.type) } as const
type FilterKey = keyof typeof FILTERS

export default function DashboardPage() {
  const mode = useMode()
  const sys = useSystem()
  const health = useTopic<HealthView>('health')
  const venues = useTopic<VenueView[]>('venues')
  const receipts = useTopic<ReceiptView[]>('receipts')
  const spreadReceipts = useTopic<ReceiptView[]>('spread_receipts')
  const wealth = useTopic<WealthPlanView[]>('wealth')
  const alerts = useTopic<AlertView[]>('alerts')
  const events = useTopic<EventRow[]>('events')
  const cfg = useTopic<ConfigSectionView[]>('config')
  const positions = usePositions() ?? []
  const spreads = useSpreads() ?? []
  const orders = useOrders() ?? []
  const set = useUi((s) => s.set), go = useUi((s) => s.setPage)
  const [filter, setFilter] = useState<FilterKey>('Key')
  const [paused, setPaused] = useState<EventRow[] | null>(null)
  const [kill, setKill] = useState(false)

  const real = useMemo(() => [...latestReceipts(receipts ?? []), ...latestReceipts(spreadReceipts ?? [])].filter((r) => r.book !== 'DRY'), [receipts, spreadReceipts])
  const realized = real.reduce((s, r) => s + Number(r.net), 0)
  const open = positions.filter((p) => p.book !== 'DRY').reduce((s, p) => s + Number(p.pnl), 0) + spreads.filter((x) => x.book !== 'DRY').reduce((s, x) => s + Number(x.pnl), 0)
  const net = realized + open
  const wins = real.filter((r) => Number(r.net) > 0).length
  const limit = Number(cfg?.find((c) => c.sectionKey === 'risk_rails')?.values['risk.max_daily_loss_owner'] ?? 1000)
  const lossUsed = Math.max(0, -net)
  const plan = wealth?.find((w) => w.active)
  const row = plan?.ladder[plan.week - 1]
  const weekActual = plan ? plan.journal.filter((j) => j.kind === 'TRADE_PNL').reduce((s, j) => s + Number(j.amount), 0) : 0
  const spreadPnl = spreads.reduce((s, x) => s + Number(x.pnl), 0)

  const linked = (venues ?? []).filter((v) => v.state !== 'NOT_LINKED')
  const feeds = health?.feeds.filter((f) => f.symbol !== 'VIX') ?? []
  const stale = feeds.filter((f) => f.quality !== 'LIVE')
  const blocked = mode?.killSwitch ? { why: 'Kill switch engaged — EXIT ONLY', scope: 'all instruments' }
    : sys && sys.platform !== 'READY' ? { why: `Engine ${sys.platform}`, scope: 'all instruments' }
    : linked.some((v) => v.state === 'DOWN') ? { why: `${linked.filter((v) => v.state === 'DOWN').map((v) => VENUE_LABEL[v.venue]).join(', ')} DOWN`, scope: 'that broker\'s accounts' }
    : stale.length ? { why: `feed ${stale.map((f) => `${f.symbol} ${f.quality.toLowerCase()} ${(f.ageMs / 1000).toFixed(0)} s`).join(', ')}`, scope: stale.map((f) => f.symbol).join(', ') }
    : null

  const feed = (paused ?? events ?? []).filter(FILTERS[filter]).slice(0, 14)
  const lastClosed = [...latestReceipts(receipts ?? []), ...latestReceipts(spreadReceipts ?? [])].sort((a, b) => b.lastExitTs - a.lastExitTs).slice(0, 5)
  const attention = (alerts ?? []).filter((a) => !a.acked && a.severity !== 'INFO').slice(0, 6)

  return (
    <div className="page" data-testid="dashboard-page">
      <PageHeader title="Dashboard">
        <span className="grow" />
        <Btn tone={mode?.killSwitch ? 'green' : 'red'} onClick={() => setKill(true)} testId="kill-switch">{mode?.killSwitch ? 'Release kill switch' : 'Engage kill switch'}</Btn>
      </PageHeader>

      <SectionCard testId="readiness">
        <div className="row wrap" style={{ gap: 6 }}>
          <span className="label">Readiness</span>
          <Ready ok={sys?.platform === 'READY'} warn={sys?.platform === 'EXIT_ONLY'} text={`Engine ${sys?.platform ?? '…'}`} onClick={() => set({ diagnosticsOpen: true })} />
          {(venues ?? []).filter((v) => v.state !== 'NOT_LINKED').map((v) => <Ready key={v.venue} ok={v.state === 'READY'} text={`${VENUE_LABEL[v.venue]} ····${v.accounts[0]?.account.slice(-4) ?? ''} ${v.roles.join('+')}`} onClick={() => set({ diagnosticsOpen: true })} />)}
          <Ready ok={stale.length === 0} warn={stale.length > 0 && stale.length < feeds.length} text={`Feeds ${feeds.length - stale.length}/${feeds.length}`} onClick={() => set({ diagnosticsOpen: true })} />
          {health && <Ready ok={health.chain.vogReady / health.chain.total >= 0.8} warn text={`Option history ${health.chain.vogReady}/${health.chain.total}`} onClick={() => go('tracking')} />}
          <span className={`chip ${mode?.killSwitch ? 'offline' : 'live'}`}>{mode?.killSwitch ? '⚠ Kill ON' : '✓ Kill OFF'}</span>
        </div>
        {blocked && <div className="amber" style={{ marginTop: 8, fontWeight: 700 }} data-testid="blocked-line">⚠ Automated entries blocked for {blocked.scope}: {blocked.why} — exits and protection continue</div>}
      </SectionCard>

      <div className="grid" style={{ gridTemplateColumns: 'repeat(5, minmax(0,1fr))', margin: '8px 0' }}>
        <Card label="Today net" value={money(net.toFixed(2), { sign: true })} color={signColor(net)} sub={`${real.length} closed · ${real.length ? Math.round((wins / real.length) * 100) : 0}% win · open ${money(open.toFixed(2), { sign: true })}`} accent testId="card-net" />
        <Card label="Daily loss used" value={`${money(lossUsed.toFixed(2))} / ${money(limit.toFixed(2))}`} sub={<Bar value={lossUsed} max={limit} color={lossUsed >= limit ? 'var(--red)' : lossUsed >= limit * 0.7 ? 'var(--amber)' : 'var(--green)'} />} testId="card-loss" />
        <Card label="Positions →" value={String(positions.length)} sub={`${orders.length} working order(s)`} onClick={() => go('positions')} testId="card-positions" />
        <Card label="Spreads →" value={String(spreads.length)} sub={spreads.length ? `${money(spreadPnl.toFixed(2), { sign: true })} open P&L` : 'none open'} onClick={() => go('spreads')} testId="card-spreads" />
        <Card label={`Plan ${plan?.plan ?? ''} · week ${plan?.week ?? ''} →`} value={plan ? money(plan.book) : '—'} sub={row ? <span>this week {money(weekActual.toFixed(2), { sign: true })} vs plan {money(String(row.profit))} {weekActual >= row.profit ? '✓' : ''}</span> : undefined} onClick={() => go('portfolio')} testId="card-plan" />
      </div>

      <div className="grid" style={{ gridTemplateColumns: 'minmax(0,1.7fr) minmax(0,1fr)' }}>
        <SectionCard title="Live event feed" testId="event-feed" right={<span className="row">
          <div className="seg" role="group" aria-label="Event filter">{(Object.keys(FILTERS) as FilterKey[]).map((f) => <button key={f} type="button" aria-pressed={filter === f} onClick={() => setFilter(f)}>{f}</button>)}</div>
          <Btn size="sm" onClick={() => setPaused((p) => (p ? null : events ?? []))} testId="feed-pause">{paused ? '▶ resume' : '⏸ pause'}</Btn></span>}>
          <div className="scroll" style={{ maxHeight: 360 }}>
            {!feed.length ? <div className="empty">No events for this filter</div> : (
              <table className="tbl"><tbody>{feed.map((e) => (
                <tr key={e.seq} className={e.trade ? 'clickable' : undefined} onClick={() => { if (e.trade) set({ timelineTrade: e.trade }) }}>
                  <td className="dim">{etTime(e.ts)}</td><td><span className="badge cyan">{label(e.type)}</span></td><td style={{ whiteSpace: 'normal', fontFamily: 'var(--font-ui)' }}>{e.text}</td>
                </tr>))}</tbody></table>
            )}
          </div>
        </SectionCard>
        <div className="col">
          <SectionCard title="Last closed trades" testId="last-closed" right={<Btn size="sm" onClick={() => go('logs')}>all →</Btn>}>
            {!lastClosed.length ? <div className="empty">No trades closed today</div> : (
              <table className="tbl"><tbody>{lastClosed.map((r) => (
                <tr key={r.receiptId} className="clickable" onClick={() => set({ timelineTrade: r.tradeId })}>
                  <td className="dim">{etTime(r.lastExitTs, false)}</td><td className="gold">{r.contract}</td>
                  <td className="r" style={{ color: signColor(r.net), fontWeight: 700 }}>{money(r.net, { sign: true })}</td>
                  <td className="dim">{exitShort(r.exitReason)}</td>
                  <td>{r.direction === 'SPREAD' ? <span className="badge purple">spread</span> : r.book === 'DRY' ? <span className="badge amber">🧪</span> : null}<StatusBadge tone={r.status === 'FINAL' ? 'green' : r.status === 'REVISED' ? 'purple' : 'amber'}>{r.status}</StatusBadge></td>
                </tr>))}</tbody></table>
            )}
          </SectionCard>
          <SectionCard title="Needs attention" testId="attention" right={<Btn size="sm" onClick={() => set({ inboxOpen: true })}>inbox →</Btn>}>
            {!attention.length ? <div className="empty">Nothing needs attention</div> : attention.map((a) => (
              <div key={a.alertId} className="row" style={{ padding: '4px 0', borderBottom: '1px solid rgba(30,41,59,0.6)' }}>
                <StatusBadge tone={a.severity === 'CRITICAL' ? 'red' : 'amber'}>{a.severity === 'CRITICAL' ? '⚠ CRITICAL' : 'WARNING'}</StatusBadge>
                <span className="grow" style={{ fontSize: 11 }}>{a.text}</span><span className="dim mono">{etTime(a.ts, false)}</span>
                <Btn size="sm" onClick={() => run('alert_ack', { alert_id: a.alertId })}>Ack</Btn>
              </div>
            ))}
          </SectionCard>
          <div className="row" style={{ justifyContent: 'flex-end' }}><Btn tone="blue" onClick={() => set({ diagnosticsOpen: true })} testId="open-diagnostics">Diagnostics ▸</Btn></div>
        </div>
      </div>
      {kill && <ConfirmBox title={mode?.killSwitch ? 'Release kill switch' : 'Engage kill switch'} okText={mode?.killSwitch ? 'Release' : 'Engage — EXIT ONLY'} onCancel={() => setKill(false)}
        onOk={async () => { await run('set_kill_switch', { engaged: !mode?.killSwitch }, mode?.killSwitch ? 'Kill switch released' : 'Kill switch engaged — EXIT ONLY'); setKill(false) }}
        text={mode?.killSwitch ? 'New entries are allowed again.' : 'Cancels working entry orders and blocks every new entry. Protective sells and exits keep running.'} />}
    </div>
  )
}

function Ready({ ok, warn, text, onClick }: { ok: boolean; warn?: boolean; text: string; onClick?: () => void }) {
  const tone = ok ? 'live' : warn ? 'warn' : 'offline'
  return <button type="button" className={`chip ${tone}`} style={{ cursor: 'pointer' }} onClick={onClick}>{ok ? '✓' : warn ? '◔' : '✗'} {text}</button>
}

function Card({ label: l, value, sub, color, accent, onClick, testId }: { label: string; value: string; sub?: React.ReactNode; color?: string; accent?: boolean; onClick?: () => void; testId?: string }) {
  const body = <><div className="hero-label">{l}</div><div className="hero-value" style={{ color, fontSize: 18 }}>{value}</div>{sub !== undefined && <div className="hero-sub" style={{ marginTop: 4 }}>{sub}</div>}</>
  return onClick
    ? <button type="button" className={`hero ${accent ? 'accent' : ''}`} style={{ textAlign: 'left', cursor: 'pointer', color: 'inherit' }} onClick={onClick} data-testid={testId}>{body}</button>
    : <div className={`hero ${accent ? 'accent' : ''}`} data-testid={testId}>{body}</div>
}

function label(type: string) {
  return ({ ExecutionConfirmed: 'FILL', DecisionRecorded: 'SIGNAL', OrderCreated: 'ORDER', OrderStateChanged: 'ORDER', ProtectionChanged: 'PROTECT', ShieldStateChanged: 'SHIELD', StopLadder: 'EXIT', ReceiptIssued: 'RECEIPT', WealthPosted: 'WEALTH', ModeChanged: 'MODE', TradeStateChanged: 'TRADE', TradePlanned: 'PLAN', PolicyChanged: 'POLICY', LedgerEntryPosted: 'LEDGER', CommissionReported: 'FEES', FeedQualityChanged: 'FEED', VenueStateChanged: 'BROKER', BrokerPositionQueried: 'BROKER' } as Record<string, string>)[type] ?? type
}
export function exitShort(r: string) {
  return /TARGET|PROTECT|FILL_PROTECTION/.test(r) ? 'target' : /HARD_STOP/.test(r) ? 'hard stop' : /TIME_STOP/.test(r) ? 'time stop' : /MAX_HOLD/.test(r) ? 'max hold' : /SOFT/.test(r) ? 'soft stop' : /OWNER|MANUAL|FLATTEN/.test(r) ? 'manual' : /EOD/.test(r) ? 'EOD' : r ? r.toLowerCase().replace(/_/g, ' ') : '—'
}
