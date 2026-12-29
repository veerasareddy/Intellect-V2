import { useEffect, useRef } from 'react'
import type { OwnerStatus } from '@/contract/types'
import { Notice } from './Notice'
import { PasswordField } from './PasswordField'
import { SubmitButton } from './SubmitButton'
import type { useEntry } from './useEntry'
import styles from './EngineLogin.module.css'
import frame from './LoginPage.module.css'

/** The words of 21 §2 for a first run on a computer that had an owner before. */
const EARLIER = 'Intellect was set up on this computer before. If your records are missing, quit and put the data folder back. If you moved it away on purpose, go on.'
const MISSING = 'Intellect cannot find its stored sign-in on this computer.'
export const LENGTH = 'A password has 12 to 128 characters. Any characters will do.'
export const WAITING = 'Intellect is still waiting. If your computer asks about Intellect’s stored sign-in, answer that question.'
export const AGAIN = 'You can also quit Intellect and open it again.'

interface EngineEntryProps {
  readonly owner: OwnerStatus
  readonly entry: ReturnType<typeof useEntry>
  readonly notice: string | null
  /** How long what was sent has had no answer; `useWaiting`. */
  readonly waited: 0 | 1 | 2
  /** Opens the way back in with the recovery code (21 §5). */
  readonly onForgot: () => void
}

function Notices({ owner, entry, notice, waited }: Omit<EngineEntryProps, 'onForgot'>) {
  return (
    <>
      {owner.state === 'NONE' && owner.earlier_install && <Notice tone="warn" icon="alert">{EARLIER}</Notice>}
      {owner.state === 'NONE' && <Notice tone="info" icon="info">{LENGTH}</Notice>}
      {owner.state === 'SECRET_MISSING' && <Notice tone="warn" icon="alert">{MISSING}</Notice>}
      {notice !== null && entry.error === '' && <Notice tone="info" icon="info">{notice}</Notice>}
      {entry.error !== '' && <Notice tone="error" icon="alert" role="alert">{entry.error}</Notice>}
      {waited > 0 && <Notice tone="info" icon="info">{WAITING}{waited > 1 && <><br />{AGAIN}</>}</Notice>}
    </>
  )
}

/** The fields of the card: a new password typed twice on a first run, else the password. */
export function EngineEntry({ owner, entry, notice, waited, onForgot }: EngineEntryProps) {
  const first = owner.state === 'NONE'
  const busy = entry.phase.name !== 'entering'
  // A field that is off loses the cursor, so it is put back as soon as the field can be typed in.
  const field = useRef<HTMLInputElement>(null)
  useEffect(() => { if (!busy) field.current?.focus() }, [busy])
  const ready = entry.password !== '' && (!first || entry.again !== '')
  const label = entry.wait > 0 ? `Try again in ${String(entry.wait)} s` : first ? 'Create Password' : 'Sign In'
  return (
    <form className={frame.form} onSubmit={entry.submit(first)} autoComplete="off">
      <PasswordField id="password" label={first ? 'New password' : 'Password'} placeholder={first ? 'Choose a password' : 'Enter password'}
        autoComplete="off" inputRef={field} value={entry.password} shown={entry.shown} disabled={busy}
        onChange={entry.setPassword} onToggle={entry.toggleShown} toggleDisabled={busy} />
      {first && (
        <PasswordField id="password-again" label="Type it again" placeholder="The same password" autoComplete="off"
          value={entry.again} shown={entry.shown} disabled={busy} onChange={entry.setAgain} />
      )}
      <div className={styles.submit}>
        <Notices owner={owner} entry={entry} notice={notice} waited={waited} />
        <SubmitButton disabled={busy || entry.wait > 0 || !ready} submitting={entry.phase.name === 'sending'} welcome={entry.phase.name === 'welcome'}
          label={label} busyLabel={first ? 'Creating...' : 'Authenticating...'} />
      </div>
      {owner.state === 'PRESENT' && <button type="button" className={styles.later} disabled={busy} onClick={onForgot}>Forgot your password?</button>}
    </form>
  )
}
