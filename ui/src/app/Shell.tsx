import { useState, type ReactNode } from 'react'
import { Bell, BriefcaseBusiness, CircleDollarSign, Crosshair, LayoutDashboard, ListChecks, LogOut, NotebookText, Power, RotateCw, Settings2, Shield, ShieldOff, Split, Zap, type LucideIcon } from 'lucide-react'
import { getClient, useLinkStatus, useTopic } from '../client'
import type { CommandResult, ModeView } from '../contract/live'
import { Btn, etTime, toast } from '../dna/components'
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

const NAV_ICON: Record<string, LucideIcon> = { dashboard: LayoutDashboard, manual: Zap, positions: ListChecks, spreads: Split, portfolio: BriefcaseBusiness, wealth: CircleDollarSign, tracking: Crosshair, logs: NotebookText, config: Settings2 }

export function Sidebar() {
  const page = useUi((s) => s.page), setPage = useUi((s) => s.setPage)
  return (
    <aside className="sidebar" aria-label="Main navigation">
      <button type="button" className="brand-btn" onClick={() => setPage('dashboard')} title="Intellect — Dashboard">
        <span className="brand-bars"><i className="g" /><i className="r" /></span>
      </button>
      <nav className="col" style={{ gap: 4 }}>
        {PAGES.map((p) => { const I = NAV_ICON[p.key] ?? LayoutDashboard; return (
          <button key={p.key} type="button" className={`nav ${page === p.key ? 'active' : ''}`} onClick={() => setPage(p.key)} aria-current={page === p.key ? 'page' : undefined} data-testid={`nav-${p.key}`}>
            <span className="nav-icon" aria-hidden="true"><I size={19} strokeWidth={1.8} /></span>
            <span className="nav-label">{p.label}</span>
          </button>) })}
      </nav>
      <div className="grow" />
      <button type="button" className="version-chip" title="What's new in 2.0.0-proto.2" onClick={() => toast('info', "What's new: redesigned DNA v2, single top bar, 9 pages on mock data.")}>v2.0</button>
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

/** The one global bar: environment, engine link, Dry Run, alerts, clock and session (REQ-UI-003). */
export function TopBar() {
  const mode = useMode()
  const sys = useSystem()
  const link = useLinkStatus()
  const logout = useUi((s) => s.logout), set = useUi((s) => s.set)
  const page = useUi((s) => s.page)
  const alerts = useTopic<{ acked: boolean; severity: string }[]>('alerts')
  const unacked = (alerts ?? []).filter((a) => !a.acked && a.severity !== 'INFO').length
  const [confirm, setConfirm] = useState<null | 'golive' | 'restart' | 'shutdown'>(null)
  const pill = envPill(mode)
  const online = link === 'live'
  const env = mode?.environment ?? 'paper'
  const label = PAGES.find((p) => p.key === page)?.label ?? ''
  return (
    <div className="topbar" data-testid="system-control-bar">
      <div className="crumb"><span className="brand-bars sm"><i className="g" /><i className="r" /></span><span className="wordmark" style={{ fontSize: 13, letterSpacing: 4 }}>INTELLECT</span><span className="dim">/</span><b className="mono" style={{ letterSpacing: 0.5 }}>{label}</b></div>
      <span className="grow" />
      {sys && <span className="dim num" title="Exchange time (ET)" style={{ fontSize: 12.5, fontWeight: 600 }}>{etTime(sys.now)} ET</span>}
      <div className="status-group" data-testid="env-pill">
        <span style={{ color: pill.color }}><span className="dot" />{(mode?.environment ?? 'paper').toUpperCase()}</span>
        <span className="sep" />
        <span style={{ color: online ? 'var(--green)' : 'var(--red)' }}><span className={`dot ${online ? '' : 'pulse'}`} />{online ? 'Engine online' : link === 'stale' ? 'Engine stale' : 'Connecting'}</span>
        <span className="sep" />
        {pill.dry
          ? <span style={{ color: 'var(--amber)' }} data-testid="dry-chip"><Shield size={13} /> Dry Run</span>
          : <span style={{ color: pill.live ? 'var(--red)' : 'var(--text)' }} data-testid="live-chip"><ShieldOff size={13} /> Real orders</span>}
      </div>
      {pill.dry
        ? <Btn size="sm" tone="red" testId="go-live" onClick={() => setConfirm('golive')} title="Disable Dry Run — automated entries reach the broker">Go live</Btn>
        : <Btn size="sm" testId="enable-dry" onClick={() => run('set_dry_run', { environment: env, enabled: true }, 'Dry Run enabled — automated entries simulated')}><Shield size={13} /> Dry Run</Btn>}
      <button type="button" className="btn sm" style={{ position: 'relative' }} onClick={() => set({ inboxOpen: true })} data-testid="inbox-btn" title="Alerts" aria-label={`Alerts, ${unacked} need attention`}>
        <Bell size={14} />{unacked > 0 && <span className="badge amber" style={{ height: 17, padding: '0 5px' }}>{unacked}</span>}
      </button>
      <Btn size="sm" onClick={() => setConfirm('restart')} title="Restart engine"><RotateCw size={14} /></Btn>
      <Btn size="sm" onClick={() => setConfirm('shutdown')} title="Shutdown engine"><Power size={14} /></Btn>
      <Btn size="sm" onClick={logout} title="Sign out"><LogOut size={14} /></Btn>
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
          <Btn tone="primary" onClick={onOk} testId="confirm-ok">{okText}</Btn>
        </div>
      </div>
    </div>
  )
}

/** Page title and page-specific chips. Global status lives once, in the TopBar (shell rule 9). */
export function PageHeader({ title, subtitle, children }: { title: string; subtitle?: string; children?: ReactNode }) {
  return (
    <header className="page-header">
      <h1>{title}</h1>
      {subtitle && <span className="subtitle">{subtitle}</span>}
      <div className="row wrap grow">{children}</div>
    </header>
  )
}

export function SimBanner() {
  const sys = useSystem()
  const set = useUi((s) => s.set)
  return (
    <div className="sim-banner" data-testid="sim-banner" role="note">
      SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT
      <span style={{ opacity: 0.7, fontWeight: 600 }}>{getClient().source.toUpperCase()} · {sys?.scenarioTitle ?? ''}</span>
      <span className="grow" />
      <button type="button" className="btn sm" onClick={() => set({ scenarioOpen: true })} data-testid="scenario-btn">▶ Scenarios</button>
      <button type="button" className="btn sm" onClick={() => set({ eventsOpen: true })} data-testid="events-btn">Events</button>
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
