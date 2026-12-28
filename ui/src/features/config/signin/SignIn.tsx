import { useState } from 'react'
import { ownerEngine } from '@/data/owner'
import { signInEngine } from '@/data/config/signIn'
import { why } from '../logic/state'
import styles from './SignIn.module.css'
type Notice = { readonly kind: 'ok' | 'error'; readonly text: string } | null
const say = (notice: Notice) => (notice === null ? null : <p className={notice.kind === 'ok' ? styles.ok : styles.bad} role={notice.kind === 'ok' ? 'status' : 'alert'}>{notice.text}</p>)
function Password({ engine }: { engine: NonNullable<ReturnType<typeof signInEngine>> }) {
  const [form, setForm] = useState({ current: '', next: '', again: '' })
  const [notice, setNotice] = useState<Notice>(null)
  const [busy, setBusy] = useState(false)
  const send = (): void => {
    setBusy(true); setNotice(null)
    void engine.setPassword(form.next, form.again, form.current).then((answer) => {
      setBusy(false)
      if (answer.kind === 'answer') { setForm({ current: '', next: '', again: '' }); setNotice({ kind: 'ok', text: 'The password was changed. Use the new one the next time you sign in.' }) } else setNotice({ kind: 'error', text: why(answer) })
    })
  }
  const field = (key: keyof typeof form, label: string, autoComplete: string) => (
    <label className={styles.field}><span>{label}</span><input type="password" autoComplete={autoComplete} value={form[key]} onChange={(e) => { setForm({ ...form, [key]: e.target.value }) }} /></label>
  )
  return (
    <section className={styles.card} aria-label="Change the password">
      <h3 className={styles.title}>Change the password</h3>
      {field('current', 'Your password now', 'current-password')}
      {field('next', 'The new password', 'new-password')}
      {field('again', 'The new password again', 'new-password')}
      <button type="button" className={styles.button} disabled={busy || form.current === '' || form.next === ''} onClick={send}>{busy ? 'Changing…' : 'Change the password'}</button>
      {say(notice)}
    </section>
  )
}
function Code({ engine }: { engine: NonNullable<ReturnType<typeof signInEngine>> }) {
  const [current, setCurrent] = useState('')
  const [code, setCode] = useState<string | null>(null)
  const [notice, setNotice] = useState<Notice>(null)
  const [busy, setBusy] = useState(false)
  const make = (): void => {
    setBusy(true); setNotice(null)
    void engine.newRecoveryCode(current).then((answer) => {
      setBusy(false); setCurrent('')
      if (answer.kind !== 'answer') { setNotice({ kind: 'error', text: why(answer) }); return }
      if (answer.data.recovery_code === undefined) setNotice({ kind: 'error', text: 'The engine gave no code.' })
      else setCode(answer.data.recovery_code)
    })
  }
  const written = (): void => {
    if (code === null) return
    void ownerEngine()?.confirmation(code).send(() => undefined).then((answer) => {
      if (answer.kind === 'answer') { setCode(null); setNotice({ kind: 'ok', text: 'The new recovery code counts from now. The one before it no longer works.' }) } else setNotice({ kind: 'error', text: why(answer) })
    })
  }
  return (
    <section className={styles.card} aria-label="Make a new recovery code">
      <h3 className={styles.title}>Make a new recovery code</h3>
      {code === null ? (
        <>
          <label className={styles.field}><span>Your password</span><input type="password" autoComplete="current-password" value={current} onChange={(e) => { setCurrent(e.target.value) }} /></label>
          <button type="button" className={styles.button} disabled={busy || current === ''} onClick={make}>{busy ? 'Making…' : 'Make a new code'}</button>
        </>
      ) : (
        <>
          <p className={styles.note}>Write this code down and keep it where nobody else can read it. It is shown once. The code you have now works until you say that you wrote this one down.</p>
          <code className={styles.code} aria-label="The new recovery code">{code}</code>
          <button type="button" className={styles.button} onClick={written}>I have written it down</button>
        </>
      )}
      {say(notice)}
    </section>
  )
}
/** The small section of the owner's sign-in: a new password, and a new recovery code (28 A12, 21 §5). */
export function SignIn() {
  const [engine] = useState(() => signInEngine())
  if (engine === null) return <p className={styles.note}>The sign-in belongs to the engine of the app. This window has none.</p>
  return <div className={styles.cards}><Password engine={engine} /><Code engine={engine} /></div>
}
