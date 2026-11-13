import { useState, type ReactNode } from 'react'
import { getClient, useLinkStatus, useTopic } from '../client'
import type { CommandResult, ModeView } from '../contract/live'
import { Btn, Chip, etTime, toast } from '../dna/components'
import { PAGES, useUi } from './store'

export function useMode() { return useTopic<ModeView>('mode') }
export interface SystemView { now: number; startMs: number; focus: string; speed: number; paused: boolean; scenario: string; scenarioTitle: string; source: string; platform: string }
export function useSystem() { return useTopic<SystemView>('system') }

export async function run(name: string, body: Record<string, unknown> = {}, okMsg?: string): Promise<CommandResult> {
  const r = await getClient().command(name, body)
  if (r.ok) { if (okMsg) toast('ok', okMsg) }
  else toast('err', `${r.reason_code}: ${r.message}`)
  return r
}

export function Sidebar() {
  const page = useUi((s) => s.page), setPage = useUi((s) => s.setPage)
  return (
    <aside className="sidebar" aria-label="Main navigation">
      <button type="button" className="brand-btn" onClick={() => setPage('dashboard')} title="Intellect — Dashboard">
        <span className="brand-bars"><i className="g" /><i className="r" /></span>
        <span className="brand-name">INTELLECT</span>
      </button>
      <nav className="col" style={{ gap: 3 }}>
        {PAGES.map((p) => (
          <button key={p.key} type="button" className={`nav ${page === p.key ? 'active' : ''}`} onClick={() => setPage(p.key)} aria-current={page === p.key ? 'page' : undefined} data-testid={`nav-${p.key}`}>
            <span className="nav-icon" aria-hidden="true">{p.icon}</span>
            <span className="nav-label">{p.label}</span>
          </button>
        ))}
      </nav>
      <div className="grow" />
      <button type="button" className="version-chip" title="What's new in 2.0.0-proto.1" onClick={() => toast('info', "What's new: Phase 1 prototype — 7 pages on mock data, deterministic scenarios, generated config.")}>v2.0 proto</button>
      <div className="stamp" title="Product crafted by Veera · Intellect Finance Lab"><span>Veera</span></div>
    </aside>
  )
}

export function envPill(m: ModeView | undefined) {
  if (!m) return { text: '…', color: '#64748b' }
  const dry = m.dryRun[m.environment]
  const live = m.environment === 'live'
  return { text: `${live ? 'LIVE' : 'PAPER'}${dry ? ' · DRY RUN' : ''}`, color: dry ? '#eab308' : live ? '#ef4444' : '#3b82f6', dry, live }
}

/** Environment pill, Online, Dry Run status + toggle, Restart, Shutdown, Sign out (REQ-UI-003). */
export function SystemControlBar() {
  const mode = useMode()
  const link = useLinkStatus()
  const logout = useUi((s) => s.logout)
  const [confirm, setConfirm] = useState<null | 'golive' | 'restart' | 'shutdown'>(null)
  const pill = envPill(mode)
  const online = link === 'live'
  const env = mode?.environment ?? 'paper'
  return (
    <div className="sysbar" data-testid="system-control-bar">
      <span className="chip" data-testid="env-pill"><span className="dot" style={{ color: pill.color, boxShadow: `0 0 6px ${pill.color}` }} />{pill.text}
        <span style={{ width: 1, height: 11, background: '#334155', margin: '0 3px' }} />
        <span className={`dot ${online ? 'pulse' : ''}`} style={{ color: online ? '#22c55e' : '#ef4444' }} /><span className="muted" style={{ fontSize: 9 }}>{online ? 'Online' : link === 'stale' ? 'Stale' : 'Connecting'}</span>
      </span>
      {pill.dry ? (
        <>
          <Chip tone="warn" testId="dry-chip">🛡 DRY RUN ACTIVE</Chip>
          <Btn tone="red" size="sm" testId="go-live" onClick={() => setConfirm('golive')} title="Disable Dry Run — automated entries reach the broker">🔴 Go Live</Btn>
        </>
      ) : (
        <>
          <Chip tone="offline" pulse testId="live-chip">🔴 {pill.live ? 'LIVE' : 'PAPER'} — REAL ORDERS</Chip>
          <Btn tone="gold" size="sm" testId="enable-dry" onClick={() => run('set_dry_run', { environment: env, enabled: true }, 'Dry Run enabled — automated entries simulated')}>🛡 Enable Dry Run</Btn>
        </>
      )}
      <Btn size="sm" tone="blue" onClick={() => setConfirm('restart')} title="Restart engine">↻</Btn>
      <Btn size="sm" tone="red" onClick={() => setConfirm('shutdown')} title="Shutdown engine">⏻</Btn>
      <Btn size="sm" onClick={logout} title="Sign out">Sign out</Btn>
      {confirm === 'golive' && (
        <ConfirmBox title={env === 'live' ? 'Go live — real money' : 'Disable Dry Run'} onCancel={() => setConfirm(null)}
          onOk={async () => { await run('set_dry_run', { environment: env, enabled: false, confirm: true }, 'Dry Run disabled — automated entries go to the broker'); setConfirm(null) }}
          text={env === 'live' ? 'Automated entries will place REAL orders with real money. Protection and manual orders are unchanged.' : 'Automated entries will reach the paper broker account instead of the SimBroker DRY book.'} />
      )}
      {confirm === 'restart' && (
        <ConfirmBox title="Restart engine" onCancel={() => setConfirm(null)} okText="Restart (confirm open positions)"
          onOk={async () => { await run('restart', { confirm_open_positions: true }, 'Restart: Stopping → Waiting → Warming → Ready (simulated)'); setConfirm(null) }}
          text="Restart is blocked during regular trading hours unless you confirm open positions (REQ-API-007). Protection resumes after SYNCING." />
      )}
      {confirm === 'shutdown' && <ConfirmBox title="Shutdown" onCancel={() => setConfirm(null)} onOk={() => { toast('info', 'MOCK — shutdown not performed in the prototype'); setConfirm(null) }} text="The engine service would stop. Broker-side protective orders remain at the broker." />}
    </div>
  )
}

export function ConfirmBox({ title, text, onOk, onCancel, okText = 'Confirm' }: { title: string; text: ReactNode; onOk: () => void; onCancel: () => void; okText?: string }) {
  return (
    <div className="backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onCancel() }}>
      <div className="modal" role="alertdialog" aria-label={title} style={{ maxWidth: 440 }}>
        <div className="modal-title">{title}</div>
        <div className="muted" style={{ fontSize: 12, lineHeight: 1.5, marginBottom: 14 }}>{text}</div>
        <div className="row" style={{ justifyContent: 'flex-end' }}>
          <Btn onClick={onCancel}>Cancel</Btn>
          <Btn tone="gold" onClick={onOk} testId="confirm-ok">{okText}</Btn>
        </div>
      </div>
    </div>
  )
}

export function PageHeader({ title, children }: { title: string; children?: ReactNode }) {
  const mode = useMode()
  const sys = useSystem()
  const set = useUi((s) => s.set)
  const alerts = useTopic<{ acked: boolean; severity: string }[]>('alerts')
  const unacked = (alerts ?? []).filter((a) => !a.acked).length
  return (
    <header className="page-header">
      <div className="brand"><span className="brand-bars sm"><i className="g" /><i className="r" /></span><div><div className="brand-name">INTELLECT</div><div className="brand-sub">FINANCE LAB</div></div></div>
      <h1>{title}<span className="env-badge" style={{ background: mode?.environment === 'live' ? '#c9a84c' : '#22c55e' }}>{(mode?.environment ?? 'paper').toUpperCase()}</span></h1>
      <div className="row wrap grow">{children}</div>
      {sys && <span className="chip mono" title="Simulated exchange time (ET)">🕒 {etTime(sys.now)} ET</span>}
      <Btn size="sm" tone={unacked ? 'gold' : undefined} onClick={() => set({ inboxOpen: true })} testId="inbox-btn" title="Alerts inbox">🔔 {unacked}</Btn>
      <SystemControlBar />
    </header>
  )
}

export function SimBanner() {
  const sys = useSystem()
  const set = useUi((s) => s.set)
  return (
    <div className="sim-banner" data-testid="sim-banner" role="note">
      SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT
      <span className="dim" style={{ marginLeft: 12 }}>{getClient().source.toUpperCase()} · {sys?.scenarioTitle ?? ''}</span>
      <button type="button" className="btn sm gold" style={{ marginLeft: 10 }} onClick={() => set({ scenarioOpen: true })} data-testid="scenario-btn">▶ Scenarios</button>
      <button type="button" className="btn sm" style={{ marginLeft: 4 }} onClick={() => set({ eventsOpen: true })} data-testid="events-btn">≡ Events</button>
    </div>
  )
}

export function ConnectionBanner() {
  const link = useLinkStatus()
  const sys = useSystem()
  if (link !== 'stale') return null
  return <div className="conn-banner" role="alert">⟳ Connection to Intellect engine lost — data frozen since {sys ? etTime(sys.now) : '—'} ET. This is the engine link, not the broker.</div>
}

export const navigate = (p: Parameters<ReturnType<typeof useUi.getState>['setPage']>[0]) => useUi.getState().setPage(p)
export { PAGES }
