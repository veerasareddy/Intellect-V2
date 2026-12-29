import { useEffect, useRef } from 'react'
import { AGAIN, LENGTH, WAITING } from './EngineEntry'
import { Notice } from './Notice'
import { PasswordField } from './PasswordField'
import { SubmitButton } from './SubmitButton'
import type { useRecovery } from './useRecovery'
import styles from './EngineLogin.module.css'
import frame from './LoginPage.module.css'
interface RecoveryEntryProps {
  readonly recovery: ReturnType<typeof useRecovery>
  /** How long what was sent has had no answer; `useWaiting`. */
  readonly waited: 0 | 1 | 2
  readonly onBack: () => void
}
/** The fields of the card for a password that is forgotten: the recovery code, then the new password twice. */
export function RecoveryEntry({ recovery, waited, onBack }: RecoveryEntryProps) {
  const { sending, shown, wait } = recovery
  // A field that is off loses the cursor, so it is put back as soon as the field can be typed in.
  const field = useRef<HTMLInputElement>(null)
  useEffect(() => { if (!sending) field.current?.focus() }, [sending])
  const ready = recovery.code !== '' && recovery.password !== '' && recovery.again !== ''
  return (
    <form className={frame.form} onSubmit={recovery.submit} autoComplete="off">
      <PasswordField id="recovery-code" label="Recovery code" placeholder="The code you wrote down" autoComplete="off"
        inputRef={field} value={recovery.code} shown={shown} disabled={sending}
        onChange={recovery.setCode} onToggle={recovery.toggleShown} toggleDisabled={sending} />
      <PasswordField id="password" label="New password" placeholder="Choose a new password" autoComplete="off"
        value={recovery.password} shown={shown} disabled={sending} onChange={recovery.setPassword} />
      <PasswordField id="password-again" label="Type it again" placeholder="The same password" autoComplete="off"
        value={recovery.again} shown={shown} disabled={sending} onChange={recovery.setAgain} />
      <div className={styles.submit}>
        <Notice tone="info" icon="info">{LENGTH}</Notice>
        {recovery.error !== '' && <Notice tone="error" icon="alert" role="alert">{recovery.error}</Notice>}
        {waited > 0 && <Notice tone="info" icon="info">{WAITING}{waited > 1 && <><br />{AGAIN}</>}</Notice>}
        <SubmitButton disabled={sending || wait > 0 || !ready} submitting={sending} welcome={false}
          label={wait > 0 ? `Try again in ${String(wait)} s` : 'Set New Password'} busyLabel="Saving..." />
      </div>
      <button type="button" className={styles.later} disabled={sending} onClick={onBack}>Back to sign in</button>
    </form>
  )
}
