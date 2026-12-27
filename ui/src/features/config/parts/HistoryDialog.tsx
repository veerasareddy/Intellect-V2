import { useEffect, useState } from 'react'
import { fetchHistory, type SettingsHistory } from '@/data/settings'
import { etDateTime } from '@/shared/etTime'
import { failureText } from '@/shared/failureText'
import { useCommandLock } from '@/shared/locks'
import { useModal } from '@/shared/useModal'
import styles from './Dialog.module.css'
type State = { readonly status: 'loading' } | { readonly status: 'ready'; readonly versions: SettingsHistory } | { readonly status: 'failed'; readonly message: string }
interface Props { readonly open: boolean; readonly version: number; readonly aside: string; readonly onClose: () => void; readonly onRestore: (version: number) => void }
const show = (v: string | boolean): string => (typeof v === 'boolean' ? (v ? 'on' : 'off') : v === '' ? '—' : v)
/** Every saved version, newest first, with what each one changed. Restoring one saves its values as a new version; the old one is never edited (REQ-CFG-003). */
export function HistoryDialog({ open, version, aside, onClose, onRestore }: Props) {
  const ref = useModal(open)
  const [state, setState] = useState<State>({ status: 'loading' })
  const lock = useCommandLock()
  useEffect(() => {
    if (!open) return
    let alive = true
    setState({ status: 'loading' })
    void fetchHistory().then((r) => { if (alive) setState(r.ok ? { status: 'ready', versions: r.data.versions } : { status: 'failed', message: failureText(r.failure) }) })
    return () => { alive = false }
  }, [open, version])
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby="history-title" onCancel={(e) => { e.preventDefault(); onClose() }}>
      <h2 id="history-title" className={styles.title}>History</h2>
      <p className={styles.note}>Each save is a new version. Open a version to see what it changed.{aside}</p>
      {state.status === 'loading' ? <p className={styles.note} role="status">Loading the history…</p> : null}
      {state.status === 'failed' ? <p className={styles.problem} role="alert">{state.message}</p> : null}
      {state.status === 'ready' ? (
        <div className={styles.scroll}>
          {state.versions.map((v) => (
            <details key={v.version} className={styles.item}>
              <summary>
                <span className={styles.version}>v{v.version}</span>
                {v.current ? <span className={styles.current}>in force</span> : null}
                <span className={styles.meta}>{etDateTime(v.saved_at)} · {v.changes} {v.changes === 1 ? 'change' : 'changes'}</span>
                <span>{v.note}</span>
                <button type="button" className={styles.restore} {...lock(v.current, v.current ? 'This version is in force.' : undefined)}aria-label={`Restore version ${String(v.version)}`} onClick={(e) => { e.preventDefault(); onRestore(v.version) }}>Restore</button>
              </summary>
              {v.changed.length === 0 ? <p className={styles.note}>Nothing recorded as changed.</p> : <ul className={styles.list}>{v.changed.map((c) => <li key={c.id}>{c.label}{c.item_label !== null && !c.label.includes(c.item_label) ? ` (${c.item_label})` : ''}: {show(c.from)} → {show(c.to)}</li>)}</ul>}
            </details>
          ))}
        </div>
      ) : null}
      <div className={styles.actions}><button type="button" className={styles.cancel} onClick={onClose}>Close</button></div>
    </dialog>
  )
}
