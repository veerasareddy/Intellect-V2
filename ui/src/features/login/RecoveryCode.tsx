import type { SyntheticEvent } from 'react'
import { Notice } from './Notice'
import { SubmitButton } from './SubmitButton'
import styles from './EngineLogin.module.css'
import frame from './LoginPage.module.css'

/** In groups of four, which is easier to copy by hand; the engine does not count the hyphens. */
const grouped = (code: string): string => code.match(/.{1,4}/g)?.join('-') ?? ''

interface RecoveryCodeProps {
  readonly code: string
  readonly sending: boolean
  /** The pages are about to open. */
  readonly welcome: boolean
  readonly error: string
  readonly onWritten: (event: SyntheticEvent) => void
  readonly onLater: () => void
}

/** The recovery code, shown once (21 §5). Nothing copies it anywhere by itself. */
export function RecoveryCode({ code, sending, welcome, error, onWritten, onLater }: RecoveryCodeProps) {
  const busy = sending || welcome
  return (
    <form className={frame.form} onSubmit={onWritten}>
      <Notice tone="warn" icon="alert">
        If you forget your password, this code is the one way back. Keep it away from this computer.
      </Notice>
      <output className={styles.code} aria-label="Recovery code">{grouped(code)}</output>
      {error !== '' && <Notice tone="error" icon="alert" role="alert">{error}</Notice>}
      <SubmitButton disabled={busy} submitting={sending} welcome={welcome} label="I have written it down" busyLabel="Saving..." />
      <button type="button" className={styles.later} disabled={busy} onClick={onLater}>
        Later (you get a new code at the next sign-in)
      </button>
    </form>
  )
}
