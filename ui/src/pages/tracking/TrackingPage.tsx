// Tracking (docs/ui/wireframes/tracking.md, REQ-UI-034 … REQ-UI-037).
// Why trades happen or not, and what to change. Single-leg only; spreads track in the Spread Manager.
import { useMemo, useState } from 'react'
import { useTopic } from '../../client'
import type { Book, ChainView, BarsView, DecisionView, OptionsIntelView, ReceiptView, ScannerView } from '../../contract/live'
import { PageHeader, useSystem } from '../../app/Shell'
import { useUi } from '../../app/store'
import { CandleChart } from '../../dna/CandleChart'
import { Bar, Btn, etTime, money, SectionCard, Seg, signColor, StatusBadge } from '../../dna/components'
import { TRADEABLE } from '../../mock/fixtures/instruments'
import { exitShort } from '../dashboard/DashboardPage'
import { latestReceipts } from '../shared'

interface TapeRow { ts: number; scanner: string; contract: string; trigger: string; price: string; outcome: string; decisionId: string }
type Range = 'today' | '7d' | '30d'
const DAY = 86_400_000
const sum = (xs: number[]) => xs.reduce((s, x) => s + x, 0)

interface Group { key: string; nets: number[] }
function groups(rs: ReceiptView[], key: (r: ReceiptView) => string): Group[] {
  const m = new Map<string, number[]>()
  for (const r of rs) m.set(key(r), [...(m.get(key(r)) ?? []), Number(r.net)])
  return [...m.entries()].map(([k, nets]) => ({ key: k, nets }))
}
const winPct = (n: number[]) => (n.length ? (n.filter((x) => x > 0).length / n.length) * 100 : 0)
const expect = (n: number[]) => (n.length ? sum(n) / n.length : 0)

export default function TrackingPage() {
  const sys = useSystem()
  const [symSel, setSym] = useState<string | null>(null)
  const sym = symSel ?? sys?.focus ?? 'SPX'
  const intel = useTopic<OptionsIntelView | null>(`intel:${sym}`)
  const chain = useTopic<ChainView | null>(`chain:${sym}`)
  const scanners = useTopic<ScannerView[]>('scanners')
  const tape = useTopic<TapeRow[]>('tape')
  const decisionsAll = useTopic<DecisionView[]>('decisions')
  const receiptsAll = useTopic<ReceiptView[]>('receipts')
  const quotes = useTopic<{ symbol: string; px: string }[]>('quotes')
  const set = useUi((s) => s.set), go = useUi((s) => s.setPage)
  const [range, setRange] = useState<Range>('today')
  const [books, setBooks] = useState<Set<Book>>(new Set(['PAPER', 'LIVE']))
  const [reason, setReason] = useState<string | null>(null)
  const now = sys?.now ?? 0
  const since = range === 'today' ? now - (now % DAY) : range === '7d' ? now - 7 * DAY : now - 30 * DAY
  const rs = useMemo(() => latestReceipts(receiptsAll ?? []).filter((r) => books.has(r.book) && r.lastExitTs >= since && r.status !== 'PROVISIONAL'), [receiptsAll, books, since])
  const decisions = (decisionsAll ?? []).filter((d) => d.ts >= since && books.has(d.book))
  const vix = Number(quotes?.find((q) => q.symbol === 'VIX')?.px ?? 0)
  const vixReg = vix >= 25 ? 'HIGH' : vix >= 20 ? 'ELEVATED' : vix >= 15 ? 'NORMAL' : 'CALM'

  const lanes = groups(rs, (r) => r.strategy).sort((a, b) => sum(b.nets) - sum(a.nets))
  const windows = groups(rs, (r) => { const d = new Date(new Date(r.firstEntryTs).toLocaleString('en-US', { timeZone: 'America/New_York' })); return `${String(d.getHours()).padStart(2, '0')}:${d.getMinutes() < 30 ? '00' : '30'}` }).sort((a, b) => a.key.localeCompare(b.key))
  const exits = groups(rs, (r) => exitShort(r.exitReason)).sort((a, b) => b.nets.length - a.nets.length)
  const vixB = groups(rs.filter((r) => r.vixAtEntry !== null), (r) => (r.vixAtEntry! < 15 ? '< 15' : r.vixAtEntry! < 20 ? '15–20' : r.vixAtEntry! < 25 ? '20–25' : '≥ 25')).sort((a, b) => a.key.localeCompare(b.key))
  const blocked = [...decisions.filter((d) => d.outcome === 'SUPPRESSED').reduce((m, d) => m.set(d.reasonCode ?? 'UNKNOWN', (m.get(d.reasonCode ?? 'UNKNOWN') ?? 0) + 1), new Map<string, number>())].sort((a, b) => b[1] - a[1])
  const slip = rs.filter((r) => r.entryLimit).map((r) => Number(r.entryVwap) - Number(r.entryLimit))
  const suggest = (g: Group) => g.nets.length < 10 ? 'small sample — keep collecting' : expect(g.nets) < 0 ? 'losing — tune or disable' : expect(g.nets.slice(-20)) < expect(g.nets) * 0.5 ? 'fading — watch' : 'keep'

  return (
    <div className="page" data-testid="tracking-page">
      <PageHeader title="Tracking">
        <div className="seg" role="group" aria-label="Instrument">{TRADEABLE.map((i) => <button key={i.symbol} type="button" aria-pressed={i.symbol === sym} onClick={() => setSym(i.symbol)}>{i.symbol}</button>)}</div>
        <span className="grow" />
        <Seg label="Range" value={range} onChange={setRange} options={[{ v: 'today', label: 'Today' }, { v: '7d', label: '7D' }, { v: '30d', label: '30D' }]} testId="range" />
        <div className="seg" role="group" aria-label="Book filter" data-testid="book-filter">
          {(['PAPER', 'LIVE', 'DRY'] as Book[]).map((b) => <button key={b} type="button" aria-pressed={books.has(b)} onClick={() => setBooks((s) => { const n = new Set(s); if (n.has(b)) n.delete(b); else n.add(b); return n })} data-testid={`book-${b}`}>{b === 'DRY' ? 'DRY 🧪' : b}</button>)}
        </div>
      </PageHeader>

      <SectionCard testId="market-context">
        <div className="row wrap" style={{ gap: 16 }}>
          <span className="label">Market context · {sym}</span>
          <span>VIX <b className="mono">{vix.toFixed(2)}</b> <StatusBadge tone={vixReg === 'CALM' || vixReg === 'NORMAL' ? 'green' : vixReg === 'ELEVATED' ? 'amber' : 'red'}>{vixReg}</StatusBadge></span>
          {intel && <span>Expected move <b className="mono">±{intel.expectedMove.toFixed(2)}</b> <span className="dim mono">({intel.emLow.toFixed(0)}–{intel.emHigh.toFixed(0)})</span></span>}
          {intel && <span>Moxy calls <b className={intel.moxyAgg.call.state.includes('MOM↑') ? 'green' : 'red'}>{intel.moxyAgg.call.state}</b></span>}
          {intel && <span>puts <b className={intel.moxyAgg.put.state.includes('MOM↑') ? 'green' : 'red'}>{intel.moxyAgg.put.state}</b></span>}
          {intel && <span>Options ready <b className="mono">{intel.readiness.vogReady}/{intel.readiness.total}</b> <span style={{ display: 'inline-block', width: 80 }}><Bar value={intel.readiness.vogReady} max={intel.readiness.total} color="var(--green)" /></span></span>}
        </div>
      </SectionCard>

      <div className="grid" style={{ gridTemplateColumns: 'minmax(0,1fr) minmax(0,1fr)', marginTop: 8 }}>
        <SectionCard title="Scanner board" testId="scanner-board" right={<span className="dim">● fired today · ◔ cooling · · idle · ✗ off</span>}>
          <table className="tbl"><thead><tr><th>Scanner</th>{TRADEABLE.map((i) => <th key={i.symbol} className="center">{i.symbol}</th>)}<th>Last signal</th></tr></thead>
            <tbody>{(scanners ?? []).map((s) => (
              <tr key={s.id} className="clickable" onClick={() => { set({ configSection: s.kind === 'OSS' ? 'option_strike_scanners' : 'scanners' }); go('config') }} title="Edit in Config">
                <td className="gold">{s.id} <span className="badge dim">{s.kind === 'OSS' ? 'OSS' : 'UND'}</span></td>
                {TRADEABLE.map((i) => <td key={i.symbol} className="center">{i.symbol !== s.instrument ? <span className="dim">—</span> : !s.enabled ? <span className="red">✗</span> : s.cooldownRemainingS ? <span className="amber">◔</span> : s.signalsToday ? <span className="green">● {s.signalsToday}</span> : <span className="dim">·</span>}</td>)}
                <td className="dim">{s.lastSignal ?? '—'}</td>
              </tr>))}</tbody></table>
        </SectionCard>
        <SectionCard title="Signal tape" testId="signal-tape">
          <div className="scroll" style={{ maxHeight: 220 }}>
            {!(tape ?? []).length ? <div className="empty">No signals yet — OSS evaluates on 2-minute bar close</div> : (
              <table className="tbl"><tbody>{(tape ?? []).map((t) => (
                <tr key={t.decisionId} className="clickable" tabIndex={0} onClick={() => set({ decisionId: t.decisionId })} onKeyDown={(e) => { if (e.key === 'Enter') set({ decisionId: t.decisionId }) }}>
                  <td>{etTime(t.ts)}</td><td className="dim">{t.scanner}</td><td className="gold">{t.contract.split(':').slice(2).join('')}</td><td>{t.trigger}</td><td className="r">{t.price}</td>
                  <td><StatusBadge tone={t.outcome === 'APPROVED' ? 'green' : 'red'}>{t.outcome === 'APPROVED' ? '✓ APPROVED' : `✗ ${t.outcome}`}</StatusBadge></td>
                </tr>))}</tbody></table>
            )}
          </div>
        </SectionCard>
      </div>

      <VogLog decisions={decisions} reason={reason} />

      <SectionCard title="Actionable statistics" style={{ marginTop: 8 }} testId="stats" right={<span className="dim">{rs.length} final trades · single-leg only</span>}>
        <div className="label" style={{ marginBottom: 4 }}>Strategy / scanner</div>
        {!lanes.length ? <div className="empty">No final trades for this range and book</div> : (
          <table className="tbl" style={{ marginBottom: 10 }} data-testid="stats-strategy"><thead><tr><th>Lane</th><th className="r">Trades</th><th className="r">Win %</th><th className="r">Avg win</th><th className="r">Avg loss</th><th className="r">Expectancy</th><th className="r">Last 20</th><th>Suggested action</th></tr></thead>
            <tbody>{lanes.map((g) => { const w = g.nets.filter((x) => x > 0), l = g.nets.filter((x) => x <= 0); return (
              <tr key={g.key}><td className="gold">{g.key}</td><td className="r">{g.nets.length}</td><td className="r">{winPct(g.nets).toFixed(0)}%</td><td className="r green">{w.length ? money(expect(w).toFixed(2), { sign: true }) : '—'}</td><td className="r red">{l.length ? money(expect(l).toFixed(2)) : '—'}</td>
                <td className="r" style={{ color: signColor(expect(g.nets)), fontWeight: 700 }}>{money(expect(g.nets).toFixed(2), { sign: true })}</td><td className="r">{money(expect(g.nets.slice(-20)).toFixed(2), { sign: true })}</td><td className="dim">{suggest(g)}</td></tr>) })}</tbody></table>
        )}
        <div className="grid" style={{ gridTemplateColumns: 'repeat(4, minmax(0,1fr))' }}>
          <MiniStat title="Entry time (30 min)" rows={windows} note="Restrict trade windows" />
          <MiniStat title="Exit mix" rows={exits} note="Tune target % and shield levels" />
          <MiniStat title="VIX at entry" rows={vixB} note="Set the VIX gate" />
          <div className="card flat" style={{ padding: 8 }} data-testid="stats-blocked">
            <div className="label">Blocked signals</div>
            {!blocked.length ? <div className="empty">None</div> : <table className="tbl"><tbody>{blocked.map(([r, n]) => <tr key={r} className="clickable" onClick={() => setReason(reason === r ? null : r)} style={reason === r ? { background: 'var(--gold-soft)' } : undefined}><td className="amber" style={{ whiteSpace: 'normal' }}>{r}</td><td className="r">{n}</td><td className="r dim">{((n / sum(blocked.map((b) => b[1]))) * 100).toFixed(0)}%</td></tr>)}</tbody></table>}
            <div className="dim" style={{ marginTop: 4 }}>Click filters the decision log · loosen or keep a gate</div>
          </div>
        </div>
        <div className="row wrap" style={{ marginTop: 8, gap: 16 }} data-testid="stats-execution">
          <span className="label">Execution</span>
          <span>Avg slippage vs limit <b className="mono">{slip.length ? (sum(slip) / slip.length).toFixed(3) : '—'}</b> <span className="dim">({slip.length} fills)</span></span>
          <span className="dim">Fill → protection is measured by the Phase 2 engine; the mock does not invent a number.</span>
        </div>
      </SectionCard>

      <StrikeWorkspace sym={sym} chain={chain ?? null} />
      {reason && <div className="row" style={{ marginTop: 6 }}><Btn size="sm" onClick={() => setReason(null)}>Clear decision filter: {reason}</Btn></div>}
    </div>
  )
}

function MiniStat({ title, rows, note }: { title: string; rows: Group[]; note: string }) {
  return (
    <div className="card flat" style={{ padding: 8 }}>
      <div className="label">{title}</div>
      {!rows.length ? <div className="empty">No data</div> : (
        <table className="tbl"><tbody>{rows.map((g) => <tr key={g.key}><td>{g.key}</td><td className="r dim">{g.nets.length}</td><td className="r">{winPct(g.nets).toFixed(0)}%</td><td className="r" style={{ color: signColor(expect(g.nets)) }}>{expect(g.nets) < 0 ? '⚠ ' : ''}{money(expect(g.nets).toFixed(2), { sign: true })}</td></tr>)}</tbody></table>
      )}
      <div className="dim" style={{ marginTop: 4 }}>{note}</div>
    </div>
  )
}

function VogLog({ decisions, reason }: { decisions: DecisionView[]; reason: string | null }) {
  const set = useUi((s) => s.set)
  const [filter, setFilter] = useState<'All' | 'Approved' | 'Blocked'>('All')
  const rows = decisions.filter((d) => (filter === 'All' || (filter === 'Approved') === (d.outcome === 'APPROVED')) && (!reason || d.reasonCode === reason))
  const n = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v.toFixed(2) : '—')
  return (
    <SectionCard title="Decisions" style={{ marginTop: 8 }} testId="vog-log" right={<span className="row"><span className="dim">INSUFFICIENT_DATA always rejects</span><div className="seg" role="group" aria-label="Decision filter">{(['All', 'Approved', 'Blocked'] as const).map((f) => <button key={f} type="button" aria-pressed={filter === f} onClick={() => setFilter(f)}>{f}</button>)}</div></span>}>
      {!rows.length ? <div className="empty">No decisions for this filter</div> : (
        <div className="scroll" style={{ maxHeight: 280 }}>
          <table className="tbl"><thead><tr><th>Time</th><th>Lane</th><th>Strike</th><th>Dir</th><th>Outcome</th><th>Reasons</th><th className="r">Bars</th><th className="r">EMA 8 / 21 / 50</th><th>Moxy</th><th>HA</th></tr></thead>
            <tbody>{rows.map((d) => { const i = d.indicators; return (
              <tr key={d.decisionId} className="clickable" tabIndex={0} onClick={() => set({ decisionId: d.decisionId })} onKeyDown={(e) => { if (e.key === 'Enter') set({ decisionId: d.decisionId }) }} data-testid={`vog-row-${d.decisionId}`}>
                <td>{etTime(d.ts)}</td><td className="dim">{d.lane}</td><td className="gold">{d.contract?.split(':').slice(2).join('')}</td><td className={d.direction === 'CALL' ? 'green' : 'red'}>{d.direction}</td>
                <td><StatusBadge tone={d.outcome === 'APPROVED' ? 'green' : 'red'}>{d.outcome === 'APPROVED' ? '✓' : '✗'} {d.vog ? `VOG ${d.vog}` : d.reasonCode ?? d.outcome}</StatusBadge></td>
                <td style={{ whiteSpace: 'normal', maxWidth: 320 }} className="amber">{d.vogReasons.join(', ') || d.reasonCode}</td>
                <td className="r">{String(i.bars ?? '—')}</td><td className="r">{n(i.ema8)} / {n(i.ema21)} / {n(i.ema50)}</td>
                <td>{i.momBull === null || i.momBull === undefined ? '—' : `${i.momBull ? 'M↑' : 'M↓'} ${i.accelUp ? 'A↑' : 'A↓'} ${i.aboveZero ? 'Z+' : 'Z−'}`}</td><td>{String(i.ha ?? '—')}</td>
              </tr>) })}</tbody></table>
        </div>
      )}
    </SectionCard>
  )
}

function StrikeWorkspace({ sym, chain }: { sym: string; chain: ChainView | null }) {
  const [strike, setStrike] = useState<string | null>(null)
  const [right, setRight] = useState<'C' | 'P'>('C')
  const [tf, setTf] = useState<'2m' | '5m' | '15m'>('2m')
  const [ov, setOv] = useState({ ha: true, ema: true, sma18: true, moxy: true })
  const k = strike && chain?.rows.some((r) => r.strike === strike) ? strike : chain?.atmStrike ?? null
  const contract = k && chain ? `${sym}:${chain.expiry}:${k}:${right}` : null
  const bars = useTopic<BarsView>(contract ? `bars:${contract}:${tf}` : null)
  const opts = useMemo(() => ({ ha: ov.ha, emas: ov.ema ? [{ n: 8, color: '#22d3ee' }, { n: 21, color: '#f472b6' }, { n: 50, color: '#a3e635' }] : [], sma18: ov.sma18, moxy: ov.moxy, originShading: true, height: 340 }), [ov])
  const list = bars?.bars ?? []
  const origins = list.reduce((m, b) => ({ ...m, [b.origin]: (m[b.origin] ?? 0) + 1 }), {} as Record<string, number>)
  return (
    <SectionCard title="Strike chart workspace" style={{ marginTop: 8 }} testId="strike-workspace">
      <div className="row wrap" style={{ marginBottom: 6 }}>
        <span className="mono gold">{sym}</span><span className="mono dim">{chain ? `${chain.expiry.slice(4, 6)}/${chain.expiry.slice(6)}` : ''}</span>
        <select className="input" value={k ?? ''} onChange={(e) => setStrike(e.target.value)} aria-label="Strike" data-testid="ws-strike">{(chain?.rows ?? []).map((r) => <option key={r.strike} value={r.strike}>{r.strike}{r.strike === chain?.atmStrike ? ' (ATM)' : ''}</option>)}</select>
        <Seg label="Right" value={right} onChange={setRight} options={[{ v: 'C', label: 'C' }, { v: 'P', label: 'P' }]} />
        <Seg label="Timeframe" value={tf} onChange={setTf} options={[{ v: '2m', label: '2m' }, { v: '5m', label: '5m' }, { v: '15m', label: '15m' }]} />
        {([['ha', 'HA'], ['ema', 'EMA 8/21/50'], ['sma18', 'SMA18'], ['moxy', 'Moxy']] as const).map(([x, l]) => <button key={x} type="button" className={`btn sm ${ov[x] ? 'gold' : ''}`} aria-pressed={ov[x]} onClick={() => setOv((o) => ({ ...o, [x]: !o[x] }))}>{l}</button>)}
        <span className="grow" />
        <span className="dim mono">{list.length} bars · live {origins.live ?? 0} · vendor {origins.vendor_hist ?? 0} · snapshot {origins.snapshot ?? 0}</span>
      </div>
      <div style={{ position: 'relative' }}>
        <CandleChart bars={list} opts={opts} label={`${contract ?? sym} ${tf}`} testId="ws-chart" />
        {list.length > 0 && list.length < 60 && <div className="chip warn" style={{ position: 'absolute', top: 8, right: 60 }}>WARMING — {list.length}/60 bars for Moxy</div>}
      </div>
      <div className="row" style={{ marginTop: 4 }}><Btn size="sm" onClick={() => setStrike(chain?.atmStrike ?? null)}>⌖ ATM</Btn><span className="dim">Shaded columns are vendor history, clear columns are live bars.</span></div>
    </SectionCard>
  )
}
