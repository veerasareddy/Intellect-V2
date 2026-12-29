import { useState } from 'react'
import type { Values } from '@/data/config/engine'
import type { Edits } from '@/data/config/fields'
import { useCommandLock } from '@/shared/locks'
import { useModal } from '@/shared/useModal'
import type { Names } from '../logic/names'
import type { Prepared } from '../logic/prepare'
import type { Settled } from '../logic/settle'
import type { Step } from '../logic/state'
import { useChange } from '../useChange'
import { ChangeRows } from './ChangeRows'
import styles from './Dialog.module.css'
interface Props {
  /** The check of the change, to be asked for when the dialog opens; null while it is closed. */
  readonly make: (() => Promise<Step<Prepared>>) | null
  readonly names: Names
  /** The values of what the owner typed, in the stored unit. */
  readonly convert: (edits: Edits) => Values
  readonly onClose: (problems: Readonly<Record<string, string>>) => void
  readonly onSaved: (prepared: Prepared, settled: Extract<Settled, { kind: 'applied' }>) => void
}
const needsPassword = (p: Prepared): boolean => p.checked.fields.some((f) => f.reauth !== null) || p.checked.strategies.some((s) => s.reauth !== null)
const isFixable = (p: Prepared): boolean => p.correct !== null && p.checked.fields.some((f) => f.problem !== null)
function summary(p: Prepared): string {
  const count = p.checked.fields.length
  const differ = `${String(count)} ${count === 1 ? 'setting differs' : 'settings differ'} from now.`
  if (p.kind === 'restore') return `Its settings are saved as a new version. The old version itself is never edited, and trades already open keep the settings they entered under. ${differ}`
  if (p.kind === 'import') return `${differ} Nothing is saved until you save this.`
  return `${String(count)} ${count === 1 ? 'change' : 'changes'}, saved together as one new version, or none.`
}
const verb = (p: Prepared | null): string => (p?.kind === 'restore' ? 'Restore' : p?.kind === 'import' ? 'Import' : 'Save and apply')
function Notes({ prepared, fixing, message }: { prepared: Prepared; fixing: boolean; message: string | null }) {
  return (
    <>
      <p className={styles.note}>{summary(prepared)}</p>
      {prepared.checked.valid ? null : <p className={styles.problem} role="alert">{fixing ? 'A value is outside what is allowed today. Correct it and check again; nothing has been saved.' : 'Some changes are refused, or nothing would change. Go back and fix them. Nothing has been saved.'}</p>}
      {message ? <p className={styles.problem} role="alert">{message}</p> : null}
    </>
  )
}
type Change = ReturnType<typeof useChange>
function Checking({ state }: { state: Change['state'] }) {
  if (state.status === 'checking') return <p className={styles.note} role="status">Checking this change with the engine…</p>
  return state.status === 'failed' ? <p className={styles.problem} role="alert">{state.text}</p> : null
}
interface ActionsProps { readonly ready: Prepared | null; readonly r: Change; readonly blocked: boolean; readonly onBack: () => void; readonly onSave: () => void }
function Actions({ ready, r, blocked, onBack, onSave }: ActionsProps) {
  const lock = useCommandLock()
  return (
    <div className={styles.actions}>
      <button type="button" className={styles.cancel} onClick={onBack} disabled={r.saving}>{ready === null ? 'Close' : 'Back'}</button>
      {ready !== null && isFixable(ready) ? <button type="button" className={styles.submit} disabled={Object.keys(r.corrections).length === 0} onClick={r.again}>Check again</button> : null}
      <button type="button" className={styles.submit} {...lock(blocked)} onClick={onSave}>{r.saving ? 'Saving…' : verb(ready)}</button>
    </div>
  )
}
interface ContentProps { readonly ready: Prepared; readonly r: Change; readonly names: Names; readonly asks: boolean; readonly password: string; readonly onPassword: (text: string) => void }
function Content({ ready, r, names, asks, password, onPassword }: ContentProps) {
  const fixing = isFixable(ready)
  return (
    <>
      <ChangeRows checked={ready.checked} names={names} refused={r.refused} correcting={fixing ? { values: r.corrections, onChange: (id, text) => { r.correct({ ...r.corrections, [id]: text }) } } : null} />
      <Notes prepared={ready} fixing={fixing} message={r.message} />
      {asks ? <label className={styles.field}><span>Your password, asked for again because this change raises a limit</span><input type="password" autoComplete="current-password" value={password} onChange={(e) => { onPassword(e.target.value) }} /></label> : null}
    </>
  )
}
/** The one step that checks a change and saves it: Review & save, Restore and Import (REQ-UI-040). */
export function ChangeDialog({ make, names, convert, onClose, onSaved }: Props) {
  const ref = useModal(make !== null)
  const [password, setPassword] = useState('')
  const r = useChange(make, convert, (prepared, settled) => { setPassword(''); onSaved(prepared, settled) })
  const ready = r.state.status === 'ready' ? r.state.prepared : null
  const asks = ready !== null && needsPassword(ready)
  const close = (): void => { setPassword(''); onClose(r.refused) }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby="change-title" onCancel={(e) => { e.preventDefault(); if (!r.saving) close() }}>
      <h2 id="change-title" className={styles.title}>{ready?.title ?? 'Review & save'}</h2>
      <Checking state={r.state} />
      {ready ? <Content ready={ready} r={r} names={names} asks={asks} password={password} onPassword={setPassword} /> : null}
      <Actions ready={ready} r={r} blocked={ready === null || !ready.checked.valid || r.saving || (asks && password === '')} onBack={close} onSave={() => { r.save(asks ? password : null) }} />
    </dialog>
  )
}
