// The sign-in of the app, on the engine (21 §5, 19 §4). The page holds no rule of its own: the
// engine says whether there is an owner, judges every entry and words every refusal.
import { useEffect, useState } from 'react'
import type { SystemStatus } from '@/contract/types'
import type { OwnerEngine } from '@/data/owner'
import { EngineEntry } from './EngineEntry'
import { LoginFrame } from './LoginFrame'
import { Notice } from './Notice'
import { RecoveryCode } from './RecoveryCode'
import { useEngineStatus } from './useEngineStatus'
import { useEntry } from './useEntry'
import { formatVersionLabel } from './version'
import styles from './LoginPage.module.css'

type State = ReturnType<typeof useEngineStatus>['state']

const CODE = 'Write this code on paper, then press the button.'
const SILENT = 'Intellect’s engine does not answer.'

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
  readonly onSignedIn: () => void
}

export function EngineLogin({ engine, notice, onSignedIn }: EngineLoginProps) {
  const { state, askNow } = useEngineStatus(engine)
  const entry = useEntry({ engine, onSignedIn, onRefused: askNow })
  const versionLabel = useVersionLabel(engine)
  const owner = ownerOf(state)
  const { phase, forget } = entry
  const fields = owner !== null
  useEffect(() => { if (!fields) forget() }, [fields, forget])

  return (
    <LoginFrame lede={phase.name === 'code' ? CODE : ledeFor(state)} shake={entry.shake} leaving={phase.name === 'welcome'} versionLabel={versionLabel} inApp>
      {phase.name === 'code'
        ? <RecoveryCode code={phase.code} sending={phase.sending} error={entry.error} onWritten={entry.confirm} onLater={entry.later} />
        : owner !== null ? <EngineEntry owner={owner} entry={entry} notice={notice} />
        : state.kind === 'silent' && (
          <div className={styles.form}>
            <Notice tone="warn" icon="alert" role="alert">{state.words === '' ? SILENT : state.words}<br />This page keeps asking by itself.</Notice>
          </div>
        )}
    </LoginFrame>
  )
}
