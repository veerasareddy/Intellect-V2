// Config (docs/ui/wireframes/config.md, REQ-UI-024). Every widget is generated from the
// manifest that scripts/gen-manifest.mjs builds out of docs/spec/18-config-manifest.md.
import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { getClient, useTopic } from '../../client'
import { VENUE_LABEL } from '../../contract/instrument'
import type { ConfigSectionView, VenueView } from '../../contract/live'
import { ConfirmBox, PageHeader, run, useMode } from '../../app/Shell'
import { useUi } from '../../app/store'
import { Btn, Chip, etTime, Modal, SectionCard, Seg, StatusBadge, toast } from '../../dna/components'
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
function label(f: ManifestField) {
  const noItem = f.item ? f.id.replace(`.${f.item}`, '') : f.id
  return noItem.split('.').slice(1).join(' · ').replace(/_/g, ' ')
}

export default function ConfigPage() {
  const sections = useTopic<ConfigSectionView[]>('config')
  const want = useUi((s) => s.configSection), set = useUi((s) => s.set)
  const page = useUi((s) => s.page)
  const [key, setKey] = useState('strategies_lanes')
  const [edits, setEdits] = useState<Record<string, Record<string, Val>>>({})
  const [errors, setErrors] = useState<Record<string, string>>({})
  const [modal, setModal] = useState<null | 'diff' | 'versions' | 'audit'>(null)
  const [rollback, setRollback] = useState<number | null>(null)
  const [advanced, setAdvanced] = useState(false)
  useEffect(() => { if (want) { setKey(want); set({ configSection: null }) } }, [want, set])
  const sec = sections?.find((s) => s.sectionKey === key)
  const fields = useMemo(() => FIELDS.filter((f) => f.sectionKey === key), [key])
  const mine = edits[key] ?? {}
  const dirtyLocal = Object.keys(mine).length > 0

  const value = (id: string): Val => (id in mine ? mine[id]! : sec?.draft && id in sec.draft ? sec.draft[id]! : sec?.values[id] ?? '')
  const edit = (id: string, v: Val) => setEdits((e) => ({ ...e, [key]: { ...(e[key] ?? {}), [id]: v } }))
  const normalized = () => Object.fromEntries(Object.entries(mine).map(([id, v]) => [id, NUMERIC.has(BY_ID.get(id)?.type ?? '') && typeof v === 'string' && v.trim() !== '' && Number.isFinite(Number(v)) ? Number(v) : v]))

  const saveDraft = async () => {
    if (!dirtyLocal) return true
    const r = await run('config_save_draft', { section: key, values: normalized() }, `Draft saved · ${sec?.section}`)
    if (r.ok) setEdits((e) => ({ ...e, [key]: {} }))
    return r.ok
  }
  const validate = async () => {
    if (!(await saveDraft())) return false
    const r = await getClient().command('config_validate', { section: key })
    if (r.ok) { setErrors({}); toast('ok', 'Validation passed'); return true }
    setErrors(r.evidence as Record<string, string>); toast('err', `${r.reason_code}: ${Object.keys(r.evidence).length} field(s)`); return false
  }
  const apply = async () => {
    if (!(await validate())) return
    const r = await run('config_apply', { section: key, note: `apply ${key}` })
    if (r.ok) toast('ok', `Applied as v${String(r.data?.version)} — activation per field (NEXT_TRADE fields wait for the next entry)`)
  }

  useEffect(() => {
    if (page !== 'config') return
    const k = (e: KeyboardEvent) => { if ((e.ctrlKey || e.metaKey) && e.key === 's') { e.preventDefault(); void saveDraft() } }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  })

  const basicCount = fields.filter((f) => isBasic(f, fields.length)).length
  const groups = useMemo(() => {
    const m = new Map<string, ManifestField[]>()
    for (const f of fields) { if (!advanced && !isBasic(f, fields.length)) continue; const g = f.item ?? '—'; m.set(g, [...(m.get(g) ?? []), f]) }
    return [...m.entries()]
  }, [fields, advanced])
  const draftChanges = sec?.draft ? Object.keys(sec.draft).filter((id) => sec.draft![id] !== sec.values[id]).length : 0
  const allErrors = { ...(sec?.errors ?? {}), ...errors }

  return (
    <div className="page" data-testid="config-page">
      <PageHeader title="Configuration">
        {sec && <Chip tone="gold" testId="version-badge">effective v{sec.effectiveVersion}{sec.draftVersion ? ` · draft v${sec.draftVersion} (${draftChanges} change${draftChanges === 1 ? '' : 's'})` : ''}{dirtyLocal ? ' · unsaved' : ''}</Chip>}
        <span className="grow" />
        <Btn size="sm" onClick={() => exportBundle(sections ?? [])} testId="export">Export</Btn>
        <label className="btn sm" style={{ cursor: 'pointer' }}>Import<input type="file" accept="application/json" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) void importBundle(f); e.target.value = '' }} /></label>
      </PageHeader>
      <div className="grid" style={{ gridTemplateColumns: '200px minmax(0,1fr)', alignItems: 'start' }}>
        <nav className="card" style={{ padding: 6 }} aria-label="Config sections" data-testid="config-sections">
          {GROUPS.map((g) => (
            <div key={g.name} style={{ marginBottom: 8 }}>
              <div className="label" style={{ padding: '4px 8px' }}>{g.name}</div>
              {g.keys.map((k) => sections?.find((x) => x.sectionKey === k)).filter(Boolean).map((s) => (
            <button key={s!.sectionKey} type="button" aria-current={s!.sectionKey === key ? 'true' : undefined}
              style={{ display: 'flex', width: '100%', alignItems: 'center', gap: 6, padding: '6px 8px 6px 14px', border: 'none', borderRadius: 6, background: s!.sectionKey === key ? 'var(--gold-soft)' : 'transparent', color: s!.sectionKey === key ? 'var(--gold)' : 'var(--text-muted)', textAlign: 'left', fontWeight: 700 }}
              onClick={() => { setKey(s!.sectionKey); setErrors({}); setAdvanced(false) }} data-testid={`section-${s!.sectionKey}`}>
              <span className="grow">{s!.section}</span>
              {(s!.draft || Object.keys(edits[s!.sectionKey] ?? {}).length > 0) && <span className="dot" style={{ color: 'var(--amber)' }} title="Draft differs from effective" />}
            </button>
              ))}
            </div>
          ))}
        </nav>
        <div className="col">
          {sec && <SectionCard title={sec.section} testId={`config-${key}`} right={<span className="dim">{fields.length} fields</span>}>
            <div className="row wrap" style={{ marginBottom: 10 }}>
              <Btn tone="gold" onClick={() => void saveDraft()} disabled={!dirtyLocal} testId="save-draft" title="Ctrl+S">Save draft</Btn>
              <Btn onClick={() => void validate()} disabled={!dirtyLocal && !sec.draft} testId="validate">Validate</Btn>
              <Btn tone="primary" onClick={() => void apply()} disabled={!dirtyLocal && !sec.draft} testId="apply">Apply</Btn>
              <Btn onClick={async () => { setEdits((e) => ({ ...e, [key]: {} })); setErrors({}); if (sec.draft) await run('config_discard', { section: key }, 'Draft discarded') }} disabled={!dirtyLocal && !sec.draft}>Discard</Btn>
              <span style={{ width: 10 }} />
              <Btn size="sm" onClick={() => setModal('diff')} disabled={!dirtyLocal && !sec.draft}>Diff</Btn>
              <Btn size="sm" onClick={() => setModal('versions')} testId="versions">Versions</Btn>
              <Btn size="sm" onClick={() => setModal('audit')}>Audit</Btn>
            </div>
            <div className="dim" style={{ marginBottom: 12, fontSize: 12 }}>Each field says when it takes effect. Open trades keep the version they entered with.</div>
            {key === 'brokers_and_routing' && <BrokersPanel />}
            {key === 'mode' && <ModePanel />}
            {key === 'alerts' && <AlertsPanel />}
            {key === 'updates_and_backups' && <UpdatesPanel />}
            <div className="row" style={{ marginBottom: 8 }}>
              <Seg label="Field level" value={advanced ? 'all' : 'basic'} onChange={(v) => setAdvanced(v === 'all')} options={[{ v: 'basic', label: `Basic ${basicCount}` }, { v: 'all', label: `All ${fields.length}` }]} testId="level-toggle" />
              {!advanced && fields.length > basicCount && <span className="dim">{fields.length - basicCount} advanced fields hidden</span>}
            </div>
            <div className="grid" style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(330px, 1fr))' }}>
              {groups.map(([g, fs]) => (
                <div key={g} className="card flat" style={{ padding: 8 }} data-testid={`group-${g}`}>
                  {g !== '—' && <div className="row" style={{ marginBottom: 6 }}><b className="gold mono">{g}</b><span className="grow" /><span className="dim">{fs.length}</span></div>}
                  {fs.map((f) => <FieldRow key={f.id} f={f} v={value(f.id)} err={allErrors[f.id]} changed={f.id in mine || Boolean(sec.draft && f.id in sec.draft && sec.draft[f.id] !== sec.values[f.id])} onChange={(v) => edit(f.id, v)} />)}
                </div>
              ))}
            </div>
          </SectionCard>}
        </div>
      </div>
      {modal === 'diff' && sec && (
        <Modal title={`Diff · ${sec.section}`} onClose={() => setModal(null)} testId="diff-modal">
          <table className="tbl"><thead><tr><th>Field</th><th className="r">Effective</th><th className="r">Draft</th></tr></thead>
            <tbody>{Object.entries({ ...(sec.draft ?? {}), ...normalized() }).filter(([id, v]) => v !== sec.values[id]).map(([id, v]) => <tr key={id}><td>{id}</td><td className="r dim">{String(sec.values[id])}</td><td className="r gold">{String(v)}</td></tr>)}</tbody></table>
        </Modal>
      )}
      {(modal === 'versions' || modal === 'audit') && sec && (
        <Modal title={modal === 'versions' ? 'Versions' : 'Audit log'} onClose={() => setModal(null)} testId="versions-modal" width={600}>
          <table className="tbl"><thead><tr><th>Version</th><th>Time ET</th><th>Who</th><th className="r">Changes</th><th>Note</th>{modal === 'versions' && <th />}</tr></thead>
            <tbody>{sec.versions.map((v) => <tr key={v.version}><td className="gold">v{v.version}</td><td>{etTime(v.ts)}</td><td className="dim">owner</td><td className="r">{v.changes}</td><td className="dim">{v.note}</td>
              {modal === 'versions' && <td>{v.version !== sec.effectiveVersion && <Btn size="sm" onClick={() => setRollback(v.version)} testId={`rollback-${v.version}`}>Rollback</Btn>}</td>}</tr>)}</tbody></table>
        </Modal>
      )}
      {rollback !== null && <ConfirmBox title={`Rollback to v${rollback}`} okText="Apply as new version" onCancel={() => setRollback(null)} onOk={async () => { await run('config_rollback', { version: rollback }, `Rolled back to v${rollback} as a new version`); setRollback(null); setModal(null) }} text="Rollback never edits history: the old values are applied as a new version, with the same activation rules." />}
    </div>
  )
}

function FieldRow({ f, v, err, changed, onChange }: { f: ManifestField; v: Val; err?: string; changed: boolean; onChange: (v: Val) => void }) {
  const id = `cfg-${f.id}`
  let input: ReactNode
  if (f.type === 'bool') input = <button type="button" className={`btn sm ${v ? 'green' : ''}`} aria-pressed={Boolean(v)} onClick={() => onChange(!v)} id={id} data-testid={id}>{v ? 'ON' : 'OFF'}</button>
  else if (f.type === 'enum') input = <select className="input" id={id} value={String(v)} onChange={(e) => onChange(e.target.value)} data-testid={id}>{enumOptions(f).map((o) => <option key={o} value={o}>{o}</option>)}</select>
  else if (f.type === 'list') input = <span className="mono dim" style={{ maxWidth: 170, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={String(v)}>{String(v)}</span>
  else if (f.type === 'pct' && (f.max ?? 1) <= 5) {
    // Fractions are stored (0.25) and shown as percent (25 %).
    const shown = v === '' ? '' : String(Math.round(Number(v) * 10000) / 100)
    input = <span className="row" style={{ gap: 4 }}><input className="input" id={id} style={{ width: 76, textAlign: 'right', borderColor: err ? 'var(--red)' : undefined }} value={Number.isFinite(Number(v)) ? shown : String(v)} onChange={(e) => { const n = Number(e.target.value); onChange(e.target.value === '' || !Number.isFinite(n) ? e.target.value : String(n / 100)) }} inputMode="decimal" aria-invalid={Boolean(err)} data-testid={id} /><span className="dim">%</span></span>
  }
  else input = <input className="input" id={id} style={{ width: f.type === 'text' ? 150 : 90, textAlign: f.type === 'text' ? 'left' : 'right', borderColor: err ? 'var(--red)' : undefined }} value={String(v)} onChange={(e) => onChange(e.target.value)} inputMode={NUMERIC.has(f.type) ? 'decimal' : undefined} aria-invalid={Boolean(err)} data-testid={id} />
  return (
    <div className="row" style={{ padding: '3px 0', borderBottom: '1px solid rgba(30,41,59,0.5)' }}>
      <label htmlFor={id} className="grow" style={{ color: changed ? 'var(--gold)' : undefined }} title={`${f.id} · ${f.req}`}>{label(f)}
        <div className="dim" style={{ fontSize: 10.5, marginTop: 1 }}>{f.boundsText !== '—' ? `${f.boundsText} · ` : ''}<span className={f.activation === 'HOT' ? 'green' : f.activation === 'RESTART' ? 'red' : 'amber'}>{f.activation === 'HOT' ? 'applies now' : f.activation === 'NEXT_TRADE' ? 'next trade' : f.activation === 'NEXT_FLAT' ? 'when flat' : 'restart'}</span></div>
        {err && <div className="red" style={{ fontSize: 9 }}>{err}</div>}
      </label>
      {input}
    </div>
  )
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
