// Drawers shared by pages: trade timeline, decision detail, alerts inbox, events stream,
// scenario player (mock).
import { useEffect, useMemo, useState } from 'react'
import { getClient, loadScenario, useTopic } from '../client'
import { contractShort } from '../contract/contractId'
import type { AlertView, BarsView, ChainView, DecisionView, ReceiptView, TimelineEvent } from '../contract/live'
import { CandleChart } from '../dna/CandleChart'
import { Btn, Drawer, etTime, hms, Modal, money, Seg, signColor, StatusBadge } from '../dna/components'
import { SCENARIOS, SCENARIO_ORDER } from '../mock/engine/scenarios'
import { run, useSystem } from './Shell'
import { useUi } from './store'

export function TimelineDrawer() {
  const id = useUi((s) => s.timelineTrade), set = useUi((s) => s.set)
  const [events, setEvents] = useState<TimelineEvent[]>([])
  const sys = useSystem()
  useEffect(() => {
    if (!id) return
    void getClient().command('timeline', { trade_id: id }).then((r) => { if (r.ok) setEvents((r.data?.events as TimelineEvent[]) ?? []) })
  }, [id, sys?.now])
  const singles = useTopic<ReceiptView[]>(id ? 'receipts' : null)
  const spreads = useTopic<ReceiptView[]>(id ? 'spread_receipts' : null)
  if (!id) return null
  const rec = [...(singles ?? []), ...(spreads ?? [])].filter((r) => r.tradeId === id).sort((a, b) => b.revision - a.revision)[0]
  return (
    <Drawer title={`Trade Story · ${rec?.tradeRef ?? id}`} onClose={() => set({ timelineTrade: null })} testId="timeline-drawer">
      {rec ? (
        <div className="card flat" style={{ padding: 8, marginBottom: 8 }}>
          <div className="row wrap"><b className="gold mono">{rec.contract}</b><StatusBadge tone={rec.status === 'FINAL' ? 'green' : rec.status === 'REVISED' ? 'purple' : 'amber'}>{rec.status}{rec.status === 'REVISED' ? ` v${rec.revision}` : ''}</StatusBadge>{rec.book === 'DRY' && <span className="badge amber">🧪 DRY</span>}<span className="dim">{rec.strategy} · {rec.venue}</span></div>
          <div className="kv" style={{ marginTop: 6 }}>
            <span>Net</span><span style={{ color: signColor(rec.net), fontWeight: 800 }}>{money(rec.net, { sign: true })}</span>
            <span>Gross · fees</span><span>{money(rec.gross, { sign: true })} · {money(rec.fees)}</span>
            <span>Qty · entry → exit</span><span>{rec.qty} · {rec.entryVwap} → {rec.exitVwap}</span>
            <span>Held · exit reason</span><span>{hms(rec.holdS)} · {rec.exitReason || '—'}</span>
            <span>Wealth plan · config</span><span>{rec.wealthPlan} · v{rec.configVersion}</span>
          </div>
        </div>
      ) : <div className="dim" style={{ marginBottom: 8 }}>Trade still open — the receipt appears when it closes.</div>}
      <div className="label" style={{ marginBottom: 4 }}>Every event, in order (REQ-UI-039)</div>
      <table className="tbl"><thead><tr><th>Seq</th><th>Time ET</th><th>Event</th></tr></thead>
        <tbody>{events.map((e) => <tr key={e.seq}><td className="dim">{e.seq}</td><td>{etTime(e.ts)}</td><td style={{ whiteSpace: 'normal', fontFamily: 'var(--font-ui)' }}><span className="badge cyan" style={{ marginRight: 6 }}>{e.type}</span>{e.text}</td></tr>)}</tbody></table>
    </Drawer>
  )
}

export function DecisionDrawer() {
  const id = useUi((s) => s.decisionId), set = useUi((s) => s.set)
  const ds = useTopic<DecisionView[]>('decisions')
  const d = ds?.find((x) => x.decisionId === id)
  if (!id || !d) return null
  return (
    <Drawer title={`Decision ${d.decisionId}`} onClose={() => set({ decisionId: null })} testId="decision-drawer">
      <div className="row wrap" style={{ marginBottom: 8 }}>
        <StatusBadge tone={d.outcome === 'APPROVED' ? 'green' : 'red'}>{d.outcome}</StatusBadge>
        {d.vog && <StatusBadge tone={d.vog === 'GO' ? 'green' : d.vog === 'NO_GO' ? 'red' : 'amber'}>VOG {d.vog}</StatusBadge>}
        <span className="mono">{d.contract}</span><span className="dim">{d.lane} · {d.source} · {etTime(d.ts)} · book {d.book}</span>
      </div>
      <table className="tbl"><thead><tr><th>#</th><th>Gate</th><th>Result</th><th>Values</th></tr></thead>
        <tbody>{d.gates.map((g, i) => <tr key={g.gate}><td className="dim">{i + 1}</td><td>{g.gate}</td><td><StatusBadge tone={g.result === 'PASS' ? 'green' : g.result === 'FAIL' ? 'red' : 'dim'}>{g.result}</StatusBadge></td><td style={{ whiteSpace: 'normal' }}>{JSON.stringify(g.values)}</td></tr>)}</tbody></table>
      {d.vogReasons.length > 0 && <div style={{ marginTop: 10 }}><div className="label">VOG reasons</div>{d.vogReasons.map((r) => <div key={r} className="mono amber">• {r}</div>)}</div>}
      <div style={{ marginTop: 10 }}><div className="label">Indicator values</div><pre className="mono dim" style={{ whiteSpace: 'pre-wrap' }}>{JSON.stringify(d.indicators, (_, v) => (typeof v === 'number' ? Number(v.toFixed(4)) : v), 1)}</pre></div>
      <div className="dim">Mock decision time: {d.traceUs.total ?? '—'} µs (JavaScript). Phase 2 budget: ≤ 15 µs for rules + VOG + risk.</div>
    </Drawer>
  )
}

export function AlertsInbox() {
  const open = useUi((s) => s.inboxOpen), set = useUi((s) => s.set)
  const alerts = useTopic<AlertView[]>(open ? 'alerts' : null)
  if (!open) return null
  return (
    <Drawer title="Alerts inbox" onClose={() => set({ inboxOpen: false })} testId="alerts-inbox">
      <div className="dim" style={{ marginBottom: 8 }}>Created from committed events only; delivery is simulated — MOCK, nothing is sent.</div>
      {(alerts ?? []).slice(0, 80).map((a) => (
        <div key={a.alertId} className="card flat" style={{ marginBottom: 6, padding: 8, opacity: a.acked ? 0.55 : 1 }}>
          <div className="row"><StatusBadge tone={a.severity === 'CRITICAL' ? 'red' : a.severity === 'WARNING' ? 'amber' : 'cyan'}>{a.severity}</StatusBadge><span className="mono gold">{a.key}</span>{a.dry && <span className="badge amber">🧪 DRY RUN</span>}<span className="grow" /><span className="dim mono">{etTime(a.ts)}</span>{!a.acked && <Btn size="sm" onClick={() => run('alert_ack', { alert_id: a.alertId })}>Ack</Btn>}</div>
          <div style={{ marginTop: 4 }}>{a.text}</div>
          <div className="row wrap" style={{ marginTop: 4 }}>{a.deliveries.map((d) => <span key={d.channel} className={`badge ${d.status === 'FAILED_PERMANENT' ? 'red' : d.status === 'SENT_TO_PROVIDER' ? 'green' : 'amber'}`}>{d.channel}: {d.status}{d.attempts > 1 ? ` ×${d.attempts}` : ''}</span>)}</div>
        </div>
      ))}
    </Drawer>
  )
}

export function EventsDrawer() {
  const open = useUi((s) => s.eventsOpen), set = useUi((s) => s.set)
  const ev = useTopic<{ seq: number; ts: number; stream: string; type: string; text: string }[]>(open ? 'events' : null)
  if (!open) return null
  return (
    <Drawer title="Event stream (journal)" onClose={() => set({ eventsOpen: false })} testId="events-drawer">
      <table className="tbl"><thead><tr><th>Seq</th><th>Time</th><th>Stream</th><th>Event</th></tr></thead>
        <tbody>{(ev ?? []).map((e) => <tr key={e.seq}><td className="dim">{e.seq}</td><td>{etTime(e.ts)}</td><td className="dim" style={{ maxWidth: 140, overflow: 'hidden', textOverflow: 'ellipsis' }}>{e.stream}</td><td style={{ whiteSpace: 'normal', fontFamily: 'var(--font-ui)' }}>{e.text}</td></tr>)}</tbody></table>
    </Drawer>
  )
}

export function ScenarioPlayer() {
  const open = useUi((s) => s.scenarioOpen), set = useUi((s) => s.set)
  const sys = useSystem()
  if (!open) return null
  return (
    <Drawer title="Scenario player (mock)" onClose={() => set({ scenarioOpen: false })} testId="scenario-player">
      <div className="row wrap" style={{ marginBottom: 10 }}>
        <span className="label">Speed</span>
        {[1, 10, 60].map((s) => <Btn key={s} size="sm" tone={sys?.speed === s ? 'gold' : undefined} onClick={() => run('set_speed', { speed: s })}>{s}×</Btn>)}
        <Btn size="sm" tone={sys?.paused ? 'gold' : undefined} onClick={() => run('pause', { paused: !sys?.paused })} testId="pause-btn">{sys?.paused ? '▶ Resume' : '⏸ Pause'}</Btn>
        <Btn size="sm" onClick={() => run('step', { ms: 1000 })}>Step 1 s</Btn>
        <Btn size="sm" onClick={() => run('step', { ms: 60000 })}>Step 1 m</Btn>
      </div>
      <div className="dim" style={{ marginBottom: 8 }}>Deterministic: the same scenario always produces the same events (REQ-MOCK-003). Loading a scenario restarts the mock engine.</div>
      <table className="tbl"><thead><tr><th>Scenario</th><th>What it proves</th><th /></tr></thead>
        <tbody>{SCENARIO_ORDER.map((id) => { const s = SCENARIOS[id]!; return (
          <tr key={id} style={sys?.scenario === id ? { background: 'rgba(201,168,76,0.07)' } : undefined}>
            <td style={{ whiteSpace: 'normal', maxWidth: 190 }}><div className="mono gold" style={{ fontSize: 10 }}>{id}</div><div style={{ fontFamily: 'var(--font-ui)' }}>{s.title}</div></td>
            <td style={{ whiteSpace: 'normal', fontFamily: 'var(--font-ui)' }} className="muted">{s.what}</td>
            <td><Btn size="sm" tone="gold" onClick={() => loadScenario(id)} testId={`load-${id}`}>Load</Btn></td>
          </tr>) })}</tbody></table>
    </Drawer>
  )
}

/** Option chart modal (REQ-UI-016): opened by every 👁 button. */
export function OptionChartModal() {
  const contract = useUi((s) => s.chartContract), set = useUi((s) => s.set)
  const [tf, setTf] = useState<'2m' | '5m' | '15m'>('2m')
  const [ov, setOv] = useState({ ha: true, ema: true, sma18: true, moxy: true })
  const bars = useTopic<BarsView>(contract ? `bars:${contract}:${tf}` : null)
  const sym = contract?.split(':')[0] ?? null
  const chain = useTopic<ChainView | null>(sym ? `chain:${sym}` : null)
  const opts = useMemo(() => ({ ha: ov.ha, emas: ov.ema ? [{ n: 8, color: '#22d3ee' }, { n: 21, color: '#f472b6' }, { n: 50, color: '#a3e635' }] : [], sma18: ov.sma18, moxy: ov.moxy, originShading: true, height: 380 }), [ov])
  if (!contract) return null
  const row = chain?.rows.find((r) => r.call.contract === contract || r.put.contract === contract)
  const q = row ? (row.call.contract === contract ? row.call : row.put) : null
  const list = bars?.bars ?? []
  const lastBar = list[list.length - 1]
  return (
    <Modal title={`Option chart · ${contractShort(contract)}`} onClose={() => set({ chartContract: null })} testId="option-chart" width={760}>
      <div className="row wrap" style={{ marginBottom: 8 }}>
        <Seg label="Timeframe" value={tf} onChange={setTf} options={[{ v: '2m', label: '2m' }, { v: '5m', label: '5m' }, { v: '15m', label: '15m' }]} />
        {([['ha', 'HA'], ['ema', 'EMA 8/21/50'], ['sma18', 'SMA18'], ['moxy', 'MOXY']] as const).map(([k, l]) => <button key={k} type="button" className={`btn sm ${ov[k] ? 'gold' : ''}`} aria-pressed={ov[k]} onClick={() => setOv((o) => ({ ...o, [k]: !o[k] }))}>{l}</button>)}
        <span className="grow" />
        {q && <span className="mono">B {q.bid} · A {q.ask} · M {q.mid} · Δ {Math.abs(q.delta).toFixed(2)}</span>}
      </div>
      <CandleChart bars={list} opts={opts} label={`${contract} ${tf} candles`} testId="option-chart-canvas" />
      <div className="row wrap" style={{ marginTop: 6 }}>
        <StatusBadge tone={list.length >= 200 ? 'green' : list.length >= 60 ? 'amber' : 'red'}>{list.length >= 200 ? 'VOG READY' : list.length >= 60 ? 'MOXY WARM' : 'WARMING'} · {list.length} bars</StatusBadge>
        {lastBar && <span className="mono dim">O {lastBar.o.toFixed(2)} H {lastBar.h.toFixed(2)} L {lastBar.l.toFixed(2)} C {lastBar.c.toFixed(2)}</span>}
        <span className="grow" /><span className="dim">Shaded bars are vendor history; clear bars are live.</span>
      </div>
    </Modal>
  )
}

export { DiagnosticsDrawer } from '../pages/dashboard/Diagnostics'
