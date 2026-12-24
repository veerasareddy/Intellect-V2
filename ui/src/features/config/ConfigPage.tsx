import { useMemo, useState, type ReactNode } from 'react'
import { fetchBundle, restoreVersion, type Applied, type Edits, type Settings } from '@/data/settings'
import { Chip } from '@/shared/Chip'
import { CommandBanner } from '@/shared/CommandBanner'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { downloadText } from '@/shared/download'
import { etDateTime } from '@/shared/etTime'
import { failureText } from '@/shared/failureText'
import { PageHeader } from '@/shared/PageHeader'
import { useShell } from '@/shared/shell'
import { AlertsPanel } from './alerts/AlertsPanel'
import { Connections } from './connect/Connections'
import { countBySection } from './logic/edits'
import { search } from './logic/search'
import { AppliedReceipt } from './parts/AppliedReceipt'
import { EngineNotice } from './parts/EngineNotice'
import { EngineRowContext } from './parts/engineRow'
import { HistoryDialog } from './parts/HistoryDialog'
import { ImportDialog } from './parts/ImportDialog'
import { Nav } from './parts/Nav'
import { Results } from './parts/Results'
import { ReviewDialog } from './parts/ReviewDialog'
import { SectionView } from './parts/SectionView'
import { StudioWorkspace } from './studio/StudioWorkspace'
import { useKeep } from './useKeep'
import { useSettings } from './useSettings'
import styles from './ConfigPage.module.css'
type Dialog = 'review' | 'history' | 'import' | null
interface Banner { readonly kind: 'ok' | 'error'; readonly text: string }
const openTrades = (v: readonly number[]): string => (v.length === 0 ? 'none open' : v.length === 1 ? `v${String(v[0])}` : `v${String(v[0])}–v${String(v[v.length - 1])}`)
function Status({ s, unsaved }: { s: Settings; unsaved: number }) {
  const v = s.versions
  return (
    <div className={styles.chips}>
      <Chip tone="neutral">Saved v{v.saved} · {etDateTime(v.saved_at)}</Chip>
      <Chip tone={s.restart_pending.length === 0 ? 'live' : 'warn'}>{s.restart_pending.length === 0 ? `In force v${String(v.effective)}` : `${String(s.restart_pending.length)} wait for a restart`}</Chip>
      <Chip tone="neutral">Open trades: {openTrades(v.open_trades)}</Chip>
      <Chip tone={unsaved === 0 ? 'neutral' : 'warn'}>{unsaved === 0 ? 'No unsaved edits' : `${String(unsaved)} unsaved ${unsaved === 1 ? 'edit' : 'edits'}`}</Chip>
    </div>
  )
}
interface ToolbarProps { readonly s: Settings; readonly unsaved: number; readonly query: string; readonly onQuery: (q: string) => void; readonly onDialog: (d: Dialog) => void; readonly onExport: () => void }
/** The bar above the sections: the versions in force, search, History, Export, Import, and the one Review & save. */
function Toolbar({ s, unsaved, query, onQuery, onDialog, onExport }: ToolbarProps) {
  return (
    <div className={styles.bar}>
      <Status s={s} unsaved={unsaved} />
      <input className={styles.search} type="search" placeholder="Search all settings…" aria-label="Search settings" value={query} onChange={(e) => { onQuery(e.target.value) }} />
      <button type="button" className={styles.tool} onClick={() => { onDialog('history') }}>History</button>
      <button type="button" className={styles.tool} onClick={onExport}>Export</button>
      <button type="button" className={styles.tool} onClick={() => { onDialog('import') }}>Import</button>
      <button type="button" className={styles.save} disabled={unsaved === 0} onClick={() => { onDialog('review') }}>Review & save{unsaved === 0 ? '' : ` (${String(unsaved)})`}</button>
    </div>
  )
}
/** What a section shows above its settings: the alert routing, or the broker and message cards. */
function extraFor(key: string, notice: (kind: 'ok' | 'error', text: string) => void): ReactNode {
  return key === 'alerts' ? <AlertsPanel /> : key === 'connections' ? <Connections onNotice={notice} /> : undefined
}
/** Saves the bundle of the page's settings as a file, and says what happened. */
function exportBundle(notice: (kind: 'ok' | 'error', text: string) => void, aside: string): void {
  void fetchBundle().then((r) => {
    if (!r.ok) { notice('error', `Export: ${failureText(r.failure)}`); return }
    downloadText(`intellect-config-v${String(r.data.config_version)}.json`, JSON.stringify(r.data, null, 2), 'application/json')
    notice('ok', `Exported version ${String(r.data.config_version)} with its checksum ${r.data.checksum}.${aside}`)
  })
}
/** What an import says: how much of the bundle became edits, and what did not. */
function imported(changes: Edits, skipped: number, aside: string): Banner {
  return { kind: 'ok', text: `Read ${String(Object.keys(changes).length)} changes from the bundle${skipped === 0 ? '' : `, skipped ${String(skipped)} that cannot be applied here`}. Review & save to apply them.${aside}` }
}
function Body({ s: given, reload }: { s: Settings; reload: () => void }) {
  const [edits, setEdits] = useState<Edits>({})
  const [problems, setProblems] = useState<Readonly<Record<string, string>>>({})
  const engine = useKeep(given, edits, setEdits)
  const s = engine.s
  const shown = engine.problems(problems)
  const wanted = useShell().params.get('section')
  const [section, setSection] = useState(() => { const all = s.groups.flatMap((g) => g.sections); return wanted === 'studio' ? 'studio' : (all.find((x) => x.key === wanted)?.key ?? all[0]?.key ?? '') })
  const [query, setQuery] = useState('')
  const [dialog, setDialog] = useState<Dialog>(null)
  const [restoring, setRestoring] = useState<number | null>(null)
  const [banner, setBanner] = useState<Banner | null>(null)
  const [applied, setApplied] = useState<{ readonly receipt: Applied; readonly without: string | null } | null>(null)
  const sections = useMemo(() => s.groups.flatMap((g) => g.sections), [s.groups])
  const unsaved = Object.keys(edits).length
  const matches = useMemo(() => search(s.fields, query, (k) => sections.find((x) => x.key === k)?.label ?? k), [s.fields, query, sections])
  const edit = (next: Edits): void => { engine.typing(next); setEdits(next); setProblems((p) => Object.fromEntries(Object.entries(p).filter(([id]) => id in next))) }
  /** The review is done: what the page saved has its receipt, and the engine's part goes to the engine. */
  const saved = (receipt: Applied | null): void => {
    const without = engine.change?.label ?? null
    setEdits(engine.send()); setProblems({}); setDialog(null); setBanner(null)
    setApplied(receipt && { receipt, without })
    if (receipt) reload()
  }
  const notice = (kind: 'ok' | 'error', text: string): void => { setBanner({ kind, text }) }
  const current = sections.find((x) => x.key === section) ?? sections[0]
  const restore = (): void => {
    if (restoring === null) return
    const v = restoring
    void restoreVersion(v).then((r) => {
      setRestoring(null)
      if (r.ok) { setDialog(null); notice('ok', `Version ${String(v)} was put back as the new version ${String(r.data.version)}. Your unsaved edits are still here.${engine.aside(`${engine.label} was not changed.`)}`); reload() } else notice('error', `Restore: ${failureText(r.failure)}`)
    })
  }
  return (
    <div className={styles.body}>
      <CommandBanner banner={banner} onClose={() => { setBanner(null) }} />
      {applied ? <AppliedReceipt applied={applied.receipt} without={applied.without} onClose={() => { setApplied(null) }} /> : null}
      <EngineNotice label={engine.label} value={engine.value} save={engine.save} onClose={engine.dismiss} />
      <Toolbar s={s} unsaved={unsaved} query={query} onQuery={setQuery} onDialog={setDialog} onExport={() => { exportBundle(notice, engine.aside(`Its value for ${engine.label} is not the engine’s.`)) }} />
      <div className={styles.layout}>
        <Nav groups={s.groups} current={section} pending={countBySection(edits, s.fields)} onPick={(k) => { setSection(k); setQuery('') }} />
        <main className={styles.main}>
          <EngineRowContext.Provider value={engine.row}>
            {query.trim() !== '' ? <Results query={query.trim()} matches={matches} groups={s.groups} edits={edits} problems={shown} onEdit={edit} onOpen={(k) => { setSection(k); setQuery('') }} />
              : section === 'studio' ? <StudioWorkspace />
              : current ? <SectionView key={current.key} section={current} fields={s.fields.filter((f) => f.section === current.key)} edits={edits} problems={shown} onEdit={edit} extra={extraFor(current.key, notice)} /> : null}
          </EngineRowContext.Provider>
        </main>
      </div>
      <ReviewDialog open={dialog === 'review'} edits={engine.others} engine={engine.change} onClose={(p) => { setProblems(p); setDialog(null) }} onSaved={saved} />
      <HistoryDialog open={dialog === 'history'} version={s.versions.saved} aside={engine.aside(`Changes of ${engine.label} are not listed here.`)} onClose={() => { setDialog(null) }} onRestore={setRestoring} />
      <ImportDialog open={dialog === 'import'} onClose={() => { setDialog(null) }} onRead={(changes, skipped) => { const taken = engine.taken(changes); setEdits({ ...edits, ...taken }); setDialog(null); setBanner(imported(taken, skipped.length, engine.aside(`${engine.label} is not taken from a bundle.`))) }} />
      <ConfirmDialog open={restoring !== null} title={`Restore version ${String(restoring ?? '')}?`} confirmLabel="Restore" message={`Its settings are saved as a new version. Version ${String(restoring ?? '')} itself is never edited, and trades already open keep the settings they entered under.`} onConfirm={restore} onCancel={() => { setRestoring(null) }} />
    </div>
  )
}
/** The Configuration Console: every setting by section with its name, what it does, its limits and when it takes effect, one Review & save, history and restore, export and import. */
export function ConfigPage() {
  const { feed, reload } = useSettings()
  const ready = feed.state === 'ready' ? feed : null
  return (
    <div className={styles.page}>
      <PageHeader title="Configuration Console" environment={ready?.value.environment} subtitle={ready ? `Editing ${ready.value.environment} · every section saves together` : 'Connecting…'}>
        {ready ? <Chip tone={ready.stale ? 'warn' : 'live'}>{ready.stale ? 'Settings STALE' : 'Settings LIVE'}</Chip> : null}
      </PageHeader>
      {feed.state === 'failed' ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The settings could not be loaded. The page tries again every few seconds. Nothing on this screen is a guess.</div> : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Loading the settings…</p> : null}
      {ready ? <Body s={ready.value} reload={reload} /> : null}
    </div>
  )
}
