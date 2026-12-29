import { useMemo, useState, type ReactNode } from 'react'
import type { Edits } from '@/data/config/fields'
import { ALERTS, CONNECTIONS, SIGN_IN, type Settings } from '@/data/config/view'
import { Chip } from '@/shared/Chip'
import { CommandBanner } from '@/shared/CommandBanner'
import { downloadText } from '@/shared/download'
import { PageHeader } from '@/shared/PageHeader'
import { useShell } from '@/shared/shell'
import { AlertsPanel } from './alerts/AlertsPanel'
import { Connections } from './connect/Connections'
import { countBySection } from './logic/edits'
import { namesOf } from './logic/names'
import { typedProblems } from './logic/problems'
import type { Prepared } from './logic/prepare'
import { receiptOf, type Receipt } from './logic/receipt'
import { search } from './logic/search'
import type { Settled } from './logic/settle'
import type { Config } from './logic/store'
import type { ConfigState, Step } from './logic/state'
import { AppliedReceipt } from './parts/AppliedReceipt'
import { ChangeDialog } from './parts/ChangeDialog'
import { HistoryDialog } from './parts/HistoryDialog'
import { ImportDialog } from './parts/ImportDialog'
import { Nav } from './parts/Nav'
import { Results } from './parts/Results'
import { SectionView } from './parts/SectionView'
import { Toolbar, type Dialog } from './parts/Toolbar'
import { WaitingList } from './parts/WaitingList'
import { SignIn } from './signin/SignIn'
import { Studio } from './studio/Studio'
import { useConfig } from './useConfig'
import styles from './ConfigPage.module.css'
interface Banner { readonly kind: 'ok' | 'error'; readonly text: string }
type Make = (() => Promise<Step<Prepared>>) | null
interface BodyProps { readonly config: Config | null; readonly state: ConfigState; readonly s: Settings }
/** Why nothing can be saved now; null where something can. Nothing is saved from values that may be old (CR-125). */
function frozen(config: Config | null, state: ConfigState, s: Settings): string | null {
  if (config === null) return 'The settings are read from the engine of the app. This window has none.'
  if (s.version === null) return 'The settings have not been read yet.'
  if (state.lost !== null) return `The values on this page may be old: ${state.lost} Nothing is saved until the page is in step again.`
  if (state.unread !== null) return `The settings could not be read again: ${state.unread} Nothing is saved from values that may be old.`
  return state.played === true ? 'A played day is loaded. Its settings are shown and cannot be changed (SESSION_LOADED).' : null
}
/** What a section shows: the alert routing, the broker and message cards, the sign-in, or its settings. */
function Main({ at, s, edits, problems, onEdit, notice }: { at: string; s: Settings; edits: Edits; problems: Readonly<Record<string, string>>; onEdit: (e: Edits) => void; notice: (kind: 'ok' | 'error', text: string) => void }) {
  if (at === 'studio') return <Studio />
  const current = s.groups.flatMap((g) => g.sections).find((x) => x.key === at)
  if (current === undefined) return null
  const extra: ReactNode = at === ALERTS ? <AlertsPanel /> : at === CONNECTIONS ? <Connections onNotice={notice} /> : at === SIGN_IN ? <SignIn /> : undefined
  return <SectionView key={current.key} section={current} fields={s.fields.filter((f) => f.section === current.key)} edits={edits} problems={problems} onEdit={onEdit} extra={extra} />
}
function Body({ config, state, s }: BodyProps) {
  const [serverProblems, setServerProblems] = useState<Readonly<Record<string, string>>>({})
  const wanted = useShell().params.get('section')
  const [section, setSection] = useState(() => { const all = s.groups.flatMap((g) => g.sections); return wanted === 'studio' ? 'studio' : (all.find((x) => x.key === wanted)?.key ?? all[0]?.key ?? '') })
  const [query, setQuery] = useState('')
  const [dialog, setDialog] = useState<Dialog>(null)
  const [make, setMake] = useState<Make>(null)
  const [banner, setBanner] = useState<Banner | null>(null)
  const [receipt, setReceipt] = useState<Receipt | null>(null)
  const names = useMemo(() => namesOf(state.schema), [state.schema])
  const edits = state.edits
  const problems = { ...serverProblems, ...typedProblems(edits, state.schema) }
  const matches = useMemo(() => search(s.fields, query, (k) => s.groups.flatMap((g) => g.sections).find((x) => x.key === k)?.label ?? k), [s.fields, s.groups, query])
  const notice = (kind: 'ok' | 'error', text: string): void => { setBanner({ kind, text }) }
  const edit = (next: Edits): void => { config?.setEdits(next); setServerProblems((p) => Object.fromEntries(Object.entries(p).filter(([id]) => id in next))) }
  const why = frozen(config, state, s)
  const saved = (prepared: Prepared, settled: Extract<Settled, { kind: 'applied' }>): void => {
    if (prepared.kind === 'edits') config?.setEdits({})
    setServerProblems({}); setMake(null); setBanner(null)
    setReceipt(receiptOf(prepared.checked, settled.version, settled.waiting))
  }
  const doExport = (): void => {
    void config?.exported().then((r) => {
      if (!r.ok) { notice('error', `Export: ${r.text}`); return }
      downloadText(`intellect-config-v${String(r.data.version ?? 0)}.json`, r.data.text, 'application/json')
      notice('ok', `Exported version ${String(r.data.version ?? '—')} with its checksum.`)
    })
  }
  const unsaved = Object.keys(edits).length
  return (
    <div className={styles.body}>
      <CommandBanner banner={banner} onClose={() => { setBanner(null) }} />
      {receipt ? <AppliedReceipt receipt={receipt} label={names.label} onClose={() => { setReceipt(null) }} /> : null}
      {why === null ? null : <p className={styles.loading} role="status">{why}</p>}
      <WaitingList waiting={s.waiting} />
      <Toolbar s={s} unsaved={unsaved} query={query} onQuery={setQuery} onDialog={setDialog} onExport={config === null || state.played === true ? null : doExport} onReview={() => { if (config) setMake(() => () => config.edits(edits)) }} why={why} />
      <div className={styles.layout}>
        <Nav groups={s.groups} current={section} pending={countBySection(edits, s.fields)} onPick={(k) => { setSection(k); setQuery('') }} />
        <main className={styles.main}>
          {query.trim() !== '' ? <Results query={query.trim()} matches={matches} groups={s.groups} edits={edits} problems={problems} onEdit={edit} onOpen={(k) => { setSection(k); setQuery('') }} />
            : <Main at={section} s={s} edits={edits} problems={problems} onEdit={edit} notice={notice} />}
        </main>
      </div>
      <ChangeDialog make={make} names={names} convert={(typed) => config?.valuesOf(typed) ?? {}} onClose={(p) => { setServerProblems(p); setMake(null) }} onSaved={saved} />
      <HistoryDialog open={dialog === 'history'} version={s.version} names={names} read={config?.versions ?? null} onClose={() => { setDialog(null) }} onRestore={(v) => { setDialog(null); if (config) setMake(() => () => config.rollback(v)) }} />
      <ImportDialog open={dialog === 'import'} onClose={() => { setDialog(null) }} onRead={(text) => { setDialog(null); if (config) setMake(() => () => config.bundle(text)) }} />
    </div>
  )
}
/** The Configuration Console: every setting of the manifest by section with its name, what it does, its limits and when it takes effect, one Review & save, history and restore, export and import. */
export function ConfigPage() {
  const { config, state, settings } = useConfig()
  const reading = config !== null && settings.version === null
  return (
    <div className={styles.page}>
      <PageHeader title="Configuration Console" subtitle="Every section saves together as one version">
        {config !== null && settings.version !== null ? <Chip tone={state.lost === null ? 'live' : 'warn'}>{state.lost === null ? 'Settings LIVE' : 'Settings STALE'}</Chip> : null}
      </PageHeader>
      {reading && state.unread !== null ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The settings could not be read: {state.unread} <button type="button" className={styles.tool} onClick={() => { config.refresh() }}>Try again</button></div> : null}
      {reading && state.unread === null ? <p className={styles.loading} role="status">Loading the settings…</p> : null}
      {reading ? null : <Body config={config} state={state} s={settings} />}
    </div>
  )
}
