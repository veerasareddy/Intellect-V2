import type { EngineCheck } from '@/data/system'
import styles from './StartScreen.module.css'

type Failed = Exclude<EngineCheck, { kind: 'match' }>

const known = (value: string | undefined) => (value === undefined || value === '' ? '—' : value)

function StartError({ check }: { check: Failed }) {
  const engine = check.kind === 'mismatch' ? check.engine : undefined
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
      {check.kind === 'mismatch' ? <p>To fix this, install the app again.</p> : null}
    </div>
  )
}

/** Everything the window shows before the app may show: the wait (null) or why it cannot start. */
export function StartScreen({ check }: { check: Failed | null }) {
  if (check === null) return <p className={styles.starting} role="status">The app is starting…</p>
  return <StartError check={check} />
}
