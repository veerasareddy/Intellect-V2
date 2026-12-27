// What the bar says under itself: the lost link, why a control is off, what is in the way of new
// entries, the halt, and why the last command did nothing, in the engine's words.
import type { Halt, Safety } from '@/contract/types'
import { causeText, haltText } from '@/shared/stopWords'
import type { Commands } from './useCommands'
import type { EngineState } from './useEngineState'
import { scopeText } from './words'
import styles from './TopBar.module.css'

const ENDING = { restart: 'Intellect is restarting.', shutdown: 'Intellect is closing.' } as const

/** The engine has no command for it in this build. */
const NO_FLATTEN = 'Flatten All is not available yet: this version of Intellect has no command for it.'

function Lost({ seconds }: { seconds: number }) {
  return (
    <p className={styles.lost} role="alert" data-link="lost">
      No word from Intellect’s engine for {seconds} seconds. What is on screen may be old. This is the link to the engine, not the broker.
    </p>
  )
}

function Engaged() {
  return (
    <div className={styles.line} role="status">
      <span><strong>Kill switch engaged.</strong> No new entries. Positions stay open.</span>
      <button type="button" disabled title={NO_FLATTEN}>Flatten All</button>
      <span className={styles.why}>{NO_FLATTEN}</span>
    </div>
  )
}

function Blocks({ blocks }: { blocks: Safety['blocks'] }) {
  return (
    <ul className={styles.blocks} aria-label="Why trading is degraded">
      {blocks.map((block) => (
        <li key={`${block.scope}:${'key' in block ? JSON.stringify(block.key) : ''}:${block.reason_code}`}>
          {scopeText(block)}: {block.message} ({block.reason_code})
        </li>
      ))}
    </ul>
  )
}

function Halted({ halt, off, onResume }: { halt: Halt; off: boolean; onResume: () => void }) {
  const unhealthy = halt.conditions.filter((condition) => !condition.healthy)
  return (
    <div className={styles.halted} role="alert">
      <span>{haltText(halt)}</span>
      {unhealthy.length === 0 ? null : <span>Not healthy: {unhealthy.map((condition) => causeText(condition.invariant)).join(', ')}</span>}
      <button type="button" disabled={off} onClick={onResume}>Resume</button>
    </div>
  )
}

interface LinesProps {
  readonly state: EngineState
  readonly commands: Commands
  readonly hold: string | null
  readonly onResume: () => void
}

/** What stands between the person and the controls. */
function Why({ state, commands, hold }: Pick<LinesProps, 'state' | 'commands' | 'hold'>) {
  const { lost, problem } = state
  return (
    <>
      {lost === null ? null : <Lost seconds={lost} />}
      {hold === null || lost !== null || commands.ending !== null ? null : <p className={styles.line}>{hold}</p>}
      {problem === null ? null : (
        <div className={styles.line} role="alert">
          <span>{problem}</span>
          <button type="button" onClick={state.retry}>Try again</button>
        </div>
      )}
      {commands.ending === null ? null : <p className={styles.line} role="status">{ENDING[commands.ending]}</p>}
    </>
  )
}

export function Lines({ state, commands, hold, onResume }: LinesProps) {
  const { mode, safety } = state
  return (
    <>
      <Why state={state} commands={commands} hold={hold} />
      {mode?.kill_switch ? <Engaged /> : null}
      {safety?.state === 'DEGRADED' ? <Blocks blocks={safety.blocks} /> : null}
      {safety?.halt ? <Halted halt={safety.halt} off={hold !== null || commands.busy} onResume={onResume} /> : null}
      {commands.refused === null ? null : (
        <div className={styles.refused} role="alert">
          <span>{commands.refused}</span>
          <button type="button" onClick={commands.forget}>Dismiss</button>
        </div>
      )}
    </>
  )
}
