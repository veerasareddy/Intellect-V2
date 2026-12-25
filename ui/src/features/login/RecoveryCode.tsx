import type { SyntheticEvent } from 'react'
import { Notice } from './Notice'
import { SubmitButton } from './SubmitButton'
import styles from './EngineLogin.module.css'
import frame from './LoginPage.module.css'

/** What is true after no answer: the engine may have taken the code. */
const MAY_COUNT = 'Intellect has not answered yet. Keep this code: it may count already. If it does not, you get a new one at the next sign-in.'

/** In groups of four, which is easier to copy by hand; the engine does not count the hyphens. */
const grouped = (code: string): string => code.match(/.{1,4}/g)?.join('-') ?? ''

interface RecoveryCodeProps {
  readonly code: string
  readonly sending: boolean
  /** The pages are about to open. */
  readonly welcome: boolean
  readonly error: string
  /** A confirmation got no answer. */
  readonly unanswered: boolean
  readonly onWritten: (event: SyntheticEvent) => void
  readonly onLater: () => void
}

/** The recovery code, shown once (21 §5). Nothing copies it anywhere by itself. */
export function RecoveryCode({ code, sending, welcome, error, unanswered, onWritten, onLater }: RecoveryCodeProps) {
  const busy = sending || welcome
  const told = unanswered ? MAY_COUNT : error
  return (
    <form className={frame.form} onSubmit={onWritten}>
      <Notice tone="warn" icon="alert">
        If you forget your password, this code is the one way back. Keep it away from this computer.
      </Notice>
      <output className={styles.code} aria-label="Recovery code">{grouped(code)}</output>
      {told !== '' && <Notice tone="error" icon="alert" role="alert">{told}</Notice>}
      <SubmitButton disabled={busy} submitting={sending} welcome={welcome} label="I have written it down" busyLabel="Saving..." />
      <button type="button" className={styles.later} disabled={busy} onClick={onLater}>
        {unanswered ? 'Go on (keep this code)' : 'Later (you get a new code at the next sign-in)'}
      </button>
    </form>
  )
}
