// The sign-in of the app, on the engine (21 §5, 19 §4). The page holds no rule of its own: the
// engine says whether there is an owner, judges every entry and words every refusal.
import { useEffect, useState, type ReactNode } from 'react'
import type { OwnerStatus } from '@/contract/types'
import type { OwnerEngine } from '@/data/owner'
import { EngineEntry } from './EngineEntry'
import { LoginFrame } from './LoginFrame'
import { Notice } from './Notice'
import { RecoveryCode } from './RecoveryCode'
import { RecoveryEntry } from './RecoveryEntry'
import { useEngineStatus } from './useEngineStatus'
import { useEntry } from './useEntry'
import { useWayBack } from './useWayBack'
import { useHeld, useWaiting } from './useWaiting'
import { formatVersionLabel } from './version'
import styles from './LoginPage.module.css'

type State = ReturnType<typeof useEngineStatus>['state']

const CODE = 'Write this code on paper, then press the button.'
const SILENT = 'Intellect’s engine does not answer.'
const SIGNING_OUT = 'Wait, Intellect is signing you out.'
const RECOVERING = 'Type the recovery code you wrote down, then choose a new password and type it twice.'
const RECOVERED = 'Your password is changed. Type the new one, then press Sign In.'
const UNCONFIRMED = 'Intellect’s engine has not confirmed the sign-out. This page keeps asking. If this stays, quit Intellect to make sure it is locked.'

/** The owner's state while the card shows its fields, else null. */
const ownerOf = (state: State): OwnerStatus | null =>
  (state.kind === 'status' && state.status.data_state === 'READY' ? state.status.owner ?? null : null)

/** The one sentence under "Secure Access": what to do next. */
function ledeFor(state: State, recovering: boolean): string {
  if (state.kind === 'asking') return 'Intellect is starting. Wait a moment.'
  if (state.kind === 'silent') return 'Quit Intellect and open it again.'
  const owner = ownerOf(state)
  if (owner === null) return 'Intellect is checking its records. Wait, this page goes on by itself.'
  if (recovering && owner.state === 'PRESENT') return RECOVERING
  if (owner.state === 'NONE') return 'Choose a password for Intellect, type it twice, then press Create Password.'
  if (owner.state === 'SECRET_MISSING') return 'Type your password, then press Sign In to see what to do.'
  return 'Type your password, then press Sign In.'
}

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

type Way = ReturnType<typeof useWayBack>
interface BodyProps {
  readonly state: State
  readonly owner: OwnerStatus | null
  readonly leaving: EngineLoginProps['leaving']
  readonly notice: string | null
  readonly waited: 0 | 1 | 2
  readonly entry: ReturnType<typeof useEntry>
  readonly way: Way
}
/** The fields of the card: for the password, or, once the person has said it is forgotten, for the recovery code. */
function OwnerCard({ owner, notice, waited, entry, way }: Omit<BodyProps, 'state' | 'leaving' | 'owner'> & { owner: OwnerStatus }) {
  if (way.recovering && owner.state === 'PRESENT') return <RecoveryEntry recovery={way.recovery} waited={waited} onBack={way.back} />
  return <EngineEntry owner={owner} entry={entry} notice={way.recovered ? notice ?? RECOVERED : notice} waited={waited} onForgot={way.forgot} />
}
function Body({ state, owner, leaving, notice, waited, entry, way }: BodyProps) {
  const card = codeCard(entry.phase)
  if (leaving !== null) return leaving === 'unconfirmed' ? <Told>{UNCONFIRMED}</Told> : null
  if (card !== null) return <RecoveryCode {...card} error={entry.error} onWritten={entry.confirm} onLater={entry.later} />
  if (owner !== null) return <OwnerCard owner={owner} notice={notice} waited={waited} entry={entry} way={way} />
  return state.kind === 'silent' ? <Told>{state.words === '' ? SILENT : state.words}<br />This page keeps asking by itself.</Told> : null
}
export function EngineLogin({ engine, notice, leaving, onSignedIn }: EngineLoginProps) {
  const status = useEngineStatus(engine)
  const entry = useEntry({ engine, onSignedIn, onRefused: status.askNow })
  const way = useWayBack(engine, status.askNow)
  const versionLabel = useVersionLabel(engine)
  const { phase, forget } = entry
  const sending = phase.name === 'sending' || way.recovery.sending
  // While the engine works on what was sent it may not answer a question: the card stays as it is.
  // So it does until the question that follows a refusal is answered.
  const state = useHeld(status.state, status.asking || sending || phase.name === 'welcome')
  const waited = useWaiting(sending)
  const owner = leaving === null ? ownerOf(state) : null
  const fields = owner !== null
  useEffect(() => { if (!fields) forget() }, [fields, forget])
  const card = codeCard(phase)
  const lede = leaving !== null ? SIGNING_OUT : card !== null ? CODE : ledeFor(state, way.recovering)
  return (
    <LoginFrame lede={lede} shake={entry.shake || way.recovery.shake} leaving={phase.name === 'welcome'} versionLabel={versionLabel} inApp>
      <Body state={state} owner={owner} leaving={leaving} notice={notice} waited={waited} entry={entry} way={way} />
    </LoginFrame>
  )
}
