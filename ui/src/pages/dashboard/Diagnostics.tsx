// Dashboard Diagnostics drawer (docs/ui/wireframes/dashboard.md, REQ-UI-014)
import { useEffect } from 'react'
import { useTopic } from '../../client'
import { VENUE_LABEL } from '../../contract/instrument'
import type { HealthView, VenueView } from '../../contract/live'
import { run, useSystem } from '../../app/Shell'
import { useUi } from '../../app/store'
import { Bar, Btn, hms, SectionCard, Sparkline, StatusBadge } from '../../dna/components'

export const toneOf = (s: string) => (s === 'ok' || s === 'PASS' || s === 'READY' || s === 'LIVE' ? 'green' : s === 'warn' || s === 'WARN' || s === 'STALE' || s === 'DEGRADED' || s === 'SYNCING' || s === 'RECOVERING' || s === 'WARMING' ? 'amber' : s === 'NOT_LINKED' ? 'dim' : 'red') as 'green' | 'amber' | 'red' | 'dim'

export function DiagnosticsDrawer() {
  const open = useUi((s) => s.diagnosticsOpen), set = useUi((s) => s.set)
  const h = useTopic<HealthView>(open ? 'health' : null)
  const venues = useTopic<VenueView[]>(open ? 'venues' : null)
  const sys = useSystem()
  useEffect(() => {
    if (!open) return
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') set({ diagnosticsOpen: false }) }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [open, set])
  if (!open) return null
  return (
    <aside className="drawer" role="dialog" aria-label="Diagnostics" data-testid="diagnostics" style={{ width: 'min(1100px, 92vw)' }}>
      <div className="row" style={{ marginBottom: 10 }}><span className="card-title">Diagnostics</span><span className="card-rule" /><Btn size="sm" onClick={() => set({ diagnosticsOpen: false })} title="Close (Esc)">✕</Btn></div>
      {!h ? <div className="empty">Engine starting…</div> : (
        <div className="grid" style={{ gridTemplateColumns: 'repeat(12, 1fr)' }}>
          <SectionCard title="Engine" style={{ gridColumn: 'span 12' }} testId="engine-panel">
            <div className="row wrap" style={{ gap: 18 }}>
              <span>Mode <b className="gold">{sys?.platform}</b></span><span>Uptime <b className="mono">{hms(h.uptimeS)}</b></span>
              <span>Journal seq <b className="mono">{h.journalSeq.toLocaleString()}</b></span><span>fsync lag <b className="mono">{h.fsyncLagMs} ms</b></span>
              <span>Version <b className="mono">{h.version}</b></span><span>Source <b className="amber">{sys?.source?.toUpperCase()}</b></span>
              <span>Focus <b className="mono">{sys?.focus}</b></span>
              <span className="grow" />
              <Btn size="sm" tone="gold" onClick={() => set({ scenarioOpen: true, diagnosticsOpen: false })}>▶ Scenario player</Btn>
            </div>
          </SectionCard>
          <SectionCard title="Brokers" style={{ gridColumn: 'span 12' }} testId="brokers-panel">
            <div className="grid" style={{ gridTemplateColumns: 'repeat(4, 1fr)' }}>
              {(venues ?? []).map((v) => (
                <div key={v.venue} className="card flat" style={{ padding: 8 }}>
                  <div className="row"><b>{VENUE_LABEL[v.venue]}</b>{v.roles.map((r) => <span key={r} className="badge cyan">{r}</span>)}<span className="grow" /><StatusBadge tone={toneOf(v.state)}>{v.state.replace('_', ' ')}</StatusBadge></div>
                  <div className="kv" style={{ marginTop: 6 }}>
                    <span>Account</span><span>{v.accounts[0] ? `····${v.accounts[0].account.slice(-4)}` : '—'}</span>
                    <span>Heartbeat</span><span>{v.lastHeartbeatMs ? `${v.lastHeartbeatMs} ms` : '—'}</span>
                    <span>Ack p50 / p99</span><span>{v.latency.ackP50 ? `${v.latency.ackP50} / ${v.latency.ackP99} ms` : '—'}</span>
                    <span>Venue class</span><span>{v.state === 'NOT_LINKED' ? '—' : `${v.latency.class} (simulated)`}</span>
                    <span>Native combo</span><span>{v.state === 'NOT_LINKED' ? '—' : v.combo ? 'yes' : 'no'}</span>
                  </div>
                  {v.state !== 'NOT_LINKED' && <div className="row" style={{ marginTop: 6 }}>
                    <Btn size="sm" tone={v.state === 'DOWN' ? 'green' : 'red'} onClick={() => run(v.state === 'DOWN' ? 'venue_connect' : 'venue_disconnect', { venue: v.venue })} testId={`venue-toggle-${v.venue}`}>{v.state === 'DOWN' ? 'Reconnect' : 'Simulate disconnect'}</Btn>
                  </div>}
                </div>
              ))}
            </div>
          </SectionCard>
          <SectionCard title="Feeds & prices" style={{ gridColumn: 'span 5' }} testId="feeds-panel">
            <table className="tbl"><thead><tr><th>Symbol</th><th className="r">Price</th><th className="r">Age</th><th>Quality</th><th>60 m</th></tr></thead>
              <tbody>{h.feeds.map((f) => <tr key={f.symbol}><td className="gold">{f.symbol}</td><td className="r">{Number(f.px).toLocaleString('en-US', { minimumFractionDigits: 2 })}</td><td className="r">{(f.ageMs / 1000).toFixed(1)}s</td><td><StatusBadge tone={toneOf(f.quality)}>{f.quality}</StatusBadge></td><td><Sparkline data={f.spark} /></td></tr>)}</tbody></table>
          </SectionCard>
          <SectionCard title="Invariants" style={{ gridColumn: 'span 7' }} testId="invariants-panel" right={<span className="dim">tiers HALT · SCOPE · REPORT · HEAL</span>}>
            <table className="tbl"><thead><tr><th>Invariant</th><th className="r">Value</th><th className="r">Target</th><th>Tier</th><th>Status</th></tr></thead>
              <tbody>{h.invariants.map((i) => <tr key={i.name}><td>{i.name}</td><td className="r">{i.value}</td><td className="r dim">{i.target}</td><td><span className="badge dim">{i.tier}</span></td><td><StatusBadge tone={toneOf(i.status)}>{i.status.toUpperCase()}</StatusBadge></td></tr>)}</tbody></table>
          </SectionCard>
          <SectionCard title="Latency budget (Phase 2 engine)" style={{ gridColumn: 'span 7' }} testId="latency-panel" right={<span className="dim">internal · every venue class</span>}>
            <table className="tbl"><thead><tr><th>Stage</th><th className="r">p50</th><th className="r">p99</th><th className="r">p99.9</th><th style={{ width: 140 }}>p99 vs 100 µs</th></tr></thead>
              <tbody>{h.latency.map((l) => <tr key={l.stage}><td style={l.stage.includes('→') ? { color: 'var(--gold)', fontWeight: 700 } : undefined}>{l.stage}</td><td className="r">{l.p50} {l.unit}</td><td className="r">{l.p99} {l.unit}</td><td className="r">{l.p999} {l.unit}</td><td><Bar value={l.p99} max={100} color={l.p99 >= 100 ? 'var(--amber)' : 'var(--green)'} /></td></tr>)}</tbody></table>
            <div className="dim" style={{ marginTop: 6 }}>{h.mockNote} Mock engine decision time: p50 {h.engineLatencyUs.p50} µs · p99 {h.engineLatencyUs.p99} µs over {h.engineLatencyUs.samples} decisions. Broker legs (class A) are measured per venue and never claimed.</div>
          </SectionCard>
          <SectionCard title="Chain & bars" style={{ gridColumn: 'span 5' }} testId="chain-panel">
            <div className="kv"><span>Subscribed contracts ({sys?.focus})</span><span>{h.chain.subscribed}</span><span>VOG-ready (≥ 200 bars)</span><span>{h.chain.vogReady}/{h.chain.total}</span><span>Moxy-warm (≥ 60 bars)</span><span>{h.chain.moxyWarm}/{h.chain.total}</span><span>5-session history</span><span>{h.chain.fullHistory}/{h.chain.total}</span></div>
            <div style={{ marginTop: 8 }}><Bar value={h.chain.vogReady} max={h.chain.total} color="var(--green)" /></div>
          </SectionCard>
          <SectionCard title="Alerts delivery" style={{ gridColumn: 'span 4' }} testId="alerts-panel" right={<span className="dim">MOCK — not sent</span>}>
            <table className="tbl"><thead><tr><th>Lane</th><th className="r">Backlog</th><th className="r">Sent</th><th className="r">Failed</th><th className="r">Suppressed</th></tr></thead>
              <tbody>{h.alerts.map((a) => <tr key={a.lane}><td>{a.lane}</td><td className="r">{a.backlog}</td><td className="r">{a.sent}</td><td className="r red">{a.failed || ''}</td><td className="r">{a.suppressed || ''}</td></tr>)}</tbody></table>
          </SectionCard>
          <SectionCard title="Storage" style={{ gridColumn: 'span 3' }} testId="storage-panel">
            <div className="kv"><span>Disk free</span><span>{h.storage.diskFreeGb} GB</span><span>Journal</span><span>{h.storage.journalMb.toFixed(2)} MB</span><span>state.db</span><span>{h.storage.stateDbMb} MB</span><span>Last backup</span><span>{h.storage.lastBackup}</span></div>
          </SectionCard>
          <SectionCard title="Doctor" style={{ gridColumn: 'span 5' }} testId="doctor-panel" right={<Btn size="sm" onClick={() => run('step', { ms: 0 }, 'Doctor: all checks re-run (mock)')}>Run</Btn>}>
            <table className="tbl"><tbody>{h.doctor.map((d) => <tr key={d.check}><td>{d.check}</td><td><StatusBadge tone={toneOf(d.result)}>{d.result}</StatusBadge></td><td className="dim">{d.detail}</td></tr>)}</tbody></table>
          </SectionCard>
        </div>
      )}
    </aside>
  )
}
