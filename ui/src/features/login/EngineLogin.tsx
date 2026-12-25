// The sign-in of the app, on the engine (21 §5, 19 §4). The page holds no rule of its own: the
// engine says whether there is an owner, judges every entry and words every refusal.
import { useEffect, useState, type ReactNode } from 'react'
import type { SystemStatus } from '@/contract/types'
import type { OwnerEngine } from '@/data/owner'
import { EngineEntry } from './EngineEntry'
import { LoginFrame } from './LoginFrame'
import { Notice } from './Notice'
import { RecoveryCode } from './RecoveryCode'
import { useEngineStatus } from './useEngineStatus'
import { useEntry } from './useEntry'
import { useHeld, useWaiting } from './useWaiting'
import { formatVersionLabel } from './version'
import styles from './LoginPage.module.css'

type State = ReturnType<typeof useEngineStatus>['state']

const CODE = 'Write this code on paper, then press the button.'
const SILENT = 'Intellect’s engine does not answer.'
const SIGNING_OUT = 'Wait, Intellect is signing you out.'
const UNCONFIRMED = 'Intellect’s engine has not confirmed the sign-out. This page keeps asking. If this stays, quit Intellect to make sure it is locked.'

/** The one sentence under "Secure Access": what to do next. */
function ledeFor(state: State): string {
  if (state.kind === 'asking') return 'Intellect is starting. Wait a moment.'
  if (state.kind === 'silent') return 'Quit Intellect and open it again.'
  if (state.status.data_state !== 'READY') return 'Intellect is checking its records. Wait, this page goes on by itself.'
  if (state.status.owner.state === 'NONE') return 'Choose a password for Intellect, type it twice, then press Create Password.'
  if (state.status.owner.state === 'SECRET_MISSING') return 'Type your password, then press Sign In to see what to do.'
  return 'Type your password, then press Sign In.'
}

/** The owner's state while the card shows its fields, else null. */
const ownerOf = (state: State): SystemStatus['owner'] | null =>
  (state.kind === 'status' && state.status.data_state === 'READY' ? state.status.owner : null)

/** What the card of the recovery code shows while it is up, else null. */
function codeCard(phase: ReturnType<typeof useEntry>['phase']) {
  if ((phase.name !== 'code' && phase.name !== 'welcome') || phase.code === undefined) return null
  return { code: phase.code, sending: phase.name === 'code' && phase.sending, welcome: phase.name === 'welcome', unanswered: phase.unanswered === true }
}

function useVersionLabel(engine: OwnerEngine): string {
  const [label, setLabel] = useState('')
  useEffect(() => {
    let alive = true
    void engine.version().then((answer) => { if (alive && answer.kind === 'answer') setLabel(formatVersionLabel(answer.data.build_version)) })
    return () => { alive = false }
  }, [engine])
  return label
}

interface EngineLoginProps {
  readonly engine: OwnerEngine
  /** Why the page is here again, in the engine's words; null when the person asked for it. */
  readonly notice: string | null
  /** A sign-out that the engine has not yet confirmed: nothing is asked of the person meanwhile. */
  readonly leaving: 'asking' | 'unconfirmed' | null
  readonly onSignedIn: () => void
}

/** A card with nothing to type: what is wrong, where anything is. */
function Told({ children }: { children: ReactNode }) {
  return (
    <div className={styles.form}>
      <Notice tone="warn" icon="alert" role="alert">{children}</Notice>
    </div>
  )
}

export function EngineLogin({ engine, notice, leaving, onSignedIn }: EngineLoginProps) {
  const status = useEngineStatus(engine)
  const entry = useEntry({ engine, onSignedIn, onRefused: status.askNow })
  const versionLabel = useVersionLabel(engine)
  const { phase, forget } = entry
  // While the engine works on what was sent it may not answer a question: the card stays as it is.
  // So it does until the question that follows a refusal is answered.
  const state = useHeld(status.state, status.asking || phase.name === 'sending' || phase.name === 'welcome')
  const waited = useWaiting(phase.name === 'sending')
  const owner = leaving === null ? ownerOf(state) : null
  const fields = owner !== null
  useEffect(() => { if (!fields) forget() }, [fields, forget])
  const card = codeCard(phase)
  const lede = leaving !== null ? SIGNING_OUT : card !== null ? CODE : ledeFor(state)

  return (
    <LoginFrame lede={lede} shake={entry.shake} leaving={phase.name === 'welcome'} versionLabel={versionLabel} inApp>
      {leaving !== null ? leaving === 'unconfirmed' && <Told>{UNCONFIRMED}</Told>
        : card !== null
          ? <RecoveryCode {...card} error={entry.error} onWritten={entry.confirm} onLater={entry.later} />
          : owner !== null ? <EngineEntry owner={owner} entry={entry} notice={notice} waited={waited} />
          : state.kind === 'silent' && <Told>{state.words === '' ? SILENT : state.words}<br />This page keeps asking by itself.</Told>}
    </LoginFrame>
  )
}
