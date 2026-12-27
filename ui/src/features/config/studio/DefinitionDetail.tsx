import { useState, type SyntheticEvent } from 'react'
import { renameDefinition, type DefinitionDetail as Detail, type DefinitionRow } from '@/data/studio'
import { etDateTime } from '@/shared/etTime'
import { failureText } from '@/shared/failureText'
import { useCommandLock } from '@/shared/locks'
import { ScannerBuilder } from './builder/ScannerBuilder'
import type { Result } from './lifecycle'
import { StateBadge } from './StateBadge'
import { StrategyBuilder } from './strategy/StrategyBuilder'
import { useActions } from './useActions'
import { useCatalogue } from './useCatalogue'
import { useDefinition } from './useDefinitions'
import styles from './Studio.module.css'
interface Props { readonly row: DefinitionRow; readonly scanners: readonly DefinitionRow[]; readonly onChanged: () => void; readonly onSelect: (id: string) => void; readonly onBack: (result?: Result) => void }
const CAUSE: Readonly<Record<string, string>> = { TEMPLATE: 'starter', OWNER_EDIT: 'your edit', SCANNER_RETIRED: 'a scanner was deleted', ROLLBACK: 'rolled back', RESTORE: 'restored', IMPORT: 'imported' }
function Rename({ row, onDone }: { row: DefinitionRow; onDone: (r: Result) => void }) {
  const [name, setName] = useState(row.name)
  const lock = useCommandLock()
  const save = (e: SyntheticEvent): void => {
    e.preventDefault()
    void renameDefinition(row.id, name).then((r) => { onDone(r.ok ? { ok: true, text: 'Renamed. The name is the only thing that changed.' } : { ok: false, text: failureText(r.failure) }) })
  }
  return <form className={styles.rename} onSubmit={save}><input aria-label="Name" value={name} maxLength={60} onChange={(e) => { setName(e.target.value) }} /><button type="submit" className={styles.quiet} {...lock(name.trim() === row.name, name.trim() === row.name ? 'Type another name first.' : undefined)}>Rename</button></form>
}
function History({ detail }: { detail: Detail | null }) {
  const versions = detail?.versions ?? []
  return (
    <details className={styles.history}>
      <summary>History ({versions.length === 0 ? 'not applied yet' : `${String(versions.length)} ${versions.length === 1 ? 'version' : 'versions'}`})</summary>
      {versions.length === 0 ? <p className={styles.note}>A draft becomes version 1 when it is checked, previewed and applied.</p> : (
        <ol className={styles.versions} aria-label="Versions">{versions.map((v) => <li key={v.version}><b>Version {v.version}</b> · {CAUSE[v.cause] ?? v.cause} · plan epoch {v.plan_epoch} · {etDateTime(v.at)}</li>)}</ol>
      )}
    </details>
  )
}
/** The editor that fits the kind: the scanner editor for a scanner, the strategy editor for a strategy. A retiring or archived definition cannot be edited. */
function Editor({ row, detail, scanners, onSaved, onBack, onApplied }: { row: DefinitionRow; detail: Detail | null; scanners: readonly DefinitionRow[]; onSaved: () => void; onBack: (result?: Result) => void; onApplied: (r: Result) => void }) {
  const catalogue = useCatalogue()
  if (detail?.id !== row.id || !catalogue || row.state === 'RETIRING' || row.state === 'ARCHIVED') return null
  const key = `${detail.id}@${String(detail.version)}`
  const done = (): void => { onBack() }
  return row.kind === 'SCANNER' ? <ScannerBuilder key={key} def={detail} catalogue={catalogue} onSaved={onSaved} onDone={done} onDiscarded={onBack} onApplied={onApplied} /> : <StrategyBuilder key={key} def={detail} catalogue={catalogue} scanners={scanners} onSaved={onSaved} onDone={done} onDiscarded={onBack} onApplied={onApplied} />
}
/** One definition across the whole width: where it is and what it does, the switch for what runs, a More menu for the rest, its editor in steps, and its history. */
export function DefinitionDetail({ row, scanners, onChanged, onSelect, onBack }: Props) {
  const a = useActions(row, onChanged, onSelect)
  const feed = useDefinition(row.id, a.refresh)
  const detail = feed.state === 'ready' ? feed.value : null
  const lock = useCommandLock()
  return (
    <article className={styles.detail} aria-label={row.name}>
      <header className={styles.detailHead}>
        <button type="button" className={styles.back} onClick={() => { onBack() }}>← All {row.kind === 'STRATEGY' ? 'strategies' : 'scanners'}</button>
        <div className={styles.titles}><h3>{row.name}</h3><StateBadge state={row.state} /><span className={styles.id}>{row.kind_label} · id {row.id}</span></div>
        <div className={styles.actions}>
          {row.state === 'ACTIVE' ? <button type="button" className={styles.primary} {...lock(a.busy)} onClick={a.pause}>Pause</button> : null}
          {row.state === 'PAUSED' ? <button type="button" className={styles.primary} {...lock(a.busy)}onClick={a.resume}>Resume</button> : null}
          <details className={styles.menu}>
            <summary>More</summary>
            <div className={styles.menuBody}>
              <Rename key={row.name} row={row} onDone={a.done} />
              <button type="button" className={styles.quiet} {...lock(a.busy)} onClick={a.copy}>Duplicate</button>
            </div>
          </details>
        </div>
      </header>
      <p className={styles.bigSentence}>{row.sentence}</p>
      {a.result ? <p className={styles.result} data-ok={a.result.ok} role={a.result.ok ? 'status' : 'alert'}>{a.result.text}</p> : null}
      <Editor row={row} detail={detail} scanners={scanners} onSaved={onChanged} onBack={onBack} onApplied={a.done} />
      <History detail={detail} />
    </article>
  )
}
