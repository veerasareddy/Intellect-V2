// Dashboard (docs/ui/wireframes/dashboard.md, REQ-UI-011 … REQ-UI-014)
// "Is it safe, and how is today going?" in 5 seconds. Every card links to its owning page.
import { useMemo, useState } from 'react'
import { useTopic } from '../../client'
import { VENUE_LABEL } from '../../contract/instrument'
import type { AlertView, ConfigSectionView, HealthView, ReceiptView, VenueView, WealthPlanView } from '../../contract/live'
import { ConfirmBox, PageHeader, run, useMode, useSystem } from '../../app/Shell'
import { useUi } from '../../app/store'
import { Activity, ArrowRight, CircleDollarSign, Cpu, Crosshair, Gauge, History, Landmark, ListChecks, LogOut, OctagonX, Pause, Play, Radio, ReceiptText, Shield, Split, Target, ToggleRight, TriangleAlert, UserCog } from 'lucide-react'
import { Btn, etTime, money, Pnl, Ring, SectionCard, signColor, Sparkline } from '../../dna/components'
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
  const attention = (alerts ?? []).filter((a) => !a.acked && a.severity !== 'INFO').slice(0, 4)

  const curve = useMemo(() => { let c = 0; return [0, ...[...real].sort((x, y) => x.lastExitTs - y.lastExitTs).map((r) => (c += Number(r.net)))] }, [real])
  const history = health ? health.chain.vogReady / health.chain.total : 0
  return (
    <div className="page" data-testid="dashboard-page">
      <PageHeader title="Dashboard" subtitle={sys ? `Session ${new Date(sys.now).toLocaleDateString('en-US', { timeZone: 'America/New_York', weekday: 'long', month: 'short', day: 'numeric' })}` : undefined}>
        <span className="grow" />
        <Btn tone={mode?.killSwitch ? 'green' : 'red'} onClick={() => setKill(true)} testId="kill-switch"><OctagonX size={15} />{mode?.killSwitch ? 'Release kill switch' : 'Kill switch'}</Btn>
      </PageHeader>

      <section className="card" data-testid="readiness" aria-label="Readiness" style={{ padding: 14 }}>
        <div className="tiles">
          <Tile icon={<Cpu size={17} />} tone={sys?.platform === 'READY' ? 'ok' : 'warn'} label="Engine" value={sys?.platform ?? '…'} onClick={() => set({ diagnosticsOpen: true })} />
          {(venues ?? []).filter((v) => v.state !== 'NOT_LINKED').map((v) => <Tile key={v.venue} icon={<Landmark size={17} />} tone={v.state === 'READY' ? 'ok' : 'bad'} label={VENUE_LABEL[v.venue]} value={`${v.state === 'READY' ? 'Ready' : v.state.toLowerCase()} · ${v.roles.join('+').toLowerCase()}`} onClick={() => set({ diagnosticsOpen: true })} />)}
          <Tile icon={<Radio size={17} />} tone={stale.length === 0 ? 'ok' : stale.length < feeds.length ? 'warn' : 'bad'} label="Feeds" value={`${feeds.length - stale.length}/${feeds.length} live`} onClick={() => set({ diagnosticsOpen: true })} />
          {health && <Tile icon={<History size={17} />} tone={history >= 0.8 ? 'ok' : 'warn'} label="Option history" value={`${health.chain.vogReady}/${health.chain.total} ready`} onClick={() => go('tracking')} />}
          <Tile icon={<OctagonX size={17} />} tone={mode?.killSwitch ? 'bad' : 'ok'} label="Kill switch" value={mode?.killSwitch ? 'ON · exit only' : 'Off'} />
        </div>
        {blocked && <div className="row" style={{ marginTop: 12, padding: '9px 12px', borderRadius: 10, background: 'var(--amber-soft)', color: 'var(--amber)', fontWeight: 600 }} data-testid="blocked-line"><TriangleAlert size={15} />Automated entries blocked for {blocked.scope}: {blocked.why}. Exits and protection continue.</div>}
      </section>

      <div className="grid" style={{ gridTemplateColumns: '1.35fr repeat(4, minmax(0,1fr))', margin: '14px 0' }}>
        <div className="hero accent tone-green" data-testid="card-net">
          <div className="row" style={{ alignItems: 'flex-start' }}>
            <div className="grow"><div className="hero-label">Today net P&amp;L</div><div className="hero-value" style={{ color: signColor(net), fontSize: 30 }}>{money(net.toFixed(2), { sign: true })}</div></div>
            <Sparkline data={curve} width={130} height={50} color="var(--green)" />
          </div>
          <div className="row" style={{ marginTop: 6, gap: 14, whiteSpace: 'nowrap', flexWrap: 'wrap' }}>
            <span className="hero-sub" style={{ margin: 0 }}>Realized <b style={{ color: signColor(realized) }}>{money(realized.toFixed(2), { sign: true })}</b></span>
            <span className="hero-sub" style={{ margin: 0 }}>Open <b style={{ color: signColor(open) }}>{money(open.toFixed(2), { sign: true })}</b></span>
            <span className="hero-sub" style={{ margin: 0 }}>{real.length} closed · {real.length ? Math.round((wins / real.length) * 100) : 0}% win</span>
          </div>
        </div>
        <Card tone={lossUsed >= limit * 0.7 ? 'red' : 'cyan'} side={<Ring value={lossUsed / limit} size={52} color={lossUsed >= limit ? 'var(--red)' : lossUsed >= limit * 0.7 ? 'var(--amber)' : 'var(--cyan)'} text={`${Math.round((lossUsed / limit) * 100)}%`} />} icon={<Gauge size={14} />} label="Daily loss used" value={money(lossUsed.toFixed(2))} sub={`of ${money(limit.toFixed(2))} daily limit`} testId="card-loss" />
        <Card tone="blue" icon={<ListChecks size={14} />} label="Positions" value={String(positions.length)} sub={`${orders.length} working order${orders.length === 1 ? '' : 's'}`} onClick={() => go('positions')} testId="card-positions" />
        <Card tone="purple" icon={<Split size={14} />} label="Spreads" value={String(spreads.length)} sub={spreads.length ? <span>open P&amp;L <b style={{ color: signColor(spreadPnl) }}>{money(spreadPnl.toFixed(2), { sign: true })}</b></span> : 'none open'} onClick={() => go('spreads')} testId="card-spreads" />
        <Card tone="gold" icon={<Target size={14} />} label={`${plan?.plan ?? 'Plan'} · week ${plan?.week ?? ''}`} value={money(weekActual.toFixed(2), { sign: true })} color={signColor(weekActual)} side={row ? <Ring value={weekActual / row.profit} size={52} color="var(--gold)" text={`${Math.round((weekActual / row.profit) * 100)}%`} /> : undefined} sub={row ? `of ${money(String(row.profit))} weekly target` : undefined} onClick={() => go('portfolio')} testId="card-plan" />
      </div>

      <div className="grid" style={{ gridTemplateColumns: 'minmax(0,1.55fr) minmax(0,1fr)', alignItems: 'start' }}>
        <SectionCard title="Live events" icon={<Activity size={14} />} testId="event-feed" right={<span className="row">
          <div className="seg" role="group" aria-label="Event filter">{(Object.keys(FILTERS) as FilterKey[]).map((f) => <button key={f} type="button" aria-pressed={filter === f} onClick={() => setFilter(f)}>{f}</button>)}</div>
          <Btn size="sm" onClick={() => setPaused((p) => (p ? null : events ?? []))} testId="feed-pause" title={paused ? 'Resume' : 'Pause'}>{paused ? <Play size={13} /> : <Pause size={13} />}</Btn></span>}>
          <div className="scroll" style={{ maxHeight: 470 }}>
            {!feed.length ? <div className="empty">No events for this filter</div> : feed.map((e) => { const k = kindOf(e.type); return (
              <div key={e.seq} className={`list-row ${e.trade ? 'clickable' : ''}`} onClick={() => { if (e.trade) set({ timelineTrade: e.trade }) }}>
                <span className="time">{etTime(e.ts)}</span>
                <span className={`ico disc ${k.tone}`}>{k.icon}</span>
                <span className="main"><span style={{ fontWeight: 600 }}>{k.label}</span><span className="muted"> · {e.text.replace(new RegExp(`^${k.label}\\s*(→\\s*)?`, 'i'), '')}</span></span>
              </div>) })}
          </div>
        </SectionCard>
        <div className="col" style={{ gap: 14 }}>
          <SectionCard title="Last closed" icon={<ReceiptText size={14} />} testId="last-closed" right={<Btn size="sm" onClick={() => go('logs')}>All trades <ArrowRight size={13} /></Btn>}>
            {!lastClosed.length ? <div className="empty">No trades closed today</div> : lastClosed.map((r) => (
              <div key={r.receiptId} className="list-row clickable" onClick={() => set({ timelineTrade: r.tradeId })}>
                <span className="time">{etTime(r.lastExitTs, false)}</span>
                <span className="main"><span style={{ fontWeight: 600 }}>{r.contract}</span><div className="sub">{exitShort(r.exitReason)} · {r.status.toLowerCase()}{r.direction === 'SPREAD' ? ' · spread' : ''}{r.book === 'DRY' ? ' · 🧪 dry' : ''}</div></span>
                <Pnl value={r.net} />
              </div>
            ))}
          </SectionCard>
          <SectionCard title="Needs attention" icon={<TriangleAlert size={14} />} testId="attention" right={<Btn size="sm" onClick={() => set({ inboxOpen: true })}>Inbox <ArrowRight size={13} /></Btn>}>
            {!attention.length ? <div className="empty">Nothing needs attention</div> : attention.map((a) => (
              <div key={a.alertId} className="list-row">
                <span className="sev" style={{ background: a.severity === 'CRITICAL' ? 'var(--red)' : 'var(--amber)' }} />
                <span className="main" style={{ whiteSpace: 'normal' }}><span style={{ fontWeight: 600 }}>{a.text}</span><div className="sub">{a.severity.toLowerCase()} · {etTime(a.ts, false)} ET</div></span>
                <Btn size="sm" onClick={() => run('alert_ack', { alert_id: a.alertId })}>Ack</Btn>
              </div>
            ))}
          </SectionCard>
          <Btn onClick={() => set({ diagnosticsOpen: true })} testId="open-diagnostics"><Activity size={14} /> Diagnostics</Btn>
        </div>
      </div>
      {kill && <ConfirmBox title={mode?.killSwitch ? 'Release kill switch' : 'Engage kill switch'} okText={mode?.killSwitch ? 'Release' : 'Engage — exit only'} onCancel={() => setKill(false)}
        onOk={async () => { await run('set_kill_switch', { engaged: !mode?.killSwitch }, mode?.killSwitch ? 'Kill switch released' : 'Kill switch engaged — EXIT ONLY'); setKill(false) }}
        text={mode?.killSwitch ? 'New entries are allowed again.' : 'Cancels working entry orders and blocks every new entry. Protective sells and exits keep running.'} />}
    </div>
  )
}

function Tile({ icon, tone, label: l, value, onClick }: { icon: React.ReactNode; tone: 'ok' | 'warn' | 'bad'; label: string; value: string; onClick?: () => void }) {
  const body = <><span className={`disc ${tone}`}>{icon}</span><span style={{ minWidth: 0 }}><div className="t-label">{l}</div><div className="t-value" style={{ color: tone === 'ok' ? 'var(--text)' : tone === 'warn' ? 'var(--amber)' : 'var(--red)' }}>{value}</div></span></>
  return onClick ? <button type="button" className="tile" onClick={onClick}>{body}</button> : <div className="tile">{body}</div>
}

function kindOf(type: string): { label: string; tone: string; icon: React.ReactNode } {
  const k = label(type)
  const icon = { FILL: <CircleDollarSign size={15} />, SIGNAL: <Crosshair size={15} />, PROTECT: <Shield size={15} />, SHIELD: <Shield size={15} />, EXIT: <LogOut size={15} />, RECEIPT: <ReceiptText size={15} />, WEALTH: <Target size={15} />, MODE: <ToggleRight size={15} />, TRADE: <Activity size={15} />, POLICY: <UserCog size={15} />, FEED: <Radio size={15} />, BROKER: <Landmark size={15} /> }[k] ?? <Activity size={15} />
  const tone = ({ FILL: 'ok', SIGNAL: 'cyan', PROTECT: 'gold', SHIELD: 'gold', EXIT: 'bad', RECEIPT: 'purple', WEALTH: 'gold', FEED: 'warn', BROKER: 'warn' } as Record<string, string>)[k] ?? 'cyan'
  return { label: k.charAt(0) + k.slice(1).toLowerCase(), tone, icon }
}

function Card({ label: l, value, sub, color, onClick, testId, icon, tone = 'gold', side }: { label: string; value: string; sub?: React.ReactNode; color?: string; onClick?: () => void; testId?: string; icon?: React.ReactNode; tone?: string; side?: React.ReactNode }) {
  const body = <><div className="hero-label" style={{ color: `var(--accent)` }}>{icon}{l}{onClick && <ArrowRight size={12} style={{ marginLeft: 'auto', opacity: 0.6 }} />}</div>
    <div className="row" style={{ alignItems: 'center', marginTop: 4 }}><div className="hero-value grow" style={{ color, marginTop: 0, fontSize: side ? 22 : undefined, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{value}</div>{side}</div>
    {sub !== undefined && <div className="hero-sub" style={{ marginTop: 8 }}>{sub}</div>}</>
  return onClick
    ? <button type="button" className={`hero tone-${tone}`} style={{ textAlign: 'left', cursor: 'pointer', color: 'inherit', font: 'inherit' }} onClick={onClick} data-testid={testId}>{body}</button>
    : <div className={`hero tone-${tone}`} data-testid={testId}>{body}</div>
}

function label(type: string) {
  return ({ ExecutionConfirmed: 'FILL', DecisionRecorded: 'SIGNAL', OrderCreated: 'ORDER', OrderStateChanged: 'ORDER', ProtectionChanged: 'PROTECT', ShieldStateChanged: 'SHIELD', StopLadder: 'EXIT', ReceiptIssued: 'RECEIPT', WealthPosted: 'WEALTH', ModeChanged: 'MODE', TradeStateChanged: 'TRADE', TradePlanned: 'PLAN', PolicyChanged: 'POLICY', LedgerEntryPosted: 'LEDGER', CommissionReported: 'FEES', FeedQualityChanged: 'FEED', VenueStateChanged: 'BROKER', BrokerPositionQueried: 'BROKER' } as Record<string, string>)[type] ?? type
}
export function exitShort(r: string) {
  return /TARGET|PROTECT|FILL_PROTECTION/.test(r) ? 'target' : /HARD_STOP/.test(r) ? 'hard stop' : /TIME_STOP/.test(r) ? 'time stop' : /MAX_HOLD/.test(r) ? 'max hold' : /SOFT/.test(r) ? 'soft stop' : /OWNER|MANUAL|FLATTEN/.test(r) ? 'manual' : /EOD/.test(r) ? 'EOD' : r ? r.toLowerCase().replace(/_/g, ' ') : '—'
}
