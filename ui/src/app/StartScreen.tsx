import type { EngineCheck, StartStep } from '@/data/system'
import styles from './StartScreen.module.css'

/** The versions could not be compared, or differ. */
type Failed = Extract<EngineCheck, { kind: 'mismatch' | 'unanswered' }>
type Shown = Failed | Exclude<StartStep, { kind: 'ready' }>

const WAITING = { CHECKING: 'Checking your data', UPDATING: 'Updating your data. Do not close Intellect.' } as const

/** Closing the window only hides Intellect, so the advice names the way to quit it. */
const ADVICE = 'Quit Intellect with its icon in the menu bar or system tray, then open it again. If you see this again, install the app again.'

const QUIT_WAITS = 'You asked Intellect to quit. It quits as soon as it has finished with your data.'
const known = (value: string | undefined) => (value === undefined || value === '' ? '—' : value)

function StartError({ check }: { check: Failed }) {
  const { engine } = check
  const rows = [
    ['Contract version of the screens', check.ui],
    ['Contract version of the engine', engine?.contract_version],
    ['Engine build version', engine?.build_version],
    ['Engine build commit', engine?.build_commit],
  ] as const
  const heading = check.kind === 'mismatch' ? 'its two parts do not match' : 'the engine did not answer'
  return (
    <div className={styles.screen} role="alert">
      <h1 className={styles.heading}>The app cannot start: {heading}</h1>
      {check.kind === 'unanswered' ? <p className={styles.reason}>{check.reason}</p> : null}
      <dl className={styles.versions}>
        {rows.map(([name, value]) => (
          <div key={name} className={styles.row}>
            <dt className={styles.name}>{name}</dt>
            <dd className={styles.value}>{known(value)}</dd>
          </div>
        ))}
      </dl>
      <p>{check.kind === 'mismatch' ? 'To fix this, install the app again.' : ADVICE}</p>
    </div>
  )
}

interface StartScreenProps {
  readonly check: Shown | null
  /** Ends the process where no engine runs (ADR-0044, R12). Without it a failed start offers no button. */
  readonly onQuit?: (() => void) | undefined
}
/** Everything the window shows before the app may show: the wait or why it cannot start. */
export function StartScreen({ check, onQuit }: StartScreenProps) {
  // One element for every wait, so that a screen reader hears each change and no repetition.
  if (check === null || check.kind === 'waiting') {
    const waiting = check === null ? 'The app is starting…' : WAITING[check.step]
    return <p className={styles.starting} role="status">{waiting}{check?.quitWaits === true && <><br />{QUIT_WAITS}</>}</p>
  }
  if (check.kind === 'failed') {
    return (
      <div className={styles.screen} role="alert">
        <h1 className={styles.heading}>The app cannot start</h1>
        <p className={styles.reason}>{check.reason}</p>
        {check.advise ? <p>{ADVICE}</p> : onQuit && <button type="button" className={styles.quit} onClick={onQuit}>Quit Intellect</button>}
      </div>
    )
  }
  return <StartError check={check} />
}
