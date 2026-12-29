import { useEffect, useState } from 'react'
import type { ConfigVersions } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import { etDateTime } from '@/shared/etTime'
import { useCommandLock } from '@/shared/locks'
import { useModal } from '@/shared/useModal'
import { why } from '../logic/state'
import type { Names } from '../logic/names'
import styles from './Dialog.module.css'
type State = { readonly status: 'loading' } | { readonly status: 'ready'; readonly versions: ConfigVersions['versions'] } | { readonly status: 'failed'; readonly text: string }
interface Props {
  readonly open: boolean
  /** The latest version, which is in force. */
  readonly version: number | null
  readonly names: Names
  /** Null where there is no engine. */
  readonly read: (() => Promise<Answer<ConfigVersions>>) | null
  readonly onClose: () => void
  readonly onRestore: (version: number) => void
}
const CAUSE: Readonly<Record<string, string>> = { DEFAULTS: 'The shipped settings', OWNER_EDIT: 'Saved by you', ROLLBACK: 'An earlier version put back', IMPORT: 'Imported from a bundle', UPDATE: 'Changed by an update' }
/** Every saved version, newest first, with what each one changed. Restoring one saves its values as a new version; the old one is never edited (REQ-CFG-003). */
export function HistoryDialog({ open, version, names, read, onClose, onRestore }: Props) {
  const ref = useModal(open)
  const [state, setState] = useState<State>({ status: 'loading' })
  const lock = useCommandLock()
  useEffect(() => {
    if (!open) return
    if (read === null) { setState({ status: 'failed', text: 'This window has no engine, so there is no history to read.' }); return }
    let alive = true
    setState({ status: 'loading' })
    void read().then((answer) => { if (alive) setState(answer.kind === 'answer' ? { status: 'ready', versions: [...answer.data.versions].sort((a, b) => b.version - a.version) } : { status: 'failed', text: why(answer) }) })
    return () => { alive = false }
  }, [open, version, read])
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby="history-title" onCancel={(e) => { e.preventDefault(); onClose() }}>
      <h2 id="history-title" className={styles.title}>History</h2>
      <p className={styles.note}>Each save is a new version. Open a version to see what it changed.</p>
      {state.status === 'loading' ? <p className={styles.note} role="status">Loading the history…</p> : null}
      {state.status === 'failed' ? <p className={styles.problem} role="alert">{state.text}</p> : null}
      {state.status === 'ready' ? (
        <div className={styles.scroll}>
          {state.versions.map((v) => (
            <details key={v.version} className={styles.item}>
              <summary>
                <span className={styles.version}>v{v.version}</span>
                {v.version === version ? <span className={styles.current}>latest</span> : null}
                <span className={styles.meta}>{etDateTime(v.applied)} · {v.changes.length} {v.changes.length === 1 ? 'change' : 'changes'}</span>
                <span>{CAUSE[v.cause] ?? v.cause}</span>
                <button type="button" className={styles.restore} {...lock(v.version === version, v.version === version ? 'This is the latest version.' : undefined)} aria-label={`Restore version ${String(v.version)}`} onClick={(e) => { e.preventDefault(); onRestore(v.version) }}>Restore</button>
              </summary>
              {v.changes.length === 0 ? <p className={styles.note}>Nothing recorded as changed.</p> : <ul className={styles.list}>{v.changes.map((c) => <li key={c.field}>{names.label(c.field)}: {names.show(c.field, c.old)} → {names.show(c.field, c.new)}{c.reason === null ? '' : ` (${c.reason})`}</li>)}</ul>}
            </details>
          ))}
        </div>
      ) : null}
      <div className={styles.actions}><button type="button" className={styles.cancel} onClick={onClose}>Close</button></div>
    </dialog>
  )
}
