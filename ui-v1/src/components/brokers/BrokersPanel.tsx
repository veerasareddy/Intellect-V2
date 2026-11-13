/**
 * BrokersPanel — connect accounts, choose the engine's data and trade brokers.
 *
 * Every value on screen comes from GET /api/brokers (BrokerConnectionService).
 * Each card shows ONE status, the account, its balance, a Simulator/Live switch
 * and ONE primary action. Nothing here decides anything: refusals come back
 * from the backend with a named reason and are shown as-is.
 *
 * Visual language: the Intellect console theme — SF Mono, gold accents,
 * `config-panel-card` surfaces, uppercase gold section labels.
 * Design: docs/specs/2026-10-29-broker-connections-design.md
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import {
  type BrokerName, type BrokerStatus, type EngineRoles,
  connectBroker, errorText, fetchBrokers, formatMoney, linkSchwabApp, linkTradier, onBrokersChanged,
  removeBroker, restartPlatform, saveTastytradeToken, setBrokerMode, setEngineRoles, startSchwabSignin,
} from '../../services/brokersApi'
import { useActivePageEffect } from '../../hooks/usePageActive'

type Toast = (tone: 'ok' | 'err', msg: string) => void

// Intellect console tokens (match theme/globals.css config surfaces).
const T = {
  gold: '#c9a84c', goldLight: '#e8d48b', goldMuted: '#8b7a3a',
  goldBg: 'rgba(201,168,76,0.10)', goldBorder: 'rgba(201,168,76,0.35)', goldGlow: 'rgba(201,168,76,0.22)',
  panel: 'linear-gradient(135deg, #0d1525 0%, #111827 100%)',
  field: '#08111d', line: '#1e293b', lineSoft: '#243248',
  text: '#e2e8f0', sub: '#94a3b8', dim: '#64748b', faint: '#475569',
  green: '#4ade80', amber: '#fbbf24', red: '#f87171', blue: '#7dd3fc',
  mono: "'SF Mono', 'Fira Code', 'Consolas', monospace",
}

const ORDER: BrokerName[] = ['ibkr', 'tastytrade', 'tradier', 'schwab']
const DATA_SOURCES: BrokerName[] = ['ibkr', 'tastytrade']

// What each broker is for — so a user knows which one to connect.
const BRAND: Record<BrokerName, { mark: string; color: string; trades: string[]; note: string }> = {
  ibkr:       { mark: 'IB', color: '#ef4444', trades: ['ES', 'NQ', 'SPX', 'SPY', 'QQQ', 'IWM'], note: 'via TWS / IB Gateway' },
  tastytrade: { mark: 'TT', color: '#22c55e', trades: ['ES', 'NQ', 'SPX', 'SPY', 'QQQ', 'IWM'], note: 'DXFeed market data' },
  tradier:    { mark: 'TR', color: '#3b82f6', trades: ['SPX', 'SPY', 'QQQ', 'IWM'], note: 'no futures' },
  schwab:     { mark: 'CS', color: '#f59e0b', trades: ['SPX', 'SPY', 'QQQ', 'IWM'], note: 'sign in every 7 days' },
}

// Hover lift and the "just connected" glow — scoped class names.
const PANEL_CSS = `
.ifl-broker-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px; }
@media (max-width: 1100px) { .ifl-broker-grid { grid-template-columns: minmax(0, 1fr); } }
.ifl-broker-card { transition: transform .18s ease, box-shadow .18s ease, border-color .18s ease; }
.ifl-broker-card:hover { transform: translateY(-2px); box-shadow: 0 10px 28px rgba(0,0,0,.35), 0 0 0 1px rgba(201,168,76,.18); }
.ifl-broker-card.ifl-just-connected { animation: iflConnected 2.4s ease-out 1; }
@keyframes iflConnected {
  0%   { box-shadow: 0 0 0 0 rgba(74,222,128,.0); border-color: rgba(74,222,128,.9); }
  15%  { box-shadow: 0 0 0 4px rgba(74,222,128,.25), 0 0 32px rgba(74,222,128,.35); }
  100% { box-shadow: 0 0 0 0 rgba(74,222,128,0); }
}
.ifl-pulse { animation: iflPulse 1.8s ease-in-out infinite; }
@keyframes iflPulse { 0%,100% { opacity: 1 } 50% { opacity: .35 } }
.ifl-skeleton { background: linear-gradient(90deg,#0d1525 0%,#152033 50%,#0d1525 100%); background-size: 200% 100%; animation: iflShimmer 1.4s linear infinite; }
@keyframes iflShimmer { 0% { background-position: 200% 0 } 100% { background-position: -200% 0 } }
`

export function BrokersPanel({ showToast, onNavigateSection }: {
  showToast: Toast
  onNavigateSection?: (section: string) => void
}) {
  const [brokers, setBrokers] = useState<BrokerStatus[]>([])
  const [engine, setEngine] = useState<EngineRoles | null>(null)
  const [loadError, setLoadError] = useState('')
  const [busy, setBusy] = useState<string>('')   // broker name or 'roles' while a call runs
  const [updatedAt, setUpdatedAt] = useState<number | null>(null)
  const mounted = useRef(true)

  const load = useCallback(async () => {
    const r = await fetchBrokers()
    if (!mounted.current) return
    if (r.ok) {
      setBrokers(r.data.brokers)
      setEngine(r.data.engine)
      setLoadError('')
      setUpdatedAt(Date.now())
    } else {
      setLoadError(r.status === 404
        ? 'The platform needs a restart to finish updating the Brokers page.'
        : errorText(r))
    }
  }, [])

  // Poll every 5 s while this page is visible (paused when hidden), and
  // refresh at once after any broker change anywhere in the app.
  useEffect(() => { mounted.current = true; return () => { mounted.current = false } }, [])
  useActivePageEffect(() => {
    load()
    const t = setInterval(load, 5000)
    const off = onBrokersChanged(load)
    return () => { clearInterval(t); off() }
  }, [load])

  const byName = new Map(brokers.map(b => [b.broker, b]))

  async function changeRoles(data: BrokerName, execution: BrokerName) {
    setBusy('roles')
    const r = await setEngineRoles(data, execution)
    setBusy('')
    if (r.ok) {
      showToast('ok', r.data.data_feed_restart_required
        ? 'Saved. Automated trades switch now; market data switches after a restart.'
        : 'Saved. Applies to new automated trades now.')
    } else {
      showToast('err', errorText(r))
    }
    load()
  }

  async function restart() {
    if (!confirm('Restart the platform now? Trading pauses for about a minute.')) return
    let r = await restartPlatform(false)
    if (r.status === 409 && confirm(`${errorText(r)}\n\nRestart anyway?`)) {
      r = await restartPlatform(true)
    }
    showToast(r.ok ? 'ok' : 'err', r.ok ? 'Restarting…' : errorText(r))
  }

  return (
    <div data-testid="brokers-panel" style={{ fontFamily: T.mono, color: T.text, display: 'flex', flexDirection: 'column', gap: 16 }}>
      <style>{PANEL_CSS}</style>
      {loadError && (
        <div role="alert" className="config-panel-card accent-red" style={{ color: T.red, fontSize: 12 }}>
          {loadError}
        </div>
      )}

      {engine ? (
        <SetupStrip
          brokers={brokers} engine={engine} byName={byName} busy={busy === 'roles'}
          updatedAt={updatedAt} onChange={changeRoles} onRestart={restart}
        />
      ) : !loadError && <div className="config-panel-card ifl-skeleton" style={{ height: 150 }} />}

      <SectionLabel icon="🔗">Your brokers</SectionLabel>
      {/* 2 × 2 on a normal screen, one column on a narrow one. */}
      <div className="ifl-broker-grid">
        {brokers.length === 0 && !loadError && ORDER.map(n => (
          <div key={n} className="config-panel-card ifl-skeleton" style={{ height: 210 }} />
        ))}
        {ORDER.map(name => {
          const st = byName.get(name)
          return st ? (
            <BrokerCard
              key={name} st={st} busy={busy === name} setBusy={b => setBusy(b ? name : '')}
              showToast={showToast} reload={load} onNavigateSection={onNavigateSection}
            />
          ) : null
        })}
      </div>
    </div>
  )
}

// ── Setup: 1 connect · 2 market data · 3 automated trades ────────────────────

/** Sum of real-money balances (live accounts on a real broker; never simulator or IBKR paper). */
export function realMoneyTotal(brokers: BrokerStatus[]): { total: number | null; accounts: number } {
  const live = brokers.filter(b => b.state === 'connected' && b.backing === 'broker' && b.mode === 'live')
  const known = live.filter(b => b.net_liquidation !== null)
  if (!known.length) return { total: null, accounts: live.length }
  return { total: known.reduce((s, b) => s + (b.net_liquidation ?? 0), 0), accounts: live.length }
}

function Freshness({ updatedAt }: { updatedAt: number | null }) {
  const [, tick] = useState(0)
  useEffect(() => { const t = setInterval(() => tick(x => x + 1), 1000); return () => clearInterval(t) }, [])
  if (updatedAt === null) return null
  const age = Math.max(0, Math.round((Date.now() - updatedAt) / 1000))
  const stale = age > 15
  return (
    <span title="Broker status refreshes every 5 seconds, and instantly after any change"
      style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 9.5, color: stale ? T.amber : T.dim, letterSpacing: '0.6px' }}>
      <span className={stale ? '' : 'ifl-pulse'} style={{ width: 6, height: 6, borderRadius: '50%', background: stale ? T.amber : T.green }} />
      {stale ? `STALE · ${age}s` : age < 2 ? 'LIVE · just now' : `LIVE · ${age}s ago`}
    </span>
  )
}

function SetupStrip({ brokers, engine, byName, busy, updatedAt, onChange, onRestart }: {
  brokers: BrokerStatus[]
  engine: EngineRoles
  byName: Map<BrokerName, BrokerStatus>
  busy: boolean
  updatedAt: number | null
  onChange: (data: BrokerName, execution: BrokerName) => void
  onRestart: () => void
}) {
  const real = realMoneyTotal(brokers)
  const label = (b: BrokerName) => byName.get(b)?.label ?? b
  const modeLabel = (b: BrokerName) => {
    const s = byName.get(b)
    if (!s) return ''
    if (b === 'ibkr') return s.mode === 'live' ? ' · Live' : ' · Paper'
    return s.backing === 'simulator' ? ' · Simulator' : s.mode === 'live' ? ' · Live' : ''
  }
  const connectedCount = brokers.filter(b => b.state === 'connected').length
  const locked = !engine.can_edit || busy
  const execOk = byName.get(engine.execution_broker)?.state === 'connected'

  return (
    <Panel
      testId="broker-setup" glow
      title="⚡ Broker setup"
      right={<>
        {real.accounts > 0 && (
          <span data-testid="real-money-total" title="Net liquidation of your connected live accounts (simulator and IBKR paper excluded)"
            style={{
              display: 'inline-flex', alignItems: 'baseline', gap: 8, padding: '3px 10px', borderRadius: 6,
              border: '1px solid rgba(248,113,113,0.25)', background: 'rgba(248,113,113,0.05)',
            }}>
            <span style={{ fontSize: 8.5, fontWeight: 800, color: T.red, letterSpacing: '1px' }}>REAL MONEY</span>
            <span style={{ fontSize: 12, fontWeight: 800, color: T.goldLight }}>{formatMoney(real.total)}</span>
            <span style={{ fontSize: 9, color: T.dim }}>{real.accounts} acct{real.accounts === 1 ? '' : 's'}</span>
          </span>
        )}
        <Freshness updatedAt={updatedAt} />
      </>}
    >
      <div style={{ fontSize: 11, color: T.sub, padding: '12px 16px 0', lineHeight: 1.6 }}>
        Connect your accounts, then choose where market data comes from and where automated trades go.
        Manual Orders can trade on any connected broker.
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))', padding: '4px 0 2px' }}>
        <Step n={1} done={connectedCount > 0} title="Connect your brokers">
          <div style={{ fontSize: 22, fontWeight: 800, color: '#f1f5f9', fontVariantNumeric: 'tabular-nums' }}>
            {connectedCount}<span style={{ fontSize: 12, color: T.dim, fontWeight: 600 }}> / {brokers.length} connected</span>
          </div>
          <div style={{ display: 'flex', gap: 5, marginTop: 8 }}>
            {brokers.map(b => (
              <span key={b.broker} title={`${b.label}: ${b.state.replace('_', ' ')}`} style={{
                flex: 1, maxWidth: 34, height: 4, borderRadius: 2,
                background: b.state === 'connected' ? T.gold : T.lineSoft,
                boxShadow: b.state === 'connected' ? `0 0 6px ${T.goldGlow}` : 'none',
              }} />
            ))}
          </div>
        </Step>

        <Step n={2} done title="Market data from">
          <Picker
            testId="engine-data-picker" disabled={locked} value={engine.data_broker}
            options={DATA_SOURCES.map(b => {
              const usable = b === 'ibkr' || !!byName.get(b)?.linked
              return { value: b, label: label(b) + (usable ? '' : ' — connect first'), disabled: !usable }
            })}
            onChange={v => onChange(v as BrokerName, engine.execution_broker)}
          />
          <Hint>Quotes, greeks and option chains</Hint>
        </Step>

        <Step n={3} done={execOk} title="Automated trades go to" last>
          <Picker
            testId="engine-exec-picker" disabled={locked} value={engine.execution_broker}
            options={ORDER.map(b => {
              const usable = byName.get(b)?.state === 'connected'
              return { value: b, label: label(b) + (usable ? modeLabel(b) : ' — connect first'), disabled: !usable }
            })}
            onChange={v => onChange(engine.data_broker, v as BrokerName)}
          />
          <Hint>Scanner signals → orders. Open trades keep their broker.</Hint>
        </Step>
      </div>

      {(!engine.can_edit || engine.data_feed_restart_required) && (
        <div style={{ padding: '10px 16px', borderTop: `1px solid ${T.line}66`, display: 'flex', flexDirection: 'column', gap: 8 }}>
          {!engine.can_edit && <Hint>🔒 Only an administrator can change steps 2 and 3.</Hint>}
          {engine.data_feed_restart_required && (
            <div data-testid="data-feed-restart" style={{ display: 'flex', alignItems: 'center', gap: 12, fontSize: 11, color: T.amber }}>
              <span style={{ flex: 1 }}>
                ⟳ Market data is still coming from <b>{label(engine.data_feed_in_effect)}</b>.
                It switches to <b>{label(engine.data_broker)}</b> after a restart.
              </span>
              {engine.can_edit && <GoldButton small onClick={onRestart}>Restart now</GoldButton>}
            </div>
          )}
        </div>
      )}
    </Panel>
  )
}

function Step({ n, title, done, last, children }: {
  n: number; title: string; done: boolean; last?: boolean; children: React.ReactNode
}) {
  return (
    <div style={{ padding: '12px 16px 14px', borderRight: last ? 'none' : '1px solid rgba(30,41,59,0.45)' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10 }}>
        <span style={{
          width: 18, height: 18, borderRadius: '50%', display: 'inline-flex', alignItems: 'center',
          justifyContent: 'center', fontSize: 10, fontWeight: 800,
          color: done ? '#0b1220' : T.gold, background: done ? T.gold : 'transparent',
          border: `1px solid ${done ? T.gold : T.goldBorder}`,
        }}>{done ? '✓' : n}</span>
        <span style={{ fontSize: 10, fontWeight: 700, color: T.sub, letterSpacing: '1px', textTransform: 'uppercase' }}>
          {title}
        </span>
      </div>
      {children}
    </div>
  )
}

function Picker({ value, options, onChange, disabled, testId }: {
  value: string; disabled: boolean; testId: string
  options: Array<{ value: string; label: string; disabled: boolean }>
  onChange: (v: string) => void
}) {
  return (
    <select
      data-testid={testId} value={value} disabled={disabled}
      className="config-domain-input"
      onChange={e => e.target.value !== value && onChange(e.target.value)}
      style={{
        width: '100%', minWidth: 0, fontSize: 12, fontWeight: 700, fontFamily: T.mono,
        cursor: disabled ? 'not-allowed' : 'pointer', opacity: disabled ? 0.8 : 1,
      }}
    >
      {options.map(o => <option key={o.value} value={o.value} disabled={o.disabled}>{o.label}</option>)}
    </select>
  )
}

// ── Broker card ──────────────────────────────────────────────────────────────

export type PrimaryAction = 'open_ib' | 'start_simulator' | 'connect' | 'retry'

/**
 * Which side of the Simulator/Live switch a card opens on.
 *
 * Every broker's mode is seeded 'paper'. Opening on that side meant a new user
 * who came to connect their account was first offered "Start paper simulator"
 * and had to discover the Live switch before any sign-in form appeared. A broker
 * that was never set up therefore opens on "Live account" (display only — the
 * mode is saved when they press Connect). Any existing choice is respected.
 */
export function initialView(st: BrokerStatus): 'paper' | 'live' {
  if (st.broker === 'ibkr') return st.mode
  const neverSetUp = st.state === 'not_linked' && st.backing === 'none'
  return neverSetUp ? 'live' : st.mode
}

/**
 * The single decision for a card: whether to show the sign-in form, and the
 * ONE primary action. `view` is the side of the Simulator/Live switch the user
 * is looking at; `editing` is "Update sign-in".
 */
export function cardPlan(
  st: BrokerStatus, view: 'paper' | 'live', editing: boolean,
): { showForm: boolean; primary: PrimaryAction | null } {
  const connected = st.state === 'connected'
  if (st.broker === 'ibkr') {
    return { showForm: false, primary: connected ? null : 'open_ib' }
  }
  const showForm = view === 'live' && (
    editing || st.state === 'not_linked' || st.state === 'needs_signin' || (!st.linked && !connected)
  )
  if (view === 'paper') {
    return { showForm, primary: connected && st.backing === 'simulator' ? null : 'start_simulator' }
  }
  if (st.state === 'unavailable') return { showForm: false, primary: null }
  if (showForm || (connected && st.backing === 'broker')) return { showForm, primary: null }
  return { showForm, primary: st.state === 'error' ? 'retry' : 'connect' }
}

function BrokerCard({ st, busy, setBusy, showToast, reload, onNavigateSection }: {
  st: BrokerStatus
  busy: boolean
  setBusy: (b: boolean) => void
  showToast: Toast
  reload: () => void
  onNavigateSection?: (section: string) => void
}) {
  // Which side of the switch the user is looking at. For a broker that is not
  // connected yet, choosing "Live" only reveals the sign-in form; the mode is
  // saved when they press Connect.
  const [view, setView] = useState<'paper' | 'live'>(() => initialView(st))
  const [editing, setEditing] = useState(false)
  // Follow the backend only when the persisted mode actually changes, so a
  // never-set-up card keeps showing the sign-in form across 5 s polls.
  const lastMode = useRef(st.mode)
  useEffect(() => {
    if (st.mode !== lastMode.current) { lastMode.current = st.mode; setView(st.mode) }
  }, [st.mode])

  const connected = st.state === 'connected'
  const isIbkr = st.broker === 'ibkr'
  const plan = cardPlan(st, view, editing)
  const showForm = plan.showForm
  const brand = BRAND[st.broker]

  // Visible confirmation the moment a broker comes online: a short green glow
  // and "Connected · just now". Not on first render (no transition happened).
  const wasConnected = useRef<boolean | null>(null)
  const [justConnected, setJustConnected] = useState(false)
  useEffect(() => {
    if (wasConnected.current === false && connected) {
      setJustConnected(true)
      const t = setTimeout(() => setJustConnected(false), 4000)
      wasConnected.current = connected
      return () => clearTimeout(t)
    }
    wasConnected.current = connected
  }, [connected])

  async function run(step: () => Promise<{ ok: boolean; msg: string }>) {
    setBusy(true)
    try {
      const { ok, msg } = await step()
      showToast(ok ? 'ok' : 'err', msg)
      if (ok) setEditing(false)
    } finally {
      setBusy(false)
      reload()
    }
  }

  // Bring the broker live in the chosen mode: the mode switch IS the connect
  // when the mode changes; otherwise a plain connect.
  async function goLive(mode: 'paper' | 'live') {
    const r = mode !== st.mode ? await setBrokerMode(st.broker, mode) : await connectBroker(st.broker)
    const s = r.data?.status
    if (r.ok && s?.state === 'connected') {
      return { ok: true, msg: s.backing === 'simulator'
        ? `${st.label} paper simulator is running`
        : `${st.label} connected${s.account_id ? ` · ${s.account_id}` : ''}` }
    }
    return { ok: false, msg: errorText(r) }
  }

  async function onSwitch(mode: 'paper' | 'live') {
    if (mode === view) return
    if (!connected && !st.linked && mode === 'live') { setView('live'); return }
    if (mode === 'live' && !confirm(
      `Use your real ${st.label} account?\n\nManual orders and any automated trades routed to ${st.label} will use REAL money.`,
    )) return
    setView(mode)
    await run(() => goLive(mode))
  }

  async function submitCredentials(values: { token: string; account: string }) {
    await run(async () => {
      const saved = st.broker === 'tastytrade'
        ? await saveTastytradeToken(values.token)
        : await linkTradier(values.token, values.account)
      if (!saved.ok) return { ok: false, msg: errorText(saved) }
      return goLive('live')
    })
  }

  // Returns false when Schwab needs a developer app key first.
  async function schwabSignin(app?: { key: string; secret: string }): Promise<boolean> {
    if (app) {
      const saved = await linkSchwabApp(app.key, app.secret)
      if (!saved.ok) { showToast('err', errorText(saved)); return true }
    }
    const r = await startSchwabSignin()
    const url = r.data?.auth_url
    if (r.status === 400 && /app/i.test(errorText(r))) return false
    if (!r.ok || !url) { showToast('err', errorText(r)); return true }
    const win = window.open(url, 'schwab_oauth', 'width=620,height=820')
    showToast('ok', 'Approve access in the Schwab window. This page connects when it closes.')
    setBusy(true)
    const started = Date.now()
    const poll = setInterval(async () => {
      if (win && !win.closed && Date.now() - started < 10 * 60_000) return
      clearInterval(poll)
      await run(() => goLive('live'))
    }, 1000)
    return true
  }

  async function removeAccount() {
    if (!confirm(`Disconnect ${st.label} and remove your saved sign-in?\n\nYou can connect it again any time.`)) return
    await run(async () => {
      const r = await removeBroker(st.broker)
      return r.ok
        ? { ok: true, msg: `${st.label} disconnected and sign-in removed` }
        : { ok: false, msg: errorText(r) }
    })
  }

  const primary = plan.primary === null ? null : {
    open_ib: { label: 'Open IB Connection →', onClick: () => onNavigateSection?.('ib') },
    start_simulator: { label: 'Start paper simulator', onClick: () => run(() => goLive('paper')) },
    connect: { label: 'Connect', onClick: () => run(() => goLive('live')) },
    retry: { label: 'Try again', onClick: () => run(() => goLive('live')) },
  }[plan.primary]

  const realLive = connected && st.backing === 'broker' && st.mode === 'live'
  const statusLine = connected ? null : st.detail

  return (
    <Panel
      testId={`broker-card-${st.broker}`}
      className={`ifl-broker-card${justConnected ? ' ifl-just-connected' : ''}`}
      glow={connected && st.backing === 'broker'}
      tone={st.state === 'error' || st.state === 'unavailable' ? 'red' : st.state === 'needs_signin' ? 'amber' : undefined}
      title={<>
        <StatusDot st={st} busy={busy} />
        <span style={{ color: '#f0e6c8', letterSpacing: '2px' }}>{st.label}</span>
      </>}
      right={<StatusPill st={st} busy={busy} justConnected={justConnected} />}
    >
      <div style={{ padding: '10px 14px 10px', display: 'flex', flexDirection: 'column', gap: 8, flex: 1 }}>
        {connected ? (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8, padding: '2px 0 6px' }}>
            <Metric label="Net liquidation" testId={`broker-balance-${st.broker}`}
              value={formatMoney(st.net_liquidation, st.currency)}
              color={st.backing === 'simulator' ? T.sub : '#f1f5f9'} />
            <Metric label="Buying power" value={formatMoney(st.buying_power, st.currency)}
              color={st.backing === 'simulator' ? T.sub : T.gold} />
          </div>
        ) : (
          <div data-testid={`broker-detail-${st.broker}`} style={{
            padding: '4px 0 6px', fontSize: 11, lineHeight: 1.5,
            color: st.state === 'error' || st.state === 'unavailable' ? T.red
              : st.state === 'needs_signin' ? T.amber : T.sub,
          }}>
            {statusLine}
          </div>
        )}

        <div>
          <Row k="Account">
            {connected
              ? <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                  <MoneyTag kind={st.backing === 'simulator' ? 'sim' : st.mode === 'live' ? 'real' : 'paper'} />
                  <span title={st.account_id}>{st.account_label || '—'}</span>
                </span>
              : <span style={{ color: T.dim, fontWeight: 600 }}>{st.linked ? 'Signed in' : 'Not set up'}</span>}
          </Row>
          <Row k="Mode">
            {isIbkr
              ? <span>{st.mode === 'live' ? 'Live account' : 'Paper account'}</span>
              : <Segmented
                  testId={`broker-mode-${st.broker}`} value={view} disabled={busy}
                  options={[{ value: 'paper', label: 'Simulator' }, { value: 'live', label: 'Live account' }]}
                  onChange={v => onSwitch(v as 'paper' | 'live')}
                />}
          </Row>
          <Row k="Trades">
            <span>{brand.trades.join(' · ')} <span style={{ color: T.dim, fontWeight: 600 }}>· {brand.note}</span></span>
          </Row>
          <Row k="Used for" last>
            <span style={{ display: 'inline-flex', gap: 6, alignItems: 'center' }}>
              {st.roles.includes('data') && <Badge color={T.gold}>MARKET DATA</Badge>}
              {st.roles.includes('engine') && <Badge color={T.amber}>AUTOMATED TRADES</Badge>}
              {connected
                ? <span style={{ color: T.sub, fontWeight: 600 }}>{st.roles.length ? '+ manual orders' : 'Manual orders'}</span>
                : <span style={{ color: T.dim, fontWeight: 600 }}>—</span>}
            </span>
          </Row>
        </div>

        {showForm && (
          st.broker === 'schwab'
            ? <SchwabSignin busy={busy} onSignin={schwabSignin} />
            : <CredentialForm broker={st.broker} busy={busy} onSubmit={submitCredentials} />
        )}

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, paddingTop: 6, minHeight: 26 }}>
          {realLive && <span style={{ fontSize: 9.5, color: T.dim }}>Orders here use real money</span>}
          <span style={{ flex: 1 }} />
          {!isIbkr && st.linked && view === 'live' && !showForm && st.state !== 'unavailable' && (
            <button className="config-mini-btn" onClick={() => setEditing(true)}>Update sign-in</button>
          )}
          {!isIbkr && st.linked && (
            <button className="config-mini-btn danger" onClick={removeAccount}>Remove</button>
          )}
          {primary && <GoldButton small disabled={busy} onClick={primary.onClick}>{primary.label}</GoldButton>}
        </div>
      </div>
    </Panel>
  )
}

function CredentialForm({ broker, busy, onSubmit }: {
  broker: BrokerName; busy: boolean
  onSubmit: (v: { token: string; account: string }) => void
}) {
  const [token, setToken] = useState('')
  const [account, setAccount] = useState('')
  const isTasty = broker === 'tastytrade'
  const tooShort = token.trim().length < (isTasty ? 20 : 8)
  return (
    <form
      data-testid={`broker-form-${broker}`}
      onSubmit={e => { e.preventDefault(); if (!tooShort) onSubmit({ token: token.trim(), account: account.trim() }) }}
      style={formStyle}
    >
      <HowTo steps={isTasty
        ? [<>Open <ExtLink href="https://my.tastytrade.com">my.tastytrade.com</ExtLink> → Manage → API Access</>,
           'Create a refresh token and copy it',
           'Paste it below and press Connect']
        : [<>Open <ExtLink href="https://dash.tradier.com/settings/api">dash.tradier.com</ExtLink> → Settings → API Access</>,
           'Copy your access token',
           'Paste it below and press Connect']} />
      <input
        type="password" autoComplete="off" value={token} onChange={e => setToken(e.target.value)}
        placeholder={isTasty ? 'Refresh token' : 'API access token'}
        className="config-domain-input mono" style={inputStyle}
      />
      {!isTasty && (
        <input value={account} onChange={e => setAccount(e.target.value)}
          placeholder="Account number (optional)" className="config-domain-input mono" style={inputStyle} />
      )}
      <GoldButton disabled={busy || tooShort} type="submit">{busy ? 'Connecting…' : 'Connect'}</GoldButton>
    </form>
  )
}

/** One button. Asks for a Schwab developer app only if none is configured. */
function SchwabSignin({ busy, onSignin }: {
  busy: boolean
  onSignin: (app?: { key: string; secret: string }) => Promise<boolean>
}) {
  const [needApp, setNeedApp] = useState(false)
  const [key, setKey] = useState('')
  const [secret, setSecret] = useState('')
  const ready = !needApp || (key.trim().length > 8 && secret.trim().length > 4)
  return (
    <form
      data-testid="broker-form-schwab"
      onSubmit={async e => {
        e.preventDefault()
        if (!ready) return
        const ok = await onSignin(needApp ? { key: key.trim(), secret: secret.trim() } : undefined)
        if (!ok) setNeedApp(true)
      }}
      style={formStyle}
    >
      {needApp ? (
        <>
          <HowTo steps={[
            <>Open <ExtLink href="https://developer.schwab.com">developer.schwab.com</ExtLink> → your app</>,
            'Copy its App Key and Secret below (one time only)',
            'Press Sign in and approve access in the Schwab window',
          ]} />
          <input value={key} onChange={e => setKey(e.target.value)} placeholder="App Key" autoComplete="off"
            type="password" className="config-domain-input mono" style={inputStyle} />
          <input value={secret} onChange={e => setSecret(e.target.value)} placeholder="App Secret" autoComplete="off"
            type="password" className="config-domain-input mono" style={inputStyle} />
        </>
      ) : (
        <Hint>Press Sign in and approve access in the Schwab window. This page connects when it closes.</Hint>
      )}
      <GoldButton type="submit" disabled={busy || !ready}>Sign in with Schwab</GoldButton>
      <Hint>Schwab asks you to sign in again every 7 days.</Hint>
    </form>
  )
}

// ── Panel — same surface as the Portfolio broker cards and Health panels ────

function Panel({ title, right, children, glow, tone, className, testId }: {
  title: React.ReactNode; right?: React.ReactNode; children: React.ReactNode
  glow?: boolean; tone?: 'red' | 'amber'; className?: string; testId?: string
}) {
  const border = tone === 'red' ? 'rgba(248,113,113,0.28)'
    : tone === 'amber' ? 'rgba(251,191,36,0.28)'
    : glow ? 'rgba(201,168,76,0.18)' : '#243044'
  return (
    <div data-testid={testId} className={className} style={{
      background: 'linear-gradient(160deg, #0d1526 0%, #111d35 50%, #0c1220 100%)',
      border: `1px solid ${border}`, borderRadius: 14, overflow: 'hidden', position: 'relative',
      display: 'flex', flexDirection: 'column',
      boxShadow: '0 4px 24px rgba(0,0,0,0.3), inset 0 1px 0 rgba(255,255,255,0.03)',
    }}>
      {glow && <div style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 1,
        background: 'linear-gradient(90deg, transparent, rgba(201,168,76,0.45), transparent)' }} />}
      {glow && <div style={{ position: 'absolute', top: -40, right: -40, width: 120, height: 120, borderRadius: '50%',
        background: 'radial-gradient(circle, rgba(201,168,76,0.06) 0%, transparent 70%)', pointerEvents: 'none' }} />}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 10, padding: '8px 14px',
        background: 'linear-gradient(135deg, #0e1829 0%, #131f35 100%)', borderBottom: '1px solid #1e293b66',
      }}>
        <span style={{
          display: 'inline-flex', alignItems: 'center', gap: 9, fontSize: 11, fontWeight: 900,
          letterSpacing: '1.2px', color: '#d4af55', textTransform: 'uppercase',
          textShadow: '0 0 8px rgba(201,168,76,0.2)',
        }}>{title}</span>
        <span style={{ flex: 1 }} />
        {right}
      </div>
      {children}
    </div>
  )
}

function Row({ k, children, last }: { k: string; children: React.ReactNode; last?: boolean }) {
  return (
    <div style={{
      display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, minHeight: 26,
      padding: '3px 2px', borderBottom: last ? 'none' : '1px solid rgba(30,41,59,0.45)',
    }}>
      <span style={{ color: '#8899b3', fontSize: 10.5, fontWeight: 600, flexShrink: 0 }}>{k}</span>
      <span style={{ color: '#e8edf5', fontSize: 10.5, fontWeight: 800, textAlign: 'right', fontVariantNumeric: 'tabular-nums' }}>
        {children}
      </span>
    </div>
  )
}

function Metric({ label, value, color, testId }: {
  label: string; value: string; color: string; testId?: string
}) {
  return (
    <div>
      <div style={{ color: '#586882', fontSize: 8.5, fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.9px', marginBottom: 2 }}>
        {label}
      </div>
      <div data-testid={testId} style={{
        color, fontSize: 18, fontWeight: 800, letterSpacing: '-0.3px', fontVariantNumeric: 'tabular-nums',
      }}>{value}</div>
    </div>
  )
}

function StatusDot({ st, busy }: { st: BrokerStatus; busy: boolean }) {
  const on = st.state === 'connected'
  const color = busy ? T.blue : on ? (st.backing === 'simulator' ? T.sub : T.gold)
    : st.state === 'error' || st.state === 'unavailable' ? T.red
    : st.state === 'needs_signin' ? T.amber : '#475569'
  return (
    <span className={busy ? 'ifl-pulse' : ''} style={{
      width: 9, height: 9, borderRadius: '50%', flexShrink: 0, background: on || busy ? color : 'transparent',
      border: `1.5px solid ${on ? 'rgba(201,168,76,0.35)' : color}`,
      boxShadow: on ? `0 0 8px ${color}99` : 'none',
    }} />
  )
}

// ── Small parts (Intellect theme) ────────────────────────────────────────────

const formStyle = {
  display: 'flex', flexDirection: 'column', gap: 8, padding: 12, borderRadius: 8,
  background: 'rgba(201,168,76,0.04)', border: `1px dashed ${T.goldBorder}`,
} as const

const inputStyle = { width: '100%', minWidth: 0, fontSize: 12, boxSizing: 'border-box' } as const

function SectionLabel({ icon, children, noMargin }: { icon: string; children: React.ReactNode; noMargin?: boolean }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 10, margin: noMargin ? 0 : '4px 0 -2px' }}>
      <span style={{ fontSize: 13 }}>{icon}</span>
      <span style={{ fontSize: 12, fontWeight: 800, color: T.gold, letterSpacing: '2px', textTransform: 'uppercase' }}>
        {children}
      </span>
      <span style={{ flex: '0 0 90px', height: 1, background: `linear-gradient(90deg, ${T.goldMuted}, transparent)` }} />
    </div>
  )
}

function HowTo({ steps }: { steps: React.ReactNode[] }) {
  return (
    <ol style={{ margin: 0, paddingLeft: 18, fontSize: 10.5, color: T.sub, lineHeight: 1.8 }}>
      {steps.map((s, i) => <li key={i}>{s}</li>)}
    </ol>
  )
}

function ExtLink({ href, children }: { href: string; children: React.ReactNode }) {
  return <a href={href} target="_blank" rel="noreferrer" style={{ color: T.gold, textDecoration: 'none', borderBottom: `1px dotted ${T.goldMuted}` }}>{children}</a>
}

function Hint({ children }: { children: React.ReactNode }) {
  return <div style={{ fontSize: 10, color: T.dim, marginTop: 6, lineHeight: 1.5 }}>{children}</div>
}

function MoneyTag({ kind }: { kind: 'real' | 'paper' | 'sim' }) {
  const [text, color] = kind === 'real' ? ['● REAL MONEY', T.red]
    : kind === 'paper' ? ['PAPER ACCOUNT', T.green] : ['🧪 SIMULATED', T.sub]
  return (
    <span style={{
      fontSize: 8.5, fontWeight: 800, letterSpacing: '0.8px', padding: '2px 7px', borderRadius: 4,
      color, background: `${color}14`, border: `1px solid ${color}35`,
    }}>{text}</span>
  )
}

function StatusPill({ st, busy, justConnected }: { st: BrokerStatus; busy: boolean; justConnected?: boolean }) {
  const [text, color] = busy ? ['Working…', T.blue]
    : st.state === 'connected' && justConnected ? ['Connected · just now', T.green]
    : st.state === 'connected' ? [st.backing === 'simulator' ? 'Simulator' : 'Connected', st.backing === 'simulator' ? T.sub : T.green]
    : st.state === 'needs_signin' ? ['Sign-in expired', T.amber]
    : st.state === 'error' ? ['Not connected', T.red]
    : st.state === 'unavailable' ? ['Unavailable', T.red]
    : st.state === 'not_connected' ? ['Not connected', T.sub]
    : ['Not set up', T.dim]
  const on = st.state === 'connected' && !busy
  return (
    <span data-testid={`broker-pill-${st.broker}`} style={{
      display: 'inline-flex', alignItems: 'center', gap: 6, flexShrink: 0,
      fontSize: 9.5, fontWeight: 700, letterSpacing: '0.6px', textTransform: 'uppercase',
      color, padding: '4px 9px', borderRadius: 999, background: `${color}14`, border: `1px solid ${color}38`,
    }}>
      <span style={{
        width: 6, height: 6, borderRadius: '50%', background: on || busy ? color : 'transparent',
        border: `1px solid ${color}`, boxShadow: on ? `0 0 6px ${color}` : 'none',
      }} />
      {text}
    </span>
  )
}

function Segmented({ value, options, onChange, disabled, testId }: {
  value: string; disabled: boolean; testId: string
  options: Array<{ value: string; label: string }>
  onChange: (v: string) => void
}) {
  return (
    <div data-testid={testId} role="radiogroup" style={{
      display: 'inline-flex', width: 230, padding: 2, gap: 2, borderRadius: 7, background: T.field, border: `1px solid ${T.line}`,
    }}>
      {options.map(o => {
        const on = o.value === value
        const live = o.value === 'live'
        const color = live ? T.goldLight : T.text
        return (
          <button
            key={o.value} role="radio" aria-checked={on} disabled={disabled}
            data-testid={`${testId}-${o.value}`}
            onClick={() => onChange(o.value)}
            style={{
              flex: 1, padding: '4px 8px', borderRadius: 5, fontSize: 10, fontWeight: 700,
              fontFamily: T.mono, cursor: disabled ? 'wait' : 'pointer', transition: 'all 0.15s ease',
              border: `1px solid ${on ? (live ? T.goldBorder : T.lineSoft) : 'transparent'}`,
              background: on ? (live ? T.goldBg : 'rgba(148,163,184,0.10)') : 'transparent',
              color: on ? color : T.dim,
              boxShadow: on && live ? `0 0 10px ${T.goldGlow}` : 'none',
            }}
          >
            {o.label}
          </button>
        )
      })}
    </div>
  )
}

function Badge({ color, children }: { color: string; children: React.ReactNode }) {
  return (
    <span style={{
      fontSize: 8.5, fontWeight: 800, letterSpacing: '0.8px', padding: '3px 6px', borderRadius: 4,
      color, background: `${color}18`, border: `1px solid ${color}30`,
    }}>{children}</span>
  )
}

function GoldButton({ children, onClick, disabled, small, type = 'button' }: {
  children: React.ReactNode; onClick?: () => void; disabled?: boolean
  small?: boolean; type?: 'button' | 'submit'
}) {
  return (
    <button
      type={type} onClick={onClick} disabled={disabled}
      style={{
        padding: small ? '7px 14px' : '10px 16px', borderRadius: 7, fontFamily: T.mono,
        fontSize: 11, fontWeight: 800, letterSpacing: '0.5px',
        border: `1px solid ${T.goldBorder}`, color: T.goldLight,
        background: `linear-gradient(135deg, rgba(201,168,76,0.18), rgba(201,168,76,0.06))`,
        boxShadow: disabled ? 'none' : `0 0 12px ${T.goldGlow}`,
        cursor: disabled ? 'not-allowed' : 'pointer', opacity: disabled ? 0.45 : 1,
        transition: 'all 0.15s ease',
      }}
    >{children}</button>
  )
}
