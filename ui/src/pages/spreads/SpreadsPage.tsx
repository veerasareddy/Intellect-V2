// Spread Manager (docs/ui/wireframes/spreads.md, REQ-UI-027 … REQ-UI-031, REQ-SPR-008 … REQ-SPR-011).
// Everything multi-leg lives here and nowhere else. Spreads follow their lane's wealth plan.
import { useEffect, useMemo, useState } from 'react'
import { useTopic } from '../../client'
import { VENUE_LABEL, type VenueId } from '../../contract/instrument'
import type { ChainRow, ChainView, ConfigSectionView, OptionsIntelView, OptQuote, ReceiptView, SpreadView, VenueView, WealthPlanView } from '../../contract/live'
import { fmtPx } from '../../contract/money'
import { roundToTick } from '../../contract/tick'
import { PageHeader, run } from '../../app/Shell'
import { useUi } from '../../app/store'
import { Btn, Chip, etTime, hms, money, pct, SectionCard, Seg, signColor, StatusBadge } from '../../dna/components'
import { instrument, TRADEABLE } from '../../mock/fixtures/instruments'
import { exitShort } from '../dashboard/DashboardPage'
import { latestReceipts, SpreadsTable, useSpreads } from '../shared'

type Tab = 'ticket' | 'open' | 'tracking' | 'logs'
type Right = 'C' | 'P'
type Kind = 'PUT_CREDIT' | 'CALL_CREDIT' | 'IRON_CONDOR' | 'CALL_DEBIT' | 'PUT_DEBIT' | 'STRADDLE' | 'STRANGLE'
const KINDS: { k: Kind; label: string; structure: string; cfg: string }[] = [
  { k: 'PUT_CREDIT', label: 'Put credit', structure: 'CREDIT_SPREAD', cfg: 'credit_spread' },
  { k: 'CALL_CREDIT', label: 'Call credit', structure: 'CREDIT_SPREAD', cfg: 'credit_spread' },
  { k: 'IRON_CONDOR', label: 'Iron condor', structure: 'IRON_CONDOR', cfg: 'iron_condor' },
  { k: 'CALL_DEBIT', label: 'Call debit', structure: 'DEBIT_SPREAD', cfg: 'debit_spread' },
  { k: 'PUT_DEBIT', label: 'Put debit', structure: 'DEBIT_SPREAD', cfg: 'debit_spread' },
  { k: 'STRADDLE', label: 'Straddle', structure: 'STRADDLE', cfg: 'straddle' },
  { k: 'STRANGLE', label: 'Strangle', structure: 'STRANGLE', cfg: 'strangle' },
]
const side = (row: ChainRow, r: Right): OptQuote => (r === 'C' ? row.call : row.put)
const nearestDelta = (rows: ChainRow[], r: Right, d: number) => [...rows].sort((a, b) => Math.abs(Math.abs(side(a, r).delta) - d) - Math.abs(Math.abs(side(b, r).delta) - d))[0]

export default function SpreadsPage() {
  const [tab, setTab] = useState<Tab>('ticket')
  const spreads = useSpreads() ?? []
  const closed = latestReceipts(useTopic<ReceiptView[]>('spread_receipts') ?? [])
  const wealth = useTopic<WealthPlanView[]>('wealth')
  const pnl = spreads.reduce((s, x) => s + Number(x.pnl), 0)
  const active = wealth?.find((w) => w.active)
  return (
    <div className="page" data-testid="spreads-page">
      <PageHeader title="Spread Manager">
        <Chip tone={spreads.length ? 'gold' : 'neutral'}>{spreads.length} open{spreads.length ? ` · ${money(pnl.toFixed(2), { sign: true })}` : ''}</Chip>
        <Chip>{closed.length} closed today</Chip>
        {active && <Chip tone="cyan">active plan {active.plan}</Chip>}
        <span className="grow" />
        <Seg label="Spread Manager view" value={tab} onChange={setTab} testId="spread-tabs"
          options={[{ v: 'ticket', label: 'Ticket' }, { v: 'open', label: `Open ${spreads.length}` }, { v: 'tracking', label: 'Tracking' }, { v: 'logs', label: `Logs ${closed.length}` }]} />
      </PageHeader>
      {tab === 'ticket' && <Ticket onSent={() => setTab('open')} />}
      {tab === 'open' && <OpenTab spreads={spreads} />}
      {tab === 'tracking' && <TrackingTab closed={closed} />}
      {tab === 'logs' && <LogsTab closed={closed} />}
    </div>
  )
}

function Ticket({ onSent }: { onSent: () => void }) {
  const cfg = useTopic<ConfigSectionView[]>('config')
  const venues = useTopic<VenueView[]>('venues')
  const wealth = useTopic<WealthPlanView[]>('wealth')
  const sp = cfg?.find((c) => c.sectionKey === 'spreads')?.values ?? {}
  const wm = cfg?.find((c) => c.sectionKey === 'wealth_models')?.values ?? {}
  const [sym, setSym] = useState('SPX')
  const chain = useTopic<ChainView | null>(`chain:${sym}`)
  const [kind, setKind] = useState<Kind>('PUT_CREDIT')
  const [delta, setDelta] = useState(0.15)
  const [width, setWidth] = useState(5)
  const [adj, setAdj] = useState(0)
  const [qtyMode, setQtyMode] = useState<'PLAN' | 'MAN'>('PLAN')
  const [manQty, setManQty] = useState(1)
  const [plan, setPlan] = useState<string | null>(null)
  const [broker, setBroker] = useState<VenueId>('ibkr')
  const [armed, setArmed] = useState<number | null>(null)
  const [now, setNow] = useState(Date.now())
  useEffect(() => { if (!armed) return; const t = setInterval(() => { setNow(Date.now()); if (Date.now() > armed) setArmed(null) }, 250); return () => clearInterval(t) }, [armed])
  useEffect(() => { setArmed(null) }, [sym, kind, delta, width, adj, qtyMode, manQty, plan, broker])

  const inst = instrument(sym)
  const rows = chain?.rows ?? []
  const enabled = (k: (typeof KINDS)[number]) => Boolean(sp[`spread.structure.${k.cfg}.enabled`])
  const planView = wealth?.find((w) => w.plan === (plan ?? wealth.find((x) => x.active)?.plan))
  const venue = venues?.find((v) => v.venue === broker)
  if (!rows.length || !chain) return <SectionCard title="Ticket"><div className="empty">Chain warming for {sym}</div></SectionCard>

  const at = (k: number) => rows.find((x) => Number(x.strike) === k) ?? [...rows].sort((a, b) => Math.abs(Number(a.strike) - k) - Math.abs(Number(b.strike) - k))[0]!
  const vert = (r: Right, credit: boolean) => {
    const near = nearestDelta(rows, r, credit ? delta : Math.max(delta, 0.4))!
    const k = Number(near.strike)
    const far = at(credit ? (r === 'P' ? k - width : k + width) : (r === 'C' ? k + width : k - width))
    return credit ? [{ row: near, r, s: 'SELL' as const }, { row: far, r, s: 'BUY' as const }] : [{ row: near, r, s: 'BUY' as const }, { row: far, r, s: 'SELL' as const }]
  }
  const atm = rows.find((x) => x.strike === chain.atmStrike) ?? rows[Math.floor(rows.length / 2)]!
  const legs = kind === 'PUT_CREDIT' ? vert('P', true) : kind === 'CALL_CREDIT' ? vert('C', true) : kind === 'IRON_CONDOR' ? [...vert('P', true), ...vert('C', true)]
    : kind === 'CALL_DEBIT' ? vert('C', false) : kind === 'PUT_DEBIT' ? vert('P', false)
    : kind === 'STRADDLE' ? [{ row: atm, r: 'C' as Right, s: 'BUY' as const }, { row: atm, r: 'P' as Right, s: 'BUY' as const }]
    : [{ row: nearestDelta(rows, 'C', delta)!, r: 'C' as Right, s: 'BUY' as const }, { row: nearestDelta(rows, 'P', delta)!, r: 'P' as Right, s: 'BUY' as const }]
  const credit = kind === 'PUT_CREDIT' || kind === 'CALL_CREDIT' || kind === 'IRON_CONDOR'
  const vertical = kind !== 'STRADDLE' && kind !== 'STRANGLE'
  const mid = Math.abs(legs.reduce((s, l) => s + (l.s === 'SELL' ? 1 : -1) * Number(side(l.row, l.r).mid), 0))
  const natural = Math.abs(legs.reduce((s, l) => s + (l.s === 'SELL' ? Number(side(l.row, l.r).bid) : -Number(side(l.row, l.r).ask)), 0))
  const net = Math.max(0.05, Number(fmtPx(roundToTick(inst, Math.round((mid + adj) * 1e6), credit ? 'down' : 'up'))))
  const realWidth = vertical ? Math.abs(Number(legs[0]!.row.strike) - Number(legs[1]!.row.strike)) : 0
  const mult = inst.multiplier
  const lossPerUnit = credit ? (realWidth - net) * mult : net * mult
  const profitPerUnit = credit ? net * mult : vertical ? (realWidth - net) * mult : null
  const sizing = Number(planView?.sizing ?? 0) * Number(wm['wealth.allocation_pct'] ?? 1)
  const planQty = lossPerUnit > 0 ? Math.floor(sizing / lossPerUnit) : 0
  const qty = qtyMode === 'PLAN' ? planQty : manQty
  const ks = legs.map((l) => Number(l.row.strike))
  const be = kind === 'PUT_CREDIT' ? [ks[0]! - net] : kind === 'CALL_CREDIT' ? [ks[0]! + net] : kind === 'IRON_CONDOR' ? [ks[0]! - net, ks[2]! + net]
    : kind === 'CALL_DEBIT' ? [ks[0]! + net] : kind === 'PUT_DEBIT' ? [ks[0]! - net] : kind === 'STRADDLE' ? [ks[0]! - net, ks[0]! + net] : [ks[1]! - net, ks[0]! + net]
  const tpPct = Number(sp['spread.take_profit_pct'] ?? 0.5), slPct = Number(sp['spread.stop_loss_pct'] ?? 1)
  const target = credit ? net * (1 - tpPct) : net * (1 + tpPct)
  const k = KINDS.find((x) => x.k === kind)!
  const dupStrike = new Set(legs.map((l) => `${l.row.strike}${l.r}`)).size !== legs.length
  const block = !enabled(k) ? `${k.label} is off in Config → Spreads` : venue?.state !== 'READY' ? `${VENUE_LABEL[broker]} ${venue?.state === 'NOT_LINKED' ? 'not linked' : venue?.state ?? ''}` : !venue?.combo ? `COMBO_UNSUPPORTED on ${VENUE_LABEL[broker]}` : dupStrike ? 'Width too small for the strike grid' : credit && net >= realWidth ? 'Credit must be below the width' : qty < 1 ? 'Plan size is 0 — max loss exceeds sizing capital' : null
  const shortLabel = `${credit ? 'SELL' : 'BUY'} ${k.label.toUpperCase()} ${qty} @ ${net.toFixed(2)} ${credit ? 'CR' : 'DB'}`

  const submit = async () => {
    if (!armed) { setArmed(Date.now() + 5000); return }
    setArmed(null)
    const r = await run('place_spread', { venue: broker, structure: k.structure, qty, net: net.toFixed(2), credit, width: String(vertical ? realWidth : Number(chain.spot)), wealth_plan: planView?.plan, legs: legs.map((l) => ({ contract: side(l.row, l.r).contract, side: l.s, ratio: 1 })) }, `${k.label} combo sent · ${qty} @ ${net.toFixed(2)}`)
    if (r.ok) onSent()
  }

  return (
    <div className="grid" style={{ gridTemplateColumns: 'minmax(0,1.3fr) minmax(0,1fr)', alignItems: 'start' }}>
      <SectionCard title="Build" testId="spread-ticket">
        <div className="row wrap" style={{ marginBottom: 8 }}>
          {KINDS.map((x) => <button key={x.k} type="button" className={`btn ${kind === x.k ? 'gold' : ''}`} aria-pressed={kind === x.k} disabled={!enabled(x)} title={enabled(x) ? x.label : 'Off in Config → Spreads'} onClick={() => { setKind(x.k); setAdj(0) }} data-testid={`structure-${x.k}`}>{x.label}</button>)}
        </div>
        <div className="kv" style={{ gridTemplateColumns: '80px 1fr', gap: '8px 10px', alignItems: 'center', marginBottom: 8 }}>
          <span className="label">Instrument</span>
          <span className="row"><div className="seg" role="group" aria-label="Instrument">{TRADEABLE.map((i) => <button key={i.symbol} type="button" aria-pressed={i.symbol === sym} onClick={() => { setSym(i.symbol); setAdj(0) }}>{i.symbol}</button>)}</div><span className="dim mono">0DTE {chain.expiry.slice(4, 6)}/{chain.expiry.slice(6)} · spot {Number(chain.spot).toFixed(2)}</span></span>
          {kind !== 'STRADDLE' && <><span className="label">{credit ? 'Short Δ' : kind === 'STRANGLE' ? 'Leg Δ' : 'Long Δ'}</span><span className="row">{[0.1, 0.15, 0.2, 0.25, 0.3].map((x) => <button key={x} type="button" className={`btn sm ${x === delta ? 'gold' : ''}`} onClick={() => { setDelta(x); setAdj(0) }}>.{Math.round(x * 100)}</button>)}</span></>}
          {vertical && <><span className="label">Width</span><span className="row">{[5, 10, 15, 20, 25].map((x) => <button key={x} type="button" className={`btn sm ${x === width ? 'gold' : ''}`} onClick={() => { setWidth(x); setAdj(0) }}>{x}</button>)}</span></>}
        </div>
        <table className="tbl" style={{ marginBottom: 8 }} data-testid="spread-legs"><thead><tr><th>Side</th><th>Leg</th><th className="r">Δ</th><th className="r">Bid</th><th className="r">Ask</th></tr></thead>
          <tbody>{legs.map((l, i) => { const q = side(l.row, l.r); return <tr key={i} className={l.s === 'BUY' ? 'buy' : 'sell'}><td className={l.s === 'BUY' ? 'green' : 'red'}>{l.s}</td><td className="gold">{sym} {l.row.strike}{l.r}</td><td className="r dim">{Math.abs(q.delta).toFixed(2)}</td><td className="r">{q.bid}</td><td className="r">{q.ask}</td></tr> })}</tbody></table>
        <div className="grid" style={{ gridTemplateColumns: '1fr auto 1fr auto 1fr', alignItems: 'center' }}>
          <div className="hero" style={{ minWidth: 0, padding: '4px 8px' }}><div className="hero-label">Chain / Mid</div><div className="hero-value" style={{ fontSize: 14 }}>{natural.toFixed(2)} / {mid.toFixed(2)}</div></div>
          <span className="dim">→</span>
          <div className="hero" style={{ minWidth: 0, padding: '4px 8px' }}><div className="hero-label">Net {credit ? 'credit' : 'debit'}</div><div className="row"><Btn size="sm" onClick={() => setAdj((a) => a - 0.05)}>−</Btn><b className="mono gold" style={{ fontSize: 15 }} data-testid="spread-net">{net.toFixed(2)}</b><Btn size="sm" onClick={() => setAdj((a) => a + 0.05)}>+</Btn></div></div>
          <span className="dim">→</span>
          <div className="hero" style={{ minWidth: 0, padding: '4px 8px' }}><div className="hero-label">Target ({(tpPct * 100).toFixed(0)}%)</div><div className="hero-value green" style={{ fontSize: 14 }}>{target.toFixed(2)}</div></div>
        </div>
      </SectionCard>
      <div className="col">
        <SectionCard title="Risk & size" testId="spread-risk">
          <div className="kv">
            <span>Max profit</span><span className="green">{profitPerUnit === null ? 'unlimited' : money((profitPerUnit * qty).toFixed(2))}</span>
            <span>Max loss</span><span className="red">{money((lossPerUnit * qty).toFixed(2))}</span>
            <span>Breakeven at expiry</span><span>{be.map((b) => b.toFixed(2)).join(' · ')}</span>
            <span>Risk per spread</span><span>{money(lossPerUnit.toFixed(2))}</span>
          </div>
          <div className="row" style={{ marginTop: 10 }}>
            <span className="label">Wealth plan</span>
            <select className="input" value={planView?.plan ?? ''} onChange={(e) => setPlan(e.target.value)} aria-label="Wealth plan" data-testid="spread-plan">{(wealth ?? []).map((w) => <option key={w.plan} value={w.plan}>{w.plan}{w.active ? ' (active)' : ''}</option>)}</select>
          </div>
          <div className="row" style={{ marginTop: 8 }}>
            <span className="label">Qty</span>
            <Seg label="Quantity source" value={qtyMode} onChange={setQtyMode} options={[{ v: 'PLAN', label: 'PLAN' }, { v: 'MAN', label: 'MAN' }]} />
            {qtyMode === 'MAN' ? <><Btn size="sm" onClick={() => setManQty((n) => Math.max(1, n - 1))}>−</Btn><b className="mono">{manQty}</b><Btn size="sm" onClick={() => setManQty((n) => n + 1)}>+</Btn></> : <b className="mono" data-testid="plan-qty">{planQty}</b>}
          </div>
          <div className="dim" style={{ marginTop: 4 }} data-testid="plan-sizing-note">{planView ? `${planView.plan} sizing ${money(sizing.toFixed(2))} ÷ risk ${money(lossPerUnit.toFixed(2))} per spread = ${planQty}. P&L posts to ${planView.plan} when the spread closes.` : ''}</div>
          <div className="row" style={{ marginTop: 10 }}>
            <span className="label">Broker</span>
            <select className="input" value={broker} onChange={(e) => setBroker(e.target.value as VenueId)} aria-label="Spread broker">{(venues ?? []).map((v) => <option key={v.venue} value={v.venue} disabled={v.state === 'NOT_LINKED'}>{VENUE_LABEL[v.venue]}{v.state === 'NOT_LINKED' ? ' · not linked' : v.combo ? ' · native combo ✓' : ' · no combo'}</option>)}</select>
          </div>
          <div className="dim" style={{ marginTop: 8 }}>Exits: TP {(tpPct * 100).toFixed(0)}% · SL {(slPct * 100).toFixed(0)}% · EOD {String(sp['spread.eod_close_et'] ?? '15:50')} · gamma {String(sp['spread.gamma_shield_minutes'] ?? 30)} min · breach warn {String(sp['spread.breach_warn_strikes'] ?? 3)} strikes</div>
        </SectionCard>
        <button type="button" className={`btn ${armed ? 'gold' : credit ? 'red' : 'green'} lg`} style={{ width: '100%', justifyContent: 'center', fontSize: 14, padding: '12px' }} disabled={Boolean(block)} onClick={() => void submit()} data-testid="spread-submit">
          {block ? `⛔ ${block}` : armed ? `CONFIRM ${shortLabel} · ${Math.max(0, Math.ceil((armed - now) / 1000))}s` : shortLabel}
        </button>
        <div className={armed ? 'amber' : 'dim'}>{armed ? `One native combo · max loss ${money((lossPerUnit * qty).toFixed(2))} · ${VENUE_LABEL[broker]}. Manual spreads reach the broker even with Dry Run on. Press again to send.` : 'Press once to review, again to send. Intellect never legs in or out.'}</div>
      </div>
    </div>
  )
}

function OpenTab({ spreads }: { spreads: SpreadView[] }) {
  const syms = [...new Set(spreads.map((s) => s.legs[0]!.contract.split(':')[0]!))]
  const intel = useTopic<OptionsIntelView | null>(syms[0] ? `intel:${syms[0]}` : null)
  const chain = useTopic<ChainView | null>(syms[0] ? `chain:${syms[0]}` : null)
  const distance = (s: SpreadView) => {
    if (!chain) return '—'
    const spot = Number(chain.spot)
    const shorts = s.legs.filter((l) => l.side === 'SELL').map((l) => Number(l.contract.split(':')[2]))
    if (!shorts.length) return '—'
    const dist = Math.min(...shorts.map((k) => Math.abs(spot - k)))
    return `${dist.toFixed(0)} pts${intel?.expectedMove ? ` · ${(dist / intel.expectedMove).toFixed(1)} EM` : ''}`
  }
  return (
    <SectionCard title="Open spreads" testId="spreads-open">
      <SpreadsTable spreads={spreads} extra={{ head: 'Short ↔ spot', cell: distance }} />
      <div className="dim" style={{ marginTop: 6 }}>Spreads close only as one combo. A close price outside 0…width is refused (INVALID_SPREAD_CLOSE_PRICE) and the spread stays open.</div>
    </SectionCard>
  )
}

function TrackingTab({ closed }: { closed: ReceiptView[] }) {
  const cfg = useTopic<ConfigSectionView[]>('config')
  const sp = cfg?.find((c) => c.sectionKey === 'spreads')?.values ?? {}
  const go = useUi((s) => s.setPage), set = useUi((s) => s.set)
  const by = useMemo(() => {
    const m = new Map<string, ReceiptView[]>()
    for (const r of closed) { const k = r.contract.split(' ').slice(0, 2).join(' '); m.set(k, [...(m.get(k) ?? []), r]) }
    return [...m.entries()]
  }, [closed])
  return (
    <div className="grid" style={{ gridTemplateColumns: 'minmax(0,1fr) minmax(0,1.4fr)', alignItems: 'start' }}>
      <SectionCard title="Spread lanes" testId="spread-lanes">
        <table className="tbl"><thead><tr><th>Lane</th><th>State</th><th>Wealth plan</th><th>Rule</th></tr></thead>
          <tbody>
            <tr><td className="gold">auto spread lane</td><td><StatusBadge tone={sp['spread.auto_lane.enabled'] ? 'green' : 'dim'}>{sp['spread.auto_lane.enabled'] ? 'ON' : 'OFF'}</StatusBadge></td><td>{String(sp['spread.auto_lane.wealth_plan'] ?? '—')}</td><td className="dim">pauses when VIX &gt; {String(sp['spread.auto_lane.vix_pause_above'] ?? 35)}</td></tr>
            <tr><td className="gold">manual_spread</td><td><StatusBadge tone="green">owner</StatusBadge></td><td>chosen in ticket</td><td className="dim">quantity entered or from plan</td></tr>
          </tbody></table>
        <div className="row" style={{ marginTop: 8 }}><Btn size="sm" onClick={() => { set({ configSection: 'spreads' }); go('config') }}>Edit in Config → Spreads</Btn></div>
        <div className="empty" style={{ textAlign: 'left' }}>{sp['spread.auto_lane.enabled'] ? 'No spread-lane signals yet today.' : 'The automated spread lane is off, so there are no spread signals or decisions to show.'}</div>
      </SectionCard>
      <SectionCard title="Spread statistics (actionable)" testId="spread-stats">
        {!closed.length ? <div className="empty">No closed spreads in range</div> : (
          <table className="tbl"><thead><tr><th>Structure</th><th className="r">Trades</th><th className="r">Win %</th><th className="r">Avg credit kept</th><th className="r">Net</th><th>Exit mix</th><th>Decision it informs</th></tr></thead>
            <tbody>{by.map(([k, rs]) => {
              const wins = rs.filter((r) => Number(r.net) > 0).length
              const kept = rs.map((r) => (Number(r.entryVwap) ? (Number(r.entryVwap) - Number(r.exitVwap)) / Number(r.entryVwap) : 0))
              const mix = [...new Set(rs.map((r) => exitShort(r.exitReason)))].map((e) => `${e} ${rs.filter((r) => exitShort(r.exitReason) === e).length}`).join(' · ')
              return <tr key={k}><td className="gold">{k}</td><td className="r">{rs.length}</td><td className="r">{((wins / rs.length) * 100).toFixed(0)}%</td><td className="r">{pct((kept.reduce((s, x) => s + x, 0) / kept.length) * 100, 0, false)}</td><td className="r" style={{ color: signColor(rs.reduce((s, r) => s + Number(r.net), 0)) }}>{money(rs.reduce((s, r) => s + Number(r.net), 0).toFixed(2), { sign: true })}</td><td className="dim">{mix}</td><td className="dim">{rs.length < 10 ? 'small sample — keep collecting' : 'tune width, delta and exits'}</td></tr>
            })}</tbody></table>
        )}
      </SectionCard>
    </div>
  )
}

function LogsTab({ closed }: { closed: ReceiptView[] }) {
  const set = useUi((s) => s.set)
  return (
    <SectionCard title="Closed spreads" testId="spread-logs">
      {!closed.length ? <div className="empty">No closed spreads yet</div> : (
        <table className="tbl"><thead><tr><th>Closed</th><th>Trade#</th><th>Structure</th><th className="r">Qty</th><th className="r">Net entry</th><th className="r">Net exit</th><th className="r">Gross</th><th className="r">Fees</th><th className="r">Net P&L</th><th className="r">Held</th><th>Exit</th><th>Plan</th><th>Brk</th><th>Status</th></tr></thead>
          <tbody>{closed.map((r) => (
            <tr key={r.receiptId} className="clickable" tabIndex={0} onClick={() => set({ timelineTrade: r.tradeId })} onKeyDown={(e) => { if (e.key === 'Enter') set({ timelineTrade: r.tradeId }) }} data-testid={`spread-log-${r.tradeRef}`}>
              <td>{etTime(r.lastExitTs)}</td><td className="gold">{r.tradeRef}</td><td>{r.contract}</td><td className="r">{r.qty}</td><td className="r">{r.entryVwap}</td><td className="r">{r.exitVwap}</td>
              <td className="r" style={{ color: signColor(r.gross) }}>{money(r.gross, { sign: true })}</td><td className="r dim">{money(r.fees)}</td>
              <td className="r" style={{ color: signColor(r.net), fontWeight: 700 }}>{money(r.net, { sign: true })}</td><td className="r">{hms(r.holdS)}</td><td className="dim">{exitShort(r.exitReason)}</td><td>{r.wealthPlan}</td><td className="dim">{VENUE_LABEL[r.venue]}</td>
              <td><StatusBadge tone={r.status === 'FINAL' ? 'green' : r.status === 'REVISED' ? 'purple' : 'amber'}>{r.status}</StatusBadge>{r.book === 'DRY' && <span className="badge amber">🧪</span>}</td>
            </tr>))}</tbody></table>
      )}
    </SectionCard>
  )
}
