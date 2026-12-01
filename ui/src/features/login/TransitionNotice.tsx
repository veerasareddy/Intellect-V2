import { Icon } from '@/shared/Icon'
import type { EnvTransition, TransitionPhase } from './envTransition'
import styles from './TransitionNotice.module.css'

const STEPS: readonly { phase: TransitionPhase; label: string }[] = [
  { phase: 'detecting', label: 'Detecting TWS' },
  { phase: 'connecting', label: 'Connecting' },
  { phase: 'ready', label: 'Ready' },
]

const name = (env: 'paper' | 'live' | null): string => (env ?? '').toUpperCase()

function message(t: EnvTransition): string {
  if (t.phase === 'detecting') return `Waiting for ${t.to === 'live' ? 'Live' : 'Paper'} TWS to come online. Log into TWS and enable API connections.`
  if (t.phase === 'connecting') return 'TWS detected — establishing connection. This takes a few seconds.'
  return `Connection established. Select ${name(t.to)} and sign in.`
}

type StepState = 'done' | 'current' | 'todo'

function stepState(step: TransitionPhase, current: TransitionPhase): StepState {
  const order = STEPS.findIndex((s) => s.phase === step)
  const now = STEPS.findIndex((s) => s.phase === current)
  return order < now ? 'done' : order === now ? 'current' : 'todo'
}

export function TransitionNotice({ transition }: { transition: EnvTransition }) {
  const ready = transition.phase === 'ready'
  return (
    <section className={styles.box} data-ready={ready} role="status" aria-label="Environment switch">
      <div className={styles.head}>
        <span className={styles.badge}>
          <Icon name={ready ? 'check' : 'spinner'} size={13} strokeWidth={2.5} className={ready ? undefined : styles.spin} />
        </span>
        <div>
          <div className={styles.title}>{ready ? `${name(transition.to)} Environment Ready` : 'Switching Environment'}</div>
          <div className={styles.route}>{name(transition.from)} → {name(transition.to)}</div>
        </div>
      </div>
      <ol className={styles.steps}>
        {STEPS.map(({ phase, label }) => {
          const state = stepState(phase, transition.phase)
          return (
            <li key={phase} className={styles.step} data-state={state} data-final={phase === 'ready'}>
              <span className={styles.meter} /><span className={styles.stepLabel}>{label}</span>
            </li>
          )
        })}
      </ol>
      <p className={styles.message}>{message(transition)}</p>
    </section>
  )
}
