// Manual · Scalper Grade (docs/ui/wireframes/manual.md, REQ-UI-015 … REQ-UI-025).
// Single-leg only. Two presses from page open to order sent; live preflight; inline confirm.
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { getClient, useTopic } from '../../client'
import { VENUE_LABEL, type VenueId } from '../../contract/instrument'
import type { BarsView, ChainRow, ChainView, ConfigSectionView, OptQuote, QuoteView, VenueView } from '../../contract/live'
import { fmtPx, parsePx, pctOf } from '../../contract/money'
import { roundToTick, tickFor } from '../../contract/tick'
import { ConfirmBox, PageHeader, run, useMode, useSystem } from '../../app/Shell'
import { useUi } from '../../app/store'
import { CandleChart } from '../../dna/CandleChart'
import { AgeBadge, Bar, Btn, Chip, hms, Modal, money, pct, SectionCard, Seg, signColor, StatusBadge, toast } from '../../dna/components'
import { instrument, TRADEABLE } from '../../mock/fixtures/instruments'
import { ema, moxy, moxyState, type Bar as IBar } from '../../mock/engine/indicators'
import { ChartEye, OrdersTable, PositionsTable, useOrders, usePositions } from '../shared'

type Right = 'C' | 'P'
const DELTAS = [0.1, 0.2, 0.3, 0.4, 0.5]
const TARGETS = [0.05, 0.1, 0.15, 0.25, 0.4, 0.5]
const DISCOUNTS = [0, 0.05, 0.1, 0.15]
const TFS = ['2m', '5m', '10m', '15m'] as const

function vixRegime(v: number) { return v >= 30 ? 'EXTREME' : v >= 22 ? 'HIGH' : v >= 17 ? 'ELEV' : 'CALM' }
function trendOf(spark: number[]) {
  if (spark.length < 2) return 'CHOP'
  const ch = ((spark[spark.length - 1]! - spark[0]!) / spark[0]!) * 100
  return ch > 0.25 ? 'STRONG_UP' : ch > 0.08 ? 'LEAN_UP' : ch < -0.25 ? 'STRONG_DOWN' : ch < -0.08 ? 'LEAN_DOWN' : 'CHOP'
}
const side = (row: ChainRow, r: Right): OptQuote => (r === 'C' ? row.call : row.put)
function nearestDelta(rows: ChainRow[], r: Right, d: number): ChainRow | undefined {
  return [...rows].sort((a, b) => Math.abs(Math.abs(side(a, r).delta) - d) - Math.abs(Math.abs(side(b, r).delta) - d))[0]
}

/** Handlers the ticket registers so page-level keys can drive it (REQ-UI-021). */
interface TicketKeys { delta?: (i: number) => void; right?: (r: Right) => void; strike?: (d: number) => void; arm?: () => void; send?: () => void; disarm?: () => boolean }

export default function ManualPage() {
  const sys = useSystem()
  const mode = useMode()
  const sym = sys?.focus ?? 'SPX'
  const chain = useTopic<ChainView | null>(`chain:${sym}`)
  const quotes = useTopic<QuoteView[]>('quotes')
  const venues = useTopic<VenueView[]>('venues')
  const allOrders = useOrders() ?? []
  const allPositions = usePositions() ?? []
  const broker = useUi((s) => s.selectedBroker) as VenueId
  const quick = useUi((s) => s.quick), set = useUi((s) => s.set)
  const page = useUi((s) => s.page)
  const [pick, setPick] = useState<{ right: Right; strike: string } | null>(null)
  const [conflict, setConflict] = useState<{ target: string; evidence: Record<string, unknown> } | null>(null)
  const [switching, setSwitching] = useState<string | null>(null)
  const [legend, setLegend] = useState(false)
  const [bulk, setBulk] = useState<null | 'cancel' | 'flatten' | 'exit'>(null)
  const keys = useRef<TicketKeys>({})

  const inSym = (c: string | null) => Boolean(c && c.startsWith(`${sym}:`))
  const orders = allOrders.filter((o) => inSym(o.contract))
  const positions = allPositions.filter((p) => inSym(p.contract))
  const uq = quotes?.find((q) => q.symbol === sym)
  const vix = quotes?.find((q) => q.symbol === 'VIX')
  const venue = venues?.find((v) => v.venue === broker)
  const pnl = positions.reduce((s, p) => s + Number(p.pnl), 0)

  const focus = async (target: string, confirm = false) => {
    if (target === sym && !confirm) return
    const r = await getClient().command('focus', { symbol: target, ...(confirm ? { confirm: true } : {}) })
    if (!r.ok && r.status === 409) { setConflict({ target, evidence: r.evidence }); return }
    if (!r.ok) { toast('err', `${r.reason_code}: ${r.message}`); return }
    setConflict(null); setPick(null); setSwitching(target)
    setTimeout(() => setSwitching(null), 700)
  }

  useEffect(() => {
    if (page !== 'manual') return
    const k = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement
      if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') return
      if (document.querySelector('.backdrop')) return // a dialog owns the keyboard
      const key = e.key
      if (key === '?') setLegend((l) => !l)
      else if (e.shiftKey && key.toUpperCase() === 'X') setBulk('cancel')
      else if (e.shiftKey && key.toUpperCase() === 'F') setBulk('flatten')
      else if (!e.shiftKey && key.toUpperCase() === 'X') { if (positions.length) setBulk('exit') }
      else if (/^[1-5]$/.test(key)) keys.current.delta?.(Number(key) - 1)
      else if (key.toUpperCase() === 'C') keys.current.right?.('C')
      else if (key.toUpperCase() === 'P') keys.current.right?.('P')
      else if (key === 'ArrowUp') { e.preventDefault(); keys.current.strike?.(-1) }
      else if (key === 'ArrowDown') { e.preventDefault(); keys.current.strike?.(1) }
      else if (key.toUpperCase() === 'B') keys.current.arm?.()
      else if (key === 'Enter') { e.preventDefault(); keys.current.send?.() }
      else if (key === 'Escape') keys.current.disarm?.()
      else if (key === 'ArrowRight' || key === 'ArrowLeft') {
        const i = TRADEABLE.findIndex((t) => t.symbol === sym)
        void focus(TRADEABLE[(i + (key === 'ArrowRight' ? 1 : TRADEABLE.length - 1)) % TRADEABLE.length]!.symbol)
      }
    }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  })

  const killed = Boolean(mode?.killSwitch)
  const feedOk = uq?.quality === 'LIVE'
  const trend = uq ? trendOf(uq.spark) : 'CHOP'
  return (
    <div className="page" data-testid="manual-page">
      <PageHeader title="Manual">
        {uq && <Chip tone={uq.quality === 'LIVE' ? 'gold' : 'warn'} title={uq.implied ? 'Parity-implied price' : `${uq.symbol} last`} testId="underlying-chip">{uq.implied ? '⚠ ' : ''}{sym} {Number(uq.px).toLocaleString('en-US', { minimumFractionDigits: 2 })} <span style={{ color: signColor(uq.chgPct) }}>{pct(uq.chgPct, 2)}</span></Chip>}
        {vix && <VixGauge v={Number(vix.px)} chg={Number(vix.chg)} />}
        <Chip tone={trend.includes('UP') ? 'live' : trend.includes('DOWN') ? 'offline' : 'neutral'} testId="trend-badge">{trend.includes('UP') ? '↗' : trend.includes('DOWN') ? '↘' : '↔'} {trend}</Chip>
        {chain && <span className="chip mono" data-testid="atm-iv" title="Δ50 implied volatility">ATM IV C {chain.atmIv.call.toFixed(1)} / P {chain.atmIv.put.toFixed(1)}</span>}
      </PageHeader>

      <div className="row wrap" style={{ marginBottom: 8 }}>
        <div className="seg" role="tablist" aria-label="Instrument" data-testid="instrument-tabs">
          {TRADEABLE.map((i) => <button key={i.symbol} type="button" role="tab" aria-selected={i.symbol === sym} onClick={() => void focus(i.symbol)} data-testid={`tab-${i.symbol}`} style={{ padding: '6px 14px', fontSize: 12 }}>{i.symbol}</button>)}
        </div>
        <SafetyBar killed={killed} venueReady={venue?.state === 'READY'} feedOk={feedOk} />
        <span className="grow" />
        <label className="row"><span className="label">Broker</span>
          <select className="input" value={broker} onChange={(e) => set({ selectedBroker: e.target.value })} aria-label="Execution broker" data-testid="broker-select">
            {(venues ?? []).map((v) => <option key={v.venue} value={v.venue} disabled={v.state === 'NOT_LINKED'}>{v.state === 'READY' ? '●' : '○'} {VENUE_LABEL[v.venue]}{v.accounts[0] ? ` ····${v.accounts[0].account.slice(-4)} · BP ${money(v.accounts[0].buyingPower)}` : ' · not linked'}</option>)}
          </select>
        </label>
        <Btn tone={quick ? 'gold' : undefined} onClick={() => { localStorage.setItem('iv2_quick', quick ? '0' : '1'); set({ quick: !quick }) }} testId="quick-toggle" title="Quick: the first BUY press sends">⚡ Quick {quick ? 'ON' : 'OFF'}</Btn>
        <Btn size="sm" onClick={() => setLegend(true)} title="Keyboard shortcuts (?)">? keys</Btn>
      </div>

      {switching && <div className="chip warn" style={{ marginBottom: 6 }} role="status" data-testid="switching-banner"><span className="dot pulse" /> Switching to {switching} — loading chain and bars…</div>}

      <div className="grid" style={{ gridTemplateColumns: '300px minmax(0,1fr) 360px', alignItems: 'start', opacity: switching ? 0.55 : 1 }}>
        <UnderlyingCard sym={sym} q={uq} />
        <ChainCard chain={chain ?? null} pick={pick} onPick={setPick} positions={positions.map((p) => p.contract)} orders={orders.map((o) => o.contract ?? '')} />
        <ScalpPanel sym={sym} chain={chain ?? null} pick={pick} setPick={setPick} broker={broker} venue={venue} killed={killed} feedOk={feedOk} quick={quick} keys={keys} positionsOpen={allPositions.filter((p) => p.book !== 'DRY').length} />
      </div>

      <SectionCard title={`${sym} only · working ${orders.length} · positions ${positions.length}`} style={{ marginTop: 8 }} testId="manual-strip"
        right={<span className="row"><span className="mono" style={{ color: signColor(pnl) }}>{positions.length ? money(pnl.toFixed(2), { sign: true }) : ''}</span>
          <Btn size="sm" tone="red" disabled={!orders.length} onClick={() => setBulk('cancel')} testId="cancel-all">✕ Cancel all (⇧X)</Btn>
          <Btn size="sm" tone="red" disabled={!allPositions.length} onClick={() => setBulk('flatten')} testId="flatten-all">⚡ Flatten all (⇧F)</Btn></span>}>
        <div className="grid" style={{ gridTemplateColumns: '1fr 1fr' }}>
          <div><div className="label" style={{ marginBottom: 4 }}>Working orders</div><OrdersTable orders={orders} /></div>
          <div><div className="label" style={{ marginBottom: 4 }}>Positions</div><PositionsTable positions={positions} compact /></div>
        </div>
      </SectionCard>

      {conflict && (
        <ConfirmBox title={`Switch ${String(conflict.evidence.previous)} → ${conflict.target}`} okText={`Switch to ${conflict.target}`} onCancel={() => setConflict(null)} onOk={() => void focus(conflict.target, true)}
          text={<>
            <div>Open exposure on {String(conflict.evidence.previous)}:</div>
            <ul style={{ margin: '6px 0' }}>{((conflict.evidence.positions as string[]) ?? []).map((p) => <li key={p} className="mono">{p}</li>)}</ul>
            <div>{String(conflict.evidence.working_orders ?? 0)} working order(s). Protection stays on these contracts after the switch; only the chart and chain change.</div>
          </>} />
      )}
      {bulk === 'cancel' && <ConfirmBox title={`Cancel ${orders.length} ${sym} working order(s)?`} okText="Cancel all" onCancel={() => setBulk(null)} onOk={async () => { for (const o of orders) await getClient().command('cancel_order', { order_id: o.orderId }); toast('ok', `Cancel sent for ${orders.length} order(s)`); setBulk(null) }} text="Cancelling a protective sell on a system-managed position makes that position user managed, so the engine does not re-place it." />}
      {bulk === 'flatten' && <ConfirmBox title="Flatten all single-leg positions?" okText="Flatten all" onCancel={() => setBulk(null)} onOk={async () => { await run('flatten_all', {}, 'Flatten all: exit ladders started'); setBulk(null) }} text={`Exits ${allPositions.length} position(s) on every instrument through the exit ladder.`} />}
      {bulk === 'exit' && positions[0] && <ConfirmBox title={`Market exit · ${positions[0].label}`} okText="Exit now" onCancel={() => setBulk(null)} onOk={async () => { await run('flatten', { exposure_key: positions[0]!.exposureKey }, `Exit ladder started · ${positions[0]!.label}`); setBulk(null) }} text={`Sells ${positions[0].qty} through the exit ladder (bid − 2 ticks, re-priced every second ×3, then market).`} />}
      {legend && (
        <Modal title="Keyboard" onClose={() => setLegend(false)} testId="hotkey-legend">
          <div className="kv" style={{ gridTemplateColumns: 'auto 1fr', gap: '7px 16px' }}>
            {([['1 – 5', 'Delta .10 … .50'], ['C / P', 'Call / put'], ['↑ / ↓', 'Strike up / down'], ['B', 'Arm BUY'], ['Enter', 'Send the armed order'], ['Esc', 'Disarm / close'], ['X', 'Market exit this instrument\'s position (confirm)'], ['⇧X', 'Cancel working orders (confirm)'], ['⇧F', 'Flatten all (confirm)'], ['← / →', 'Previous / next instrument'], ['?', 'This legend']] as const).flatMap(([k, d]) => [<span key={k}><kbd>{k}</kbd></span>, <span key={`${k}d`} style={{ textAlign: 'left', fontFamily: 'var(--font-ui)' }}>{d}</span>])}
          </div>
        </Modal>
      )}
    </div>
  )
}

function VixGauge({ v, chg }: { v: number; chg: number }) {
  const reg = vixRegime(v)
  const frac = Math.max(0, Math.min(1, (v - 10) / 30))
  const a = Math.PI * (1 - frac)
  const color = reg === 'EXTREME' ? '#ef4444' : reg === 'HIGH' ? '#f97316' : reg === 'ELEV' ? '#fbbf24' : '#4ade80'
  return (
    <span className="chip" title={`VIX ${v.toFixed(2)} · regime ${reg}`} data-testid="vix-gauge">
      <svg width="26" height="15" aria-hidden="true"><path d="M2 14 A11 11 0 0 1 24 14" fill="none" stroke="#1e293b" strokeWidth="3" /><line x1="13" y1="14" x2={13 + 10 * Math.cos(a)} y2={14 - 10 * Math.sin(a)} stroke={color} strokeWidth="2" /></svg>
      VIX <b className="mono">{v.toFixed(2)}</b><span style={{ color: chg > 0 ? 'var(--red)' : 'var(--green)' }}>{chg > 0 ? '▲' : '▼'}</span><span style={{ color }}>{reg}</span>
    </span>
  )
}

function SafetyBar({ killed, venueReady, feedOk }: { killed: boolean; venueReady: boolean; feedOk: boolean }) {
  return (
    <span className="row" data-testid="safety-bar">
      <StatusBadge tone={killed ? 'red' : 'green'}>KILL {killed ? 'ON' : 'OFF'}</StatusBadge>
      <StatusBadge tone={venueReady ? 'green' : 'red'}>{venueReady ? 'BROKER READY' : 'BROKER DOWN'}</StatusBadge>
      <StatusBadge tone={feedOk ? 'green' : 'amber'}>{feedOk ? 'FEED LIVE' : 'FEED STALE'}</StatusBadge>
      {(killed || !venueReady) && <StatusBadge tone="red">⚠ TRADING DISABLED</StatusBadge>}
    </span>
  )
}

function UnderlyingCard({ sym, q }: { sym: string; q: QuoteView | undefined }) {
  const [tf, setTf] = useState<(typeof TFS)[number]>('2m')
  const [ov, setOv] = useState({ e21: true, e100: true, vwap: true, ha: false, moxy: true })
  const bars = useTopic<BarsView>(`bars:U:${sym}:${tf}`)
  const opts = useMemo(() => ({ ha: ov.ha, emas: [...(ov.e21 ? [{ n: 21, color: '#22d3ee' }] : []), ...(ov.e100 ? [{ n: 100, color: '#f472b6' }] : [])], vwap: ov.vwap, moxy: ov.moxy, originShading: true, height: 300 }), [ov])
  const st = useMemo(() => (bars && bars.bars.length > 40 ? moxyState(moxy(bars.bars as IBar[])) : null), [bars])
  return (
    <SectionCard title="Underlying" right={q && <AgeBadge ms={q.ageMs} />} testId="underlying-card">
      <div className="row" style={{ marginBottom: 4 }}>
        <span className="mono" style={{ fontSize: 20, fontWeight: 800 }}>{q ? Number(q.px).toLocaleString('en-US', { minimumFractionDigits: 2 }) : '—'}</span>
        {q && <span className="mono" style={{ color: signColor(q.chg) }}>{Number(q.chg) > 0 ? '+' : ''}{q.chg} ({pct(q.chgPct, 2)})</span>}
      </div>
      <div className="row wrap" style={{ marginBottom: 6 }}>
        <Seg label="Timeframe" value={tf} onChange={setTf} options={TFS.map((t) => ({ v: t, label: t }))} testId="u-tf" />
      </div>
      <div className="row wrap" style={{ marginBottom: 6 }}>
        {([['e21', 'EMA21'], ['e100', 'EMA100'], ['vwap', 'VWAP'], ['ha', 'HA'], ['moxy', 'MOXY']] as const).map(([k, l]) => (
          <button key={k} type="button" className={`btn sm ${ov[k] ? 'gold' : ''}`} aria-pressed={ov[k]} onClick={() => setOv((o) => ({ ...o, [k]: !o[k] }))}>{l}</button>
        ))}
      </div>
      <CandleChart bars={bars?.bars ?? []} opts={opts} label={`${sym} ${tf} candles`} testId="underlying-chart" />
      <div className="row wrap" style={{ marginTop: 6 }} data-testid="moxy-badges">
        {st ? <>
          <StatusBadge tone={st.momBull ? 'green' : 'red'}>MOM {st.momBull ? 'BULL' : 'BEAR'}</StatusBadge>
          <StatusBadge tone={st.accelUp ? 'green' : 'red'}>ACCEL {st.accelUp ? 'UP' : 'DOWN'}</StatusBadge>
          <StatusBadge tone={st.aboveZero ? 'green' : 'red'}>ZERO {st.aboveZero ? 'ABOVE' : 'BELOW'}</StatusBadge>
        </> : <StatusBadge tone="dim">MOXY WARMING</StatusBadge>}
      </div>
      <DirectionCard bars={bars?.bars ?? []} />
    </SectionCard>
  )
}

function DirectionCard({ bars }: { bars: BarsView['bars'] }) {
  const closes = bars.map((b) => b.c)
  if (closes.length < 100) return <div className="dim" style={{ marginTop: 8 }}>Direction: warming ({closes.length}/100 bars)</div>
  const e21 = ema(closes, 21), e100 = ema(closes, 100)
  const st = moxyState(moxy(bars as IBar[]))
  const frames = [e21[e21.length - 1]! > e100[e100.length - 1]!, st?.momBull ?? false, st?.aboveZero ?? false, st?.accelUp ?? false]
  const score = frames.reduce((s, f) => s + (f ? 1 : -1), 0)
  const dir = score >= 2 ? 'CALL' : score <= -2 ? 'PUT' : 'NEUTRAL'
  return (
    <div className="card flat" style={{ marginTop: 8, padding: 8 }} data-testid="direction-card">
      <div className="row"><span className="label">Direction</span><span className="grow" /><b className={dir === 'CALL' ? 'green' : dir === 'PUT' ? 'red' : 'amber'}>{dir === 'CALL' ? '▲ CALL' : dir === 'PUT' ? '▼ PUT' : '◆ NEUTRAL'}</b><span className="mono dim">net {score > 0 ? '+' : ''}{score}</span></div>
      <div className="row" style={{ marginTop: 4 }}>{['EMA21>100', 'MOM', 'ZERO', 'ACCEL'].map((n, i) => <span key={n} className="row" style={{ gap: 3 }}><span className="dot" style={{ color: frames[i] ? '#4ade80' : '#f87171' }} /><span className="dim" style={{ fontSize: 9 }}>{n}</span></span>)}</div>
      <div style={{ marginTop: 4 }}><Bar value={score + 4} max={8} color={dir === 'CALL' ? 'var(--green)' : dir === 'PUT' ? 'var(--red)' : 'var(--amber)'} /></div>
      {dir === 'NEUTRAL' && <div className="dim" style={{ marginTop: 4 }}>Threshold ±2 not met — abstain is a valid answer.</div>}
    </div>
  )
}

function ChainCard({ chain, pick, onPick, positions, orders }: { chain: ChainView | null; pick: { right: Right; strike: string } | null; onPick: (p: { right: Right; strike: string }) => void; positions: string[]; orders: string[] }) {
  const atmRef = useRef<HTMLTableRowElement>(null)
  const scroller = useRef<HTMLDivElement>(null)
  const recenter = () => { const r = atmRef.current, s = scroller.current; if (r && s) s.scrollTop = r.offsetTop - s.clientHeight / 2 }
  const sym = chain?.symbol
  useEffect(() => { const t = setTimeout(recenter, 60); return () => clearTimeout(t) }, [sym])
  if (!chain) return <SectionCard title="Option chain" testId="chain-card"><div className="empty">Chain warming…</div></SectionCard>
  const healthTone = chain.health === 'LIVE' ? 'live' : chain.health === 'FROZEN' ? 'offline' : 'warn'
  const d = (n: number) => Math.abs(n).toFixed(2).slice(1)
  const eye = (q: OptQuote) => Math.abs(q.delta) >= 0.1 && Math.abs(q.delta) <= 0.7
  const mark = (c: string) => (positions.includes(c) ? <span className="green" title="Open position">●</span> : orders.includes(c) ? <span className="gold" title="Working order">◆</span> : null)
  /** The five cells of one side of a chain row; every cell selects that side into the ticket. */
  const cells = (q: OptQuote, r: Right, strike: string, itm: boolean) => {
    const sel = pick?.right === r && pick.strike === strike
    const bg = sel ? 'var(--gold-soft)' : itm ? (r === 'C' ? 'rgba(74,222,128,0.03)' : 'rgba(248,113,113,0.03)') : undefined
    const click = () => onPick({ right: r, strike })
    const td = (key: string, content: ReactNode, className = '', color?: string) => <td key={key} className={className} style={{ background: bg, color }} onClick={click}>{content}</td>
    const mox = td('m', q.moxy === 'bull' ? '▲' : q.moxy === 'bear' ? '▼' : '·', 'center', q.moxy === 'bull' ? 'var(--green)' : q.moxy === 'bear' ? 'var(--red)' : 'var(--text-faint)')
    const dl = td('d', `${r === 'P' ? '−' : ''}${d(q.delta)}`, 'r dim')
    const tail = td('t', <><span className={`badge ${q.width === 'T' ? 'green' : q.width === 'M' ? 'amber' : 'red'}`} title="Bid/ask width: tight, medium, wide">{q.width}</span>{eye(q) && <ChartEye contract={q.contract} />}{mark(q.contract)}</>)
    const ba = [td('b', q.bid, 'r'), td('a', q.ask, 'r')]
    return r === 'C' ? [mox, dl, ...ba, tail] : [...ba, dl, mox, tail]
  }
  return (
    <SectionCard title={`Option chain · 0DTE ${chain.expiry.slice(4, 6)}/${chain.expiry.slice(6)}`} testId="chain-card"
      right={<span className="row"><Chip tone={healthTone} testId="chain-health">{chain.health}</Chip><span className="dim mono" title="Oldest greeks age">oldest greeks {hms(chain.maxGreeksAgeMs / 1000)}</span><Btn size="sm" onClick={recenter} title="Scroll to ATM">⌖ ATM</Btn></span>}>
      {!chain.rows.length ? <div className="empty">Chain warming — no strikes loaded yet</div> : (
        <div className="scroll" ref={scroller} style={{ maxHeight: 560, opacity: chain.health === 'LIVE' ? 1 : 0.6, position: 'relative' }}>
          <table className="tbl" data-testid="chain-table">
            <thead><tr><th className="center">M</th><th className="r">Δ</th><th className="r">Bid</th><th className="r">Ask</th><th>Calls</th><th className="center">Strike</th><th className="r">Bid</th><th className="r">Ask</th><th className="r">Δ</th><th className="center">M</th><th>Puts</th></tr></thead>
            <tbody>
              {chain.rows.map((row) => {
                const atm = row.strike === chain.atmStrike
                const itmC = Number(row.strike) < Number(chain.spot)
                return (
                  <tr key={row.strike} ref={atm ? atmRef : undefined} className="clickable" style={atm ? { boxShadow: 'inset 0 1px 0 var(--gold-line), inset 0 -1px 0 var(--gold-line)' } : undefined} data-testid={`chain-row-${row.strike}`}>
                    {cells(row.call, 'C', row.strike, itmC)}
                    <td className="center" style={{ fontWeight: 800, color: atm ? 'var(--gold)' : undefined }}>{row.strike}{atm && <span className="badge gold" style={{ marginLeft: 3 }}>ATM</span>}</td>
                    {cells(row.put, 'P', row.strike, !itmC)}
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      )}
    </SectionCard>
  )
}


interface Check { name: string; result: string; values: Record<string, unknown> }
interface Preflight { key: string; token: string; checks: Check[]; blocked: string[] }
interface Armed { key: string; body: Record<string, unknown>; token: string; until: number; limitPx: number | null; summary: string }
const CHECK_LABEL: Record<string, string> = { venue_ready: 'broker', kill_switch: 'kill', feed_fresh: 'feed', tick_grid: 'tick', fat_finger: 'band', max_qty: 'qty', capital: 'capital', positions: 'positions' }

function ScalpPanel({ sym, chain, pick, setPick, broker, venue, killed, feedOk, quick, keys, positionsOpen }: { sym: string; chain: ChainView | null; pick: { right: Right; strike: string } | null; setPick: (p: { right: Right; strike: string } | null) => void; broker: VenueId; venue: VenueView | undefined; killed: boolean; feedOk: boolean; quick: boolean; keys: React.MutableRefObject<TicketKeys>; positionsOpen: number }) {
  const inst = instrument(sym)
  const cfg = useTopic<ConfigSectionView[]>('config')
  const prefs = cfg?.find((c) => c.sectionKey === 'owner_profile')?.values ?? {}
  const risk = cfg?.find((c) => c.sectionKey === 'risk_rails')?.values ?? {}
  const armWindow = Number(prefs['manual.arm_window_s'] ?? 5) * 1000
  const [right, setRight] = useState<Right>('C')
  const [delta, setDelta] = useState<number | null>(null)
  const [discount, setDiscount] = useState(0)
  const [capital, setCapital] = useState<string | null>(null)
  const [qtyMode, setQtyMode] = useState<'AUTO' | 'MAN'>('AUTO')
  const [manQty, setManQty] = useState(1)
  const [tp, setTp] = useState<number | null>(null)
  const [trg, setTrg] = useState(true)
  const [type, setType] = useState<'LMT' | 'MKT'>('LMT')
  const [entryOverride, setEntryOverride] = useState<string | null>(null)
  const [editEntry, setEditEntry] = useState(false)
  const [pf, setPf] = useState<Preflight | null>(null)
  const [armed, setArmed] = useState<Armed | null>(null)
  const [sending, setSending] = useState(false)
  const [last, setLast] = useState<{ tradeId: string; ms: number; label: string } | null>(null)
  const [now, setNow] = useState(Date.now())
  const positions = usePositions() ?? []
  const orders = useOrders() ?? []

  const d = delta ?? Number(prefs['manual.default_delta'] ?? 0.3)
  const target = tp ?? Number(prefs['manual.default_target_pct'] ?? 0.25)
  const cap = capital ?? String(prefs['manual.default_capital'] ?? 5000)
  const mode = pick ? 'manual' : 'delta'
  const r = pick?.right ?? right
  const rows = chain?.rows ?? []
  const row = pick ? rows.find((x) => x.strike === pick.strike) : nearestDelta(rows, r, d)
  const q = row ? side(row, r) : null

  const bidPx = q ? parsePx(q.bid) : 0
  const entry = entryOverride ? parsePx(entryOverride) : roundToTick(inst, pctOf(bidPx, 1 - discount), 'down')
  const targetPx = roundToTick(inst, pctOf(entry, 1 + target), 'up')
  const effTp = entry ? (targetPx - entry) / entry : 0
  const perContract = ((type === 'MKT' && q ? parsePx(q.ask) : entry) * inst.multiplier) / 1e6
  const autoQty = Math.floor(Number(cap) / (perContract || 1))
  const qty = qtyMode === 'AUTO' ? autoQty : manQty
  const cost = qty * perContract
  const spreadPct = q && Number(q.mid) ? ((Number(q.ask) - Number(q.bid)) / Number(q.mid)) * 100 : 0
  const body: Record<string, unknown> = q ? { venue: broker, contract: q.contract, qty, type, ...(type === 'LMT' ? { limit: fmtPx(entry) } : {}), trg, target_pct: target } : {}
  const key = JSON.stringify(body)

  // Live preflight: re-run on every ticket or price change (REQ-UI-018).
  useEffect(() => {
    if (!q || qty < 1) { setPf(null); return }
    let live = true
    const t = setTimeout(() => {
      void getClient().command('preflight_order', body).then((res) => {
        if (!live) return
        if (res.ok) { const dd = res.data as { token: string; checks: Check[]; blocked: string[] }; setPf({ key, token: dd.token, checks: dd.checks, blocked: dd.blocked }) }
        else setPf({ key, token: '', checks: [{ name: res.reason_code, result: 'FAIL', values: {} }], blocked: [res.reason_code] })
      })
    }, 120)
    return () => { live = false; clearTimeout(t) }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key])

  // Disarm when the armed window ends or the price moves more than one tick (REQ-UI-019).
  useEffect(() => { if (!armed) return; const t = setInterval(() => setNow(Date.now()), 200); return () => clearInterval(t) }, [armed])
  useEffect(() => {
    if (!armed) return
    if (now > armed.until) { setArmed(null); return }
    const same = { ...body, limit: undefined }, was = { ...armed.body, limit: undefined }
    const moved = armed.limitPx !== null && type === 'LMT' ? Math.abs(entry - armed.limitPx) > tickFor(inst, entry) : false
    if (JSON.stringify(same) !== JSON.stringify(was) || moved) { setArmed(null); toast('info', `Price moved to ${fmtPx(entry)} — press BUY again`) }
  }, [now, key]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!q || !row) return <SectionCard title="Ticket" testId="scalp-panel"><div className="empty">Chain warming — no strikes yet</div></SectionCard>

  const local: Check[] = [
    { name: 'capital', result: cost <= Number(cap) ? 'PASS' : 'WARN', values: {} },
    { name: 'positions', result: positionsOpen < Number(risk['risk.max_open_positions'] ?? 5) ? 'PASS' : 'FAIL', values: {} },
  ]
  const checks = [...(pf?.key === key ? pf.checks : []), ...local]
  const firstFail = killed ? 'Kill switch ON' : venue?.state !== 'READY' ? `${venue ? VENUE_LABEL[venue.venue] : broker} ${venue?.state === 'NOT_LINKED' ? 'not linked' : venue?.state ?? ''}` : !feedOk ? 'Feed stale' : qty < 1 ? 'Capital below 1 contract'
    : checks.find((c) => c.result === 'FAIL') ? `${CHECK_LABEL[checks.find((c) => c.result === 'FAIL')!.name] ?? checks.find((c) => c.result === 'FAIL')!.name} check failed` : null
  const ready = !firstFail && pf?.key === key && Boolean(pf.token)
  const label = `${row.strike}${r}`
  const summary = `BUY ${qty} ${sym} ${label} @ ${type === 'MKT' ? 'MKT' : fmtPx(entry)} · ${money(cost.toFixed(2))} · ${VENUE_LABEL[broker]}`

  const send = async (useBody = body, token = pf?.token ?? '') => {
    setSending(true); setArmed(null)
    const t0 = performance.now()
    const res = await getClient().command('place_order', quick ? { ...useBody, quick: true } : { ...useBody, preflight_token: token })
    const ms = Math.round(performance.now() - t0)
    setSending(false)
    if (res.ok) { setLast({ tradeId: String(res.data?.tradeId ?? ''), ms, label: `${String(useBody.qty)} ${label}` }); toast('ok', `Sent · ack ${ms} ms`) }
    else toast('err', `${res.reason_code}: ${res.message}`)
  }
  const press = () => {
    if (sending) return
    if (armed) { void send(armed.body, armed.token); return }
    if (!ready) return
    if (quick) { void send(); return }
    setArmed({ key, body, token: pf!.token, until: Date.now() + armWindow, limitPx: type === 'LMT' ? entry : null, summary })
  }
  keys.current = {
    delta: (i) => { setPick(null); setDelta(DELTAS[i]!); setEntryOverride(null) },
    right: (nr) => { if (pick) setPick({ ...pick, right: nr }); else setRight(nr); setEntryOverride(null) },
    strike: (dir) => { const i = rows.findIndex((x) => x.strike === row.strike); const n = rows[Math.max(0, Math.min(rows.length - 1, i + dir))]; if (n) setPick({ right: r, strike: n.strike }) },
    arm: press, send: () => { if (armed) void send(armed.body, armed.token); else if (quick) press() },
    disarm: () => { if (armed) { setArmed(null); return true } return false },
  }
  const flip = () => { const nr: Right = r === 'C' ? 'P' : 'C'; if (pick) { const n = nearestDelta(rows, nr, Math.abs(q.delta)); setPick(n ? { right: nr, strike: n.strike } : null) } else setRight(nr); setEntryOverride(null) }
  const sameAs = DELTAS.filter((x) => x !== d && nearestDelta(rows, r, x)?.strike === row.strike)
  const lastPos = last ? positions.find((p) => p.tradeId === last.tradeId) : undefined
  const lastOrder = last ? orders.find((o) => o.tradeId === last.tradeId && o.role === 'ENTRY') : undefined
  const left = armed ? Math.max(0, Math.ceil((armed.until - now) / 1000)) : 0

  return (
    <SectionCard title="Ticket" testId="scalp-panel" right={<span className="dim mono">{VENUE_LABEL[broker]}</span>}>
      <div className="row" style={{ marginBottom: 8 }}>
        <Seg label="Right" value={r} onChange={(v) => keys.current.right!(v)} options={[{ v: 'C', label: <span className="green" style={{ padding: '0 10px' }}>CALL</span> }, { v: 'P', label: <span className="red" style={{ padding: '0 10px' }}>PUT</span> }]} testId="right-seg" />
        <Btn size="sm" onClick={flip} title="Same delta, other right">⇄</Btn>
        <span className="grow" />
        <Seg label="Strike mode" value={mode} onChange={(v) => { if (v === 'delta') setPick(null); else setPick({ right: r, strike: row.strike }) }} options={[{ v: 'delta', label: 'Δ' }, { v: 'manual', label: '✎' }]} />
      </div>
      <div className="row wrap" style={{ marginBottom: 8 }}>
        {DELTAS.map((x, i) => <button key={x} type="button" className={`btn ${mode === 'delta' && x === d ? 'gold' : ''}`} aria-pressed={mode === 'delta' && x === d} onClick={() => keys.current.delta!(i)} data-testid={`delta-${x}`} title={`key ${i + 1}`}>.{Math.round(x * 100)}</button>)}
        {mode === 'delta' && sameAs.length > 0 && <span className="dim">= {sameAs.map((x) => `.${Math.round(x * 100)}`).join(' ')}</span>}
      </div>
      <div className="card flat" style={{ padding: 8, marginBottom: 8 }} data-testid="strike-card">
        <div className="row"><b className="mono" style={{ fontSize: 18 }}>{sym} {label}</b><AgeBadge ms={q.ageMs} /><span className="grow" /><span className="mono dim">Δ {mode === 'delta' ? `${d.toFixed(2)} → ` : ''}{Math.abs(q.delta).toFixed(2)}</span><ChartEye contract={q.contract} /></div>
        {mode === 'manual' && <select className="input" style={{ marginTop: 6, width: '100%' }} value={row.strike} onChange={(e) => setPick({ right: r, strike: e.target.value })} aria-label="Strike">{rows.map((x) => <option key={x.strike} value={x.strike}>{x.strike}</option>)}</select>}
      </div>
      <div className="grid" style={{ gridTemplateColumns: '1fr auto 1fr auto 1fr', alignItems: 'center', marginBottom: 6 }} data-testid="price-strip">
        <div className="hero" style={{ minWidth: 0, padding: '4px 8px' }}><div className="hero-label">Bid</div><div className="hero-value" style={{ fontSize: 16 }}>{q.bid}</div>{spreadPct > 8 && <div className="hero-sub amber">spread {spreadPct.toFixed(0)}%</div>}</div>
        <span className="dim">→</span>
        <button type="button" className="hero" style={{ minWidth: 0, padding: '4px 8px', textAlign: 'left', cursor: 'pointer', color: 'inherit' }} onClick={() => setEditEntry(true)} title="Edit entry limit" data-testid="entry-price"><div className="hero-label">Entry ✎</div><div className="hero-value gold" style={{ fontSize: 16 }}>{type === 'MKT' ? 'MKT' : fmtPx(entry)}</div></button>
        <span className="dim">→</span>
        <div className="hero" style={{ minWidth: 0, padding: '4px 8px' }}><div className="hero-label">Target</div><div className="hero-value green" style={{ fontSize: 16 }} data-testid="target-price">{trg ? fmtPx(targetPx) : '—'}</div></div>
      </div>
      {trg && Math.abs(effTp - target) > 0.0005 && <div className="dim" style={{ marginBottom: 6 }} data-testid="tick-drift">Tick snap: +{(target * 100).toFixed(0)}% → +{(effTp * 100).toFixed(1)}% on the {sym} tick grid</div>}
      <div className="kv" style={{ gridTemplateColumns: '58px 1fr', alignItems: 'center', gap: '6px 8px', marginBottom: 6 }}>
        <span className="label">Disc</span>
        <span className="row wrap">{DISCOUNTS.map((x) => <button key={x} type="button" className={`btn sm ${x === discount && !entryOverride ? 'gold' : ''}`} onClick={() => { setDiscount(x); setEntryOverride(null) }}>{x ? `${x * 100}%` : 'None'}</button>)}</span>
        <span className="label">Capital</span>
        <span className="col" style={{ gap: 3 }}><input className="input" value={cap} onChange={(e) => setCapital(e.target.value.replace(/[^\d.]/g, ''))} aria-label="Capital" data-testid="capital-input" /><Bar value={cost} max={Number(cap) || 1} color={cost > Number(cap) ? 'var(--red)' : 'var(--gold)'} /></span>
        <span className="label">Qty</span>
        <span className="row">
          <Seg label="Quantity mode" value={qtyMode} onChange={setQtyMode} options={[{ v: 'AUTO', label: 'AUTO' }, { v: 'MAN', label: 'MAN' }]} />
          {qtyMode === 'MAN' ? <>
            <Btn size="sm" onClick={() => setManQty((n) => Math.max(1, n - 1))}>−</Btn>
            <input className="input" style={{ width: 48 }} value={manQty} onChange={(e) => setManQty(Math.max(1, Math.floor(Number(e.target.value) || 1)))} aria-label="Quantity" data-testid="qty-input" />
            <Btn size="sm" onClick={() => setManQty((n) => n + 1)}>+</Btn>
          </> : <b className="mono" data-testid="auto-qty">{autoQty}</b>}
          <span className="dim mono">×{inst.multiplier} · {money(cost.toFixed(2))}</span>
        </span>
        <span className="label">Target</span>
        <span className="row wrap">{TARGETS.map((x) => <button key={x} type="button" className={`btn sm ${x === target ? 'gold' : ''}`} aria-pressed={x === target} onClick={() => setTp(x)} disabled={!trg}>{x * 100}%</button>)}</span>
        <span className="label">Order</span>
        <span className="row"><Btn size="sm" tone={trg ? 'green' : undefined} onClick={() => setTrg((x) => !x)} testId="trg-toggle" title="Attach a target sell on fill">● TRG {trg ? 'ON' : 'OFF'}</Btn><Seg label="Order type" value={type} onChange={setType} options={[{ v: 'LMT', label: 'LMT' }, { v: 'MKT', label: 'MKT' }]} /></span>
      </div>
      <div className="row wrap" style={{ marginBottom: 8, gap: 4 }} data-testid="inline-checks">
        {pf?.key !== key && <span className="dim">checking…</span>}
        {checks.map((c) => <span key={c.name} className={`badge ${c.result === 'PASS' ? 'green' : c.result === 'WARN' ? 'amber' : 'red'}`} title={Object.entries(c.values).map(([k, v]) => `${k}=${String(v)}`).join(' ')}>{c.result === 'PASS' ? '✓' : c.result === 'WARN' ? '!' : '✗'} {CHECK_LABEL[c.name] ?? c.name}</span>)}
      </div>
      <button type="button" className={`btn ${armed ? 'gold' : 'green'} lg`} style={{ width: '100%', justifyContent: 'center', fontSize: 15, padding: '12px 14px', boxShadow: armed ? '0 0 0 2px var(--gold) inset' : undefined }} disabled={(!ready && !armed) || sending} onClick={press} data-testid="buy-btn" title="B arms, Enter sends, Esc disarms">
        {sending ? 'sending…' : armed ? `CONFIRM BUY ${String(armed.body.qty)} @ ${armed.limitPx === null ? 'MKT' : fmtPx(armed.limitPx)} · ${left}s` : firstFail ? `⛔ ${firstFail}` : !ready ? 'checking…' : `BUY ${qty} @ ${type === 'MKT' ? 'MKT' : fmtPx(entry)}`}
      </button>
      <div className={armed ? 'amber' : 'dim'} style={{ marginTop: 6, minHeight: 30 }} data-testid="arm-note">
        {armed ? <>{armed.summary}. Manual orders go to the broker even with Dry Run on. Press again or Enter to send; Esc cancels.</> : quick ? '⚡ Quick ON: one press sends.' : 'Press once to review, again to send. Manual positions are user managed unless TRG is on.'}
      </div>
      {last && (
        <div className="card flat" style={{ padding: 6, marginTop: 6 }} data-testid="last-order">
          <span className="mono">Last {last.label}: ack {last.ms} ms</span>
          {lastPos ? <span className="mono"> · filled {lastPos.avgCost} · {lastPos.protection.state === 'COVERED' ? `target ${lastPos.protection.targetPx} live` : lastPos.policy === 'USER_MANAGED' && !lastPos.protection.working ? 'no target (user managed)' : `protection ${lastPos.protection.state.toLowerCase()}`}</span>
            : lastOrder ? <span className="mono"> · {lastOrder.state.toLowerCase()} {lastOrder.filledQty}/{lastOrder.qty}</span> : <span className="dim"> · waiting for fill</span>}
        </div>
      )}
      {editEntry && <EntryDialog bid={q.bid} ask={q.ask} entry={fmtPx(entry)} tp={target} sym={sym} onClose={() => setEditEntry(false)} onSet={(v) => { setEntryOverride(v); setEditEntry(false) }} />}
    </SectionCard>
  )
}

function EntryDialog({ bid, ask, entry, tp, sym, onClose, onSet }: { bid: string; ask: string; entry: string; tp: number; sym: string; onClose: () => void; onSet: (v: string) => void }) {
  const [v, setV] = useState(entry)
  const inst = instrument(sym)
  const ok = /^\d+(\.\d{1,2})?$/.test(v) && Number(v) > 0
  const snapped = ok ? roundToTick(inst, parsePx(v), 'down') : 0
  return (
    <Modal title="Modify limit" onClose={onClose} testId="entry-dialog">
      <div className="row" style={{ marginBottom: 8 }}><Btn size="sm" onClick={() => setV(bid)}>Snap to live bid {bid}</Btn><Btn size="sm" onClick={() => setV(((Number(bid) + Number(ask)) / 2).toFixed(2))}>Mid</Btn><Btn size="sm" onClick={() => setV(ask)}>Ask {ask}</Btn></div>
      <input className="input" value={v} onChange={(e) => setV(e.target.value)} aria-label="Entry limit" style={{ width: 120 }} />
      <div className="kv" style={{ margin: '10px 0' }}><span>On tick grid</span><span>{ok ? fmtPx(snapped) : '—'}</span><span>Target preview (+{tp * 100}%)</span><span>{ok ? fmtPx(roundToTick(inst, pctOf(snapped, 1 + tp), 'up')) : '—'}</span></div>
      <div className="row" style={{ justifyContent: 'flex-end' }}><Btn onClick={onClose}>Cancel</Btn><Btn tone="gold" disabled={!ok} onClick={() => onSet(fmtPx(snapped))}>Use {ok ? fmtPx(snapped) : ''}</Btn></div>
    </Modal>
  )
}

