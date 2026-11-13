// Config (docs/ui/wireframes/config.md, REQ-UI-024). Every widget is generated from the
// manifest that scripts/gen-manifest.mjs builds out of docs/spec/18-config-manifest.md.
import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { getClient, useTopic } from '../../client'
import { VENUE_LABEL } from '../../contract/instrument'
import type { ConfigSectionView, VenueView } from '../../contract/live'
import { ConfirmBox, PageHeader, run, useMode } from '../../app/Shell'
import { useUi } from '../../app/store'
import { BellRing, ChartCandlestick, ChevronDown, ChevronUp, DatabaseBackup, Download, History, Landmark, OctagonAlert, PiggyBank, Radar, ScanSearch, Search, Shield, Split, ToggleRight, Upload, UserRound, Workflow } from 'lucide-react'
import { Btn, etTime, Modal, Seg, StatusBadge, toast } from '../../dna/components'
import { fieldText, itemHelp, itemName, SECTION_INTRO, whenText } from './labels'
import { FIELDS, type ManifestField } from '../../mock/engine/config'
import { PLANS } from '../../mock/engine/wealth'

type Val = string | number | boolean
const NUMERIC = new Set(['int', 'pct', 'px', 'money', 'minutes', 'seconds'])
const BY_ID = new Map(FIELDS.map((f) => [f.id, f]))
const GROUPS: { name: string; keys: string[] }[] = [
  { name: 'Trading', keys: ['strategies_lanes', 'scanners', 'option_strike_scanners', 'shields', 'spreads', 'wealth_models', 'risk_rails'] },
  { name: 'Connections', keys: ['brokers_and_routing', 'instruments', 'alerts'] },
  { name: 'System', keys: ['mode', 'updates_and_backups', 'owner_profile'] },
]
/** Basic fields per section (REQ-CFG-008). Prototype rule; Phase 2 reads `level` from the manifest. */
const BASIC: Record<string, RegExp> = {
  strategies_lanes: /^lane\.[^.]+\.(enabled|shield|target_pct|target_delta|wealth_plan|cooldown_minutes)$/,
  scanners: /^scanner\.[^.]+\.(enabled|symbol|direction|timeframe)$/,
  option_strike_scanners: /^oss\.[^.]+\.(enabled|direction|price_min|price_max|cooldown_seconds)$/,
  shields: /^shield\.(rapid|day)\.(hard_stop_pct|time_stop_minutes|soft_stop_pct|max_hold_minutes)$/,
  spreads: /^spread\.(structure\.[a-z_]+\.enabled|take_profit_pct|stop_loss_pct|eod_close_et|default_width|default_delta|auto_lane\.enabled|auto_lane\.wealth_plan)$/,
  wealth_models: /^wealth\.(active_plan|allocation_pct|seed_floor_enabled|max_contracts_cap)$/,
  brokers_and_routing: /^(venue\.[^.]+\.(enabled|environment)|routing\.[^.]+\.execution_venue)$/,
  instruments: /^instrument\.[^.]+\.(display_order|expiry_cutoff_et)$/,
}
const isBasic = (f: ManifestField, count: number) => count <= 12 || (BASIC[f.sectionKey]?.test(f.id) ?? false)

function enumOptions(f: ManifestField): string[] {
  if (f.id === 'wealth.active_plan') return PLANS
  if (f.id === 'wealth.weekly_roll_day') return ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday']
  const t = f.typeText.replace(/^enum\s*/, '')
  return t.includes('/') ? t.split('/').map((s) => s.trim()) : [String(f.default)]
}
const SECTION_ICON: Record<string, ReactNode> = {
  strategies_lanes: <Workflow size={16} />, scanners: <Radar size={16} />, option_strike_scanners: <ScanSearch size={16} />, shields: <Shield size={16} />,
  spreads: <Split size={16} />, wealth_models: <PiggyBank size={16} />, risk_rails: <OctagonAlert size={16} />, brokers_and_routing: <Landmark size={16} />,
  instruments: <ChartCandlestick size={16} />, alerts: <BellRing size={16} />, mode: <ToggleRight size={16} />, updates_and_backups: <DatabaseBackup size={16} />, owner_profile: <UserRound size={16} />,
}

export default function ConfigPage() {
  const sections = useTopic<ConfigSectionView[]>('config')
  const want = useUi((s) => s.configSection), set = useUi((s) => s.set)
  const page = useUi((s) => s.page)
  const [key, setKey] = useState('strategies_lanes')
  const [edits, setEdits] = useState<Record<string, Record<string, Val>>>({})
  const [errors, setErrors] = useState<Record<string, string>>({})
  const [review, setReview] = useState(false)
  const [history, setHistory] = useState(false)
  const [rollback, setRollback] = useState<number | null>(null)
  const [advanced, setAdvanced] = useState(false)
  const [q, setQ] = useState('')
  const [busy, setBusy] = useState(false)
  useEffect(() => { if (want) { setKey(want); set({ configSection: null }) } }, [want, set])
  const sec = sections?.find((s) => s.sectionKey === key)
  const fields = useMemo(() => FIELDS.filter((f) => f.sectionKey === key), [key])
  const mine = edits[key] ?? {}
  const changes = Object.entries(mine).filter(([id, v]) => String(v) !== String(sec?.values[id]))
  const allChanges = Object.entries(edits).flatMap(([k, e]) => Object.entries(e).filter(([id, v]) => String(v) !== String(sections?.find((x) => x.sectionKey === k)?.values[id])).map(([id, v]) => ({ section: k, id, v })))

  const value = (id: string): Val => (id in mine ? mine[id]! : sec?.values[id] ?? '')
  const edit = (id: string, v: Val) => { setErrors((e) => { const n = { ...e }; delete n[id]; return n }); setEdits((e) => ({ ...e, [key]: { ...(e[key] ?? {}), [id]: v } })) }
  const norm = (vals: Record<string, Val>) => Object.fromEntries(Object.entries(vals).map(([id, v]) => [id, NUMERIC.has(BY_ID.get(id)?.type ?? '') && typeof v === 'string' && v.trim() !== '' && Number.isFinite(Number(v)) ? Number(v) : v]))

  /** One action for the owner: save, check and apply every changed section. */
  const applyAll = async () => {
    setBusy(true)
    const bad: Record<string, string> = {}
    let applied = 0
    for (const [k, e] of Object.entries(edits)) {
      const ch = Object.fromEntries(Object.entries(e).filter(([id, v]) => String(v) !== String(sections?.find((x) => x.sectionKey === k)?.values[id])))
      if (!Object.keys(ch).length) continue
      await getClient().command('config_save_draft', { section: k, values: norm(ch) })
      const r = await getClient().command('config_apply', { section: k, note: `owner change · ${k}` })
      if (r.ok) applied++
      else Object.assign(bad, r.evidence as Record<string, string>)
    }
    setBusy(false)
    if (Object.keys(bad).length) { setErrors(bad); toast('err', `${Object.keys(bad).length} setting(s) need fixing — shown in red`); setReview(false); return }
    setEdits({}); setReview(false); toast('ok', `Saved · ${applied} section(s) updated. Open trades keep their entry settings.`)
  }

  useEffect(() => {
    if (page !== 'config') return
    const k = (e: KeyboardEvent) => { if ((e.ctrlKey || e.metaKey) && e.key === 's') { e.preventDefault(); if (allChanges.length) setReview(true) } }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  })

  const ql = q.trim().toLowerCase()
  const shown = fields.filter((f) => (ql ? `${fieldText(f).label} ${fieldText(f).help} ${f.id}`.toLowerCase().includes(ql) : advanced || isBasic(f, fields.length)))
  const basicCount = fields.filter((f) => isBasic(f, fields.length)).length
  const groups = useMemo(() => {
    const m = new Map<string | null, ManifestField[]>()
    for (const f of shown) m.set(f.item, [...(m.get(f.item) ?? []), f])
    return [...m.entries()]
  }, [shown])
  const errCount = Object.keys(errors).length

  return (
    <div className="page" data-testid="config-page" style={{ paddingBottom: allChanges.length ? 90 : undefined }}>
      <PageHeader title="Configuration" subtitle="Changes are checked before they apply. Open trades keep the settings they entered with.">
        <span className="grow" />
        <Btn onClick={() => setHistory(true)} testId="versions"><History size={14} /> History · v{sec?.effectiveVersion ?? ''}</Btn>
        <Btn onClick={() => exportBundle(sections ?? [])} testId="export"><Download size={14} /> Export</Btn>
        <label className="btn" style={{ cursor: 'pointer' }}><Upload size={14} /> Import<input type="file" accept="application/json" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) void importBundle(f); e.target.value = '' }} /></label>
      </PageHeader>
      <div className="grid" style={{ gridTemplateColumns: '250px minmax(0,1fr)', alignItems: 'start' }}>
        <nav className="card" style={{ padding: 8, position: 'sticky', top: 92 }} aria-label="Settings sections" data-testid="config-sections">
          {GROUPS.map((g) => (
            <div key={g.name} style={{ marginBottom: 6 }}>
              <div className="label" style={{ padding: '8px 10px 4px' }}>{g.name}</div>
              {g.keys.map((k) => sections?.find((x) => x.sectionKey === k)).filter(Boolean).map((x) => {
                const on = x!.sectionKey === key
                const dirty = Object.keys(edits[x!.sectionKey] ?? {}).length > 0
                return (
                  <button key={x!.sectionKey} type="button" className="cfg-nav" aria-current={on ? 'true' : undefined} onClick={() => { setKey(x!.sectionKey); setAdvanced(false); setQ('') }} data-testid={`section-${x!.sectionKey}`}>
                    <span className="cfg-nav-icon">{SECTION_ICON[x!.sectionKey]}</span>
                    <span className="grow">{x!.section}</span>
                    {dirty && <span className="dot" style={{ color: 'var(--amber)' }} title="Unsaved changes" />}
                  </button>
                )
              })}
            </div>
          ))}
        </nav>
        <div className="col" style={{ gap: 14 }}>
          {sec && (
            <section className="card" data-testid={`config-${key}`} aria-label={sec.section}>
              <div className="row" style={{ alignItems: 'flex-start', marginBottom: 14 }}>
                <span className="cfg-hero-icon">{SECTION_ICON[key]}</span>
                <div className="grow">
                  <div style={{ fontSize: 19, fontWeight: 700 }}>{sec.section}</div>
                  <div className="muted" style={{ marginTop: 2 }}>{SECTION_INTRO[key]}</div>
                </div>
                <div className="row" style={{ position: 'relative' }}>
                  <Search size={14} style={{ position: 'absolute', left: 10, color: 'var(--text-dim)' }} />
                  <input className="input" placeholder="Find a setting" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Find a setting" style={{ paddingLeft: 30, width: 220 }} data-testid="cfg-search" />
                </div>
              </div>
              {key === 'brokers_and_routing' && <BrokersPanel />}
              {key === 'mode' && <ModePanel />}
              {key === 'alerts' && <AlertsPanel />}
              {key === 'updates_and_backups' && <UpdatesPanel />}
              {!shown.length && <div className="empty">No setting matches “{q}”.</div>}
              <div className="grid" style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(420px, 1fr))', gap: 12 }}>
                {groups.map(([item, fs]) => (
                  <div key={item ?? '-'} className="cfg-group" data-testid={`group-${item ?? 'general'}`}>
                    {(groups.length > 1 || item) && <div className="cfg-group-head"><b>{itemName(item)}</b>{itemHelp(item) && <span className="dim">{itemHelp(item)}</span>}</div>}
                    {fs.map((f) => <FieldRow key={f.id} f={f} v={value(f.id)} err={errors[f.id]} changed={changes.some(([id]) => id === f.id)} onChange={(v) => edit(f.id, v)} />)}
                  </div>
                ))}
              </div>
              {!ql && fields.length > basicCount && (
                <div className="row" style={{ justifyContent: 'center', marginTop: 14 }}>
                  <Btn onClick={() => setAdvanced((a) => !a)} testId="level-toggle">{advanced ? <><ChevronUp size={14} /> Show essentials only</> : <><ChevronDown size={14} /> Show all {fields.length} settings ({fields.length - basicCount} advanced)</>}</Btn>
                </div>
              )}
            </section>
          )}
        </div>
      </div>

      {allChanges.length > 0 && (
        <div className="savebar" role="region" aria-label="Unsaved changes" data-testid="save-bar">
          <span className="dot" style={{ color: errCount ? 'var(--red)' : 'var(--amber)' }} />
          <b>{allChanges.length} unsaved change{allChanges.length === 1 ? '' : 's'}</b>
          {errCount > 0 && <span className="red">· {errCount} need fixing</span>}
          <span className="grow" />
          <Btn onClick={() => { setEdits({}); setErrors({}) }} testId="discard">Discard</Btn>
          <Btn tone="primary" onClick={() => setReview(true)} testId="apply">Review &amp; save</Btn>
        </div>
      )}

      {review && (
        <Modal title="Review changes" onClose={() => setReview(false)} testId="review-modal" width={620}>
          <table className="tbl"><thead><tr><th>Setting</th><th className="r">Now</th><th className="r">New</th><th>Takes effect</th></tr></thead>
            <tbody>{allChanges.map(({ section, id, v }) => { const f = BY_ID.get(id)!; return (
              <tr key={id}><td><b>{fieldText(f).label}</b><div className="dim" style={{ fontSize: 11.5 }}>{itemName(f.item)} · {sections?.find((x) => x.sectionKey === section)?.section}</div></td>
                <td className="r dim">{show(f, sections?.find((x) => x.sectionKey === section)?.values[id])}</td><td className="r gold" style={{ fontWeight: 700 }}>{show(f, v)}</td><td className="dim">{whenText(f.activation)}</td></tr>) })}</tbody></table>
          <div className="row" style={{ justifyContent: 'flex-end', marginTop: 16 }}>
            <Btn onClick={() => setReview(false)}>Keep editing</Btn>
            <Btn tone="primary" onClick={() => void applyAll()} disabled={busy} testId="confirm-apply">{busy ? 'Saving…' : 'Save changes'}</Btn>
          </div>
        </Modal>
      )}
      {history && sec && (
        <Modal title="Settings history" onClose={() => setHistory(false)} testId="versions-modal" width={640}>
          <div className="muted" style={{ marginBottom: 10 }}>Every save is a version. Restoring an old version saves it again as a new one; nothing is lost.</div>
          <table className="tbl"><thead><tr><th>Version</th><th>When (ET)</th><th className="r">Changes</th><th>Note</th><th /></tr></thead>
            <tbody>{sec.versions.map((v) => <tr key={v.version}><td className="gold" style={{ fontWeight: 700 }}>v{v.version}{v.version === sec.effectiveVersion ? ' · current' : ''}</td><td>{etTime(v.ts)}</td><td className="r">{v.changes}</td><td className="dim">{v.note}</td>
              <td>{v.version !== sec.effectiveVersion && <Btn size="sm" onClick={() => setRollback(v.version)} testId={`rollback-${v.version}`}>Restore</Btn>}</td></tr>)}</tbody></table>
        </Modal>
      )}
      {rollback !== null && <ConfirmBox title={`Restore v${rollback}`} okText="Restore as new version" onCancel={() => setRollback(null)} onOk={async () => { await run('config_rollback', { version: rollback }, `Restored v${rollback} as a new version`); setRollback(null); setHistory(false) }} text="The settings of that version are saved again as a new version, with the same timing rules." />}
    </div>
  )
}

function show(f: ManifestField, v: Val | undefined): string {
  if (v === undefined || v === '') return '—'
  if (f.type === 'bool') return v ? 'On' : 'Off'
  if (f.type === 'pct' && (f.max ?? 1) <= 5 && Number.isFinite(Number(v))) return `${Math.round(Number(v) * 10000) / 100}%`
  if (f.type === 'money') return `$${Number(v).toLocaleString('en-US')}`
  if (f.type === 'minutes') return `${String(v)} min`
  if (f.type === 'seconds') return `${String(v)} s`
  return String(v)
}

function Toggle({ on, onChange, id }: { on: boolean; onChange: (v: boolean) => void; id: string }) {
  return <button type="button" role="switch" aria-checked={on} className={`switch ${on ? 'on' : ''}`} onClick={() => onChange(!on)} id={id} data-testid={id}><span /></button>
}

function FieldRow({ f, v, err, changed, onChange }: { f: ManifestField; v: Val; err?: string; changed: boolean; onChange: (v: Val) => void }) {
  const id = `cfg-${f.id}`
  const t = fieldText(f)
  const unit = f.type === 'minutes' ? 'min' : f.type === 'seconds' ? 'sec' : f.type === 'money' ? '$' : f.type === 'pct' && (f.max ?? 1) <= 5 ? '%' : ''
  let input: ReactNode
  if (f.type === 'bool') input = <Toggle on={Boolean(v)} onChange={onChange} id={id} />
  else if (f.type === 'enum') input = <select className="input" id={id} value={String(v)} onChange={(e) => onChange(e.target.value)} data-testid={id} style={{ minWidth: 130 }}>{enumOptions(f).map((o) => <option key={o} value={o}>{o}</option>)}</select>
  else if (f.type === 'list') input = <span className="cfg-list" title={String(v)}>{String(v)}</span>
  else if (f.type === 'pct' && (f.max ?? 1) <= 5) {
    const shownV = v === '' ? '' : String(Math.round(Number(v) * 10000) / 100)
    input = <span className="cfg-num"><input className="input" id={id} value={Number.isFinite(Number(v)) ? shownV : String(v)} onChange={(e) => { const n = Number(e.target.value); onChange(e.target.value === '' || !Number.isFinite(n) ? e.target.value : String(n / 100)) }} inputMode="decimal" aria-invalid={Boolean(err)} data-testid={id} /><span>%</span></span>
  } else if (f.type === 'text' || f.type === 'time') input = <input className="input" id={id} style={{ width: f.type === 'time' ? 100 : 180 }} value={String(v)} onChange={(e) => onChange(e.target.value)} data-testid={id} />
  else input = <span className="cfg-num">{unit === '$' && <span>$</span>}<input className="input" id={id} value={String(v)} onChange={(e) => onChange(e.target.value)} inputMode="decimal" aria-invalid={Boolean(err)} data-testid={id} />{unit && unit !== '$' && <span>{unit}</span>}</span>
  return (
    <div className={`cfg-row ${changed ? 'changed' : ''} ${err ? 'error' : ''}`}>
      <label htmlFor={id} className="grow" title={f.id}>
        <span className="cfg-label">{t.label}</span>
        {t.help && <span className="cfg-help">{t.help}</span>}
        <span className="cfg-meta">{boundsOf(f)}{whenText(f.activation)}</span>
        {err && <span className="cfg-err">{friendlyError(err, f)}</span>}
      </label>
      {input}
    </div>
  )
}

function boundsOf(f: ManifestField): string {
  if (f.boundsText === '—' || f.boundsText === '') return ''
  if (f.type === 'pct' && (f.max ?? 1) <= 5 && f.min !== undefined && f.max !== undefined) return `${+(f.min * 100).toFixed(2)}–${+(f.max * 100).toFixed(2)}% · `
  if (f.type === 'enum' || f.type === 'list') return ''
  return `${f.boundsText} · `
}

function friendlyError(code: string, f: ManifestField): string {
  if (code.startsWith('ABOVE_MAX')) return `Too high — the most allowed is ${show(f, Number(code.split(' ')[1]))} (${code})`
  if (code.startsWith('BELOW_MIN')) return `Too low — the least allowed is ${show(f, Number(code.split(' ')[1]))} (${code})`
  if (code === 'NOT_A_NUMBER') return 'Enter a number'
  if (code === 'NOT_AN_INTEGER') return 'Enter a whole number'
  if (code === 'MUST_EXCEED_PRICE_MIN') return '“Price to” must be above “price from”'
  return code
}

function BrokersPanel() {
  const venues = useTopic<VenueView[]>('venues')
  return (
    <div className="grid" style={{ gridTemplateColumns: 'repeat(4, 1fr)', marginBottom: 10 }}>
      {(venues ?? []).map((v) => (
        <div key={v.venue} className="card flat" style={{ padding: 8 }}>
          <div className="row"><b>{VENUE_LABEL[v.venue]}</b><span className="grow" /><StatusBadge tone={v.state === 'READY' ? 'green' : v.state === 'NOT_LINKED' ? 'dim' : 'red'}>{v.state.replace('_', ' ')}</StatusBadge></div>
          <div className="row" style={{ marginTop: 6 }}>
            {v.state === 'NOT_LINKED'
              ? <Btn size="sm" tone="gold" onClick={() => toast('info', `MOCK — linking ${VENUE_LABEL[v.venue]} opens the broker OAuth flow in Phase 2`)}>Link</Btn>
              : <><Btn size="sm" onClick={() => run('venue_connect', { venue: v.venue }, `${VENUE_LABEL[v.venue]} connection test: OK (mock)`)}>Test connection</Btn><Btn size="sm" tone="red" onClick={() => toast('info', 'MOCK — unlink removes the stored credential from the OS keychain')}>Unlink</Btn></>}
          </div>
        </div>
      ))}
    </div>
  )
}

function ModePanel() {
  const mode = useMode()
  const [live, setLive] = useState(false)
  if (!mode) return null
  return (
    <div className="card flat" style={{ padding: 8, marginBottom: 10 }} data-testid="mode-panel">
      <div className="row wrap" style={{ gap: 12 }}>
        <span className="label">Environment</span>
        <Seg label="Environment" value={mode.environment} onChange={(e) => { if (e === 'live') setLive(true); else void run('set_environment', { environment: 'paper' }, 'Environment → PAPER') }} options={[{ v: 'paper', label: 'PAPER' }, { v: 'live', label: 'LIVE' }]} />
        {(['paper', 'live'] as const).map((env) => (
          <span key={env} className="row"><span className="label">Dry Run {env}</span>
            <Btn size="sm" tone={mode.dryRun[env] ? 'gold' : 'red'} onClick={() => run('set_dry_run', { environment: env, enabled: !mode.dryRun[env], confirm: true }, `Dry Run ${env}: ${mode.dryRun[env] ? 'OFF' : 'ON'}`)} testId={`dry-${env}`}>{mode.dryRun[env] ? '🛡 ON' : 'OFF'}</Btn></span>
        ))}
      </div>
      <div className="dim" style={{ marginTop: 6 }}>Dry Run sends automated entries to the SimBroker DRY book. Manual orders always reach the broker. `enabled` has no default: every change is explicit.</div>
      {live && <ConfirmBox title="Switch to LIVE" okText="Switch to live" onCancel={() => setLive(false)} onOk={async () => { await run('set_environment', { environment: 'live', confirm: true }, 'Environment → LIVE (mock)'); setLive(false) }} text="Live uses real-money accounts. Dry Run for live stays ON until you turn it off separately." />}
    </div>
  )
}

function AlertsPanel() {
  const [ch, setCh] = useState<'telegram' | 'email'>('telegram')
  const lanes = [['critical', 'Unprotected position, HALT, venue down, oversell'], ['trade', 'Fills, exits, receipts'], ['info', 'Mode changes, digests']] as const
  return (
    <div className="grid" style={{ gridTemplateColumns: '1fr 1fr', marginBottom: 10 }} data-testid="alerts-panel">
      <div className="card flat" style={{ padding: 8 }}>
        <div className="label" style={{ marginBottom: 6 }}>Channels</div>
        <div className="row" style={{ marginBottom: 4 }}><b>Telegram</b><StatusBadge tone="dim">not paired</StatusBadge><span className="grow" /><Btn size="sm" onClick={() => toast('info', 'MOCK — pairing shows a one-time code to send to the Intellect bot')}>Pair</Btn></div>
        <div className="row" style={{ marginBottom: 8 }}><b>Email</b><StatusBadge tone="dim">not verified</StatusBadge><span className="grow" /><Btn size="sm" onClick={() => toast('info', 'MOCK — a verification link would be emailed')}>Verify</Btn></div>
        <table className="tbl"><thead><tr><th>Lane</th><th>Telegram</th><th>Email</th></tr></thead>
          <tbody>{lanes.map(([l, d]) => <tr key={l}><td title={d}>{l}</td><td><span className="badge green">✓</span></td><td>{l === 'info' ? <span className="badge dim">digest</span> : <span className="badge green">✓</span>}</td></tr>)}</tbody></table>
      </div>
      <div className="card flat" style={{ padding: 8 }}>
        <div className="row" style={{ marginBottom: 6 }}><span className="label">Preview</span><Seg label="Preview channel" value={ch} onChange={setCh} options={[{ v: 'telegram', label: 'Telegram' }, { v: 'email', label: 'Email' }]} /><span className="grow" />
          <Btn size="sm" tone="gold" onClick={async () => { const r = await getClient().command('alert_test', { channel: ch }); toast(r.ok ? 'info' : 'err', r.ok ? `Test ${ch}: MOCK — not sent` : r.message) }} testId="test-send">Test Send</Btn></div>
        <pre className="mono" style={{ whiteSpace: 'pre-wrap', margin: 0, padding: 8, background: 'var(--bg-input)', borderRadius: 6, fontSize: 10 }}>{ch === 'telegram'
          ? '🟢 FILL · SPX 5900C\nBUY 10 @ 4.00 · IBKR ····4567\nTarget 4.20 (+5%) placed · DAY shield armed\nT-7F3K2Q · 10:41:12 ET'
          : 'Subject: [Intellect] FILL SPX 5900C — BUY 10 @ 4.00\n\nAccount IBKR ····4567 (PAPER)\nTarget 4.20 placed, Day Shield armed.\nTrade T-7F3K2Q at 10:41:12 ET.\n\nAccount numbers are masked (alerts.mask_account).'}</pre>
        <div className="amber" style={{ marginTop: 6, fontSize: 10 }}>MOCK — not sent. The prototype makes no network calls.</div>
      </div>
    </div>
  )
}

function UpdatesPanel() {
  const backups = ['2026-11-11 17:30 ET · 4.1 MB', '2026-11-10 17:30 ET · 4.0 MB', '2026-11-07 17:30 ET · 3.8 MB']
  return (
    <div className="grid" style={{ gridTemplateColumns: '1fr 1fr', marginBottom: 10 }}>
      <div className="card flat" style={{ padding: 8 }}>
        <div className="row"><span className="label">Installed</span><b className="mono">2.0.0-proto.1</b><span className="grow" /><Btn size="sm" onClick={() => toast('info', 'MOCK — update check uses the signed release feed in Phase 2')}>Check for updates</Btn></div>
        <div className="dim" style={{ marginTop: 6 }}>What's new: the 7-page prototype on deterministic mock data. Updates are signed; the installer never ships a database or credentials.</div>
      </div>
      <div className="card flat" style={{ padding: 8 }}>
        <div className="row" style={{ marginBottom: 4 }}><span className="label">Backups</span><span className="grow" /><Btn size="sm" onClick={() => toast('info', 'MOCK — backup created')}>Create</Btn><Btn size="sm" onClick={() => toast('info', 'MOCK — support bundle excludes credentials and account numbers')}>Support bundle</Btn><Btn size="sm" onClick={() => useUi.getState().set({ diagnosticsOpen: true })}>Doctor →</Btn></div>
        {backups.map((b) => <div key={b} className="row"><span className="mono grow">{b}</span><Btn size="sm" onClick={() => toast('info', 'MOCK — restore needs the engine stopped')}>Restore</Btn></div>)}
      </div>
    </div>
  )
}

function exportBundle(sections: ConfigSectionView[]) {
  const values = Object.assign({}, ...sections.map((s) => s.values))
  const blob = new Blob([JSON.stringify({ format: 'intellect-config/1', version: sections[0]?.effectiveVersion, signed: false, values }, null, 1)], { type: 'application/json' })
  const a = document.createElement('a')
  a.href = URL.createObjectURL(blob); a.download = `intellect-config-v${sections[0]?.effectiveVersion ?? 0}.json`; a.click()
  setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  toast('info', 'Exported (unsigned in the prototype; Phase 2 signs bundles)')
}

async function importBundle(file: File) {
  try {
    const j = JSON.parse(await file.text()) as { values?: Record<string, Val> }
    const by = new Map<string, Record<string, Val>>()
    let unknown = 0
    for (const [id, v] of Object.entries(j.values ?? {})) { const f = BY_ID.get(id); if (!f) { unknown++; continue } by.set(f.sectionKey, { ...(by.get(f.sectionKey) ?? {}), [id]: v }) }
    for (const [section, values] of by) await getClient().command('config_save_draft', { section, values })
    toast('ok', `Imported as drafts in ${by.size} section(s)${unknown ? ` · ${unknown} unknown field(s) ignored` : ''}`)
  } catch { toast('err', 'Import failed: not a config bundle') }
}
