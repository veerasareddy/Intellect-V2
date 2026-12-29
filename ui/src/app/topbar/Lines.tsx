// What the bar says under itself. `Notices` stay in sight with the bar: the lost link, why a control
// is off and why the last command did nothing. `Lines` is what stands in the way of new entries.
import type { Halt, Safety } from '@/contract/types'
import { causeText, haltText, scopeText } from '@/shared/stopWords'
import { useNow } from '@/shared/useNow'
import { useState } from 'react'
import type { Commands } from './useCommands'
import type { EngineState } from './useEngineState'
import { openWords } from './words'
import styles from './TopBar.module.css'

/** The engine has no command for it in this build. */
const NO_FLATTEN = 'Flatten All is not available yet: this version of Intellect has no command for it.'

/** 25 §10, word for word. */
const ENGINE_SIDE = 'Stops run on this computer. If it sleeps or loses power, only the resting target sell at the broker protects you.'

function Lost({ seconds }: { seconds: number }) {
  return (
    <p className={styles.lost} role="alert" data-link="lost">
      No word from Intellect’s engine for {seconds} seconds. What is on screen may be old. This is the link to the engine, not the broker.
    </p>
  )
}

/** A restart or a shutdown the engine says runs, and for how long this page has heard of it. */
function Ending({ of }: { of: 'restart' | 'shutdown' }) {
  const [began] = useState(() => Date.now())
  const seconds = Math.max(0, Math.floor((useNow().getTime() - began) / 1000))
  return (
    <p className={styles.line} role="status">
      {of === 'restart' ? 'Intellect is restarting.' : 'Intellect is closing.'} {seconds} seconds so far.
    </p>
  )
}

interface NoticeProps {
  readonly state: EngineState
  readonly commands: Commands
  /** Why no control can be used, where the bar's own chips do not say it. */
  readonly hold: string | null
}

export function Notices({ state, commands, hold }: NoticeProps) {
  const { lost, problem, stopping } = state
  const { waiting, refused } = commands
  return (
    <>
      {lost === null ? null : <Lost seconds={lost} />}
      {hold === null ? null : <p className={styles.line}>{hold}</p>}
      {waiting === null ? null : <p className={styles.line} role="status">Waiting for the engine’s answer to {waiting}.</p>}
      {problem === null ? null : (
        <div className={styles.line} role="alert">
          <span>{problem}</span>
          <button type="button" onClick={state.retry}>Try again</button>
        </div>
      )}
      {stopping === null ? null : <Ending of={stopping} />}
      {refused === null ? null : (
        <div className={styles.refused} role="alert">
          <span>{refused}</span>
          <button type="button" onClick={commands.forget}>Dismiss</button>
        </div>
      )}
    </>
  )
}

/** The permanent line while exposure is open (25 §10), with what is open; unknown counts as open. */
function Exposure({ open }: { open: EngineState['open'] }) {
  const said = open === null ? null : openWords(open)
  if (said === '') return null
  return (
    <p className={styles.line}>
      {said === null ? null : <strong>{said}.</strong>}
      <span>{ENGINE_SIDE}</span>
    </p>
  )
}

function Engaged() {
  return (
    <div className={styles.line} role="status">
      <span><strong>Kill switch engaged.</strong> No new entries. Positions stay open. Exits and cancels keep working.</span>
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

function Halted({ halt, off, onResume }: { halt: Halt; off: string | null; onResume: () => void }) {
  const unhealthy = halt.conditions.filter((condition) => !condition.healthy)
  return (
    <div className={styles.halted} role="alert">
      <span>{haltText(halt)}</span>
      {unhealthy.length === 0 ? null : <span>Not healthy: {unhealthy.map((condition) => causeText(condition.invariant)).join(', ')}</span>}
      <button type="button" disabled={off !== null} title={off ?? undefined} onClick={onResume}>Resume</button>
    </div>
  )
}

interface LinesProps {
  readonly state: EngineState
  /** Why Resume cannot be pressed; null where it can. */
  readonly resumeOff: string | null
  readonly onResume: () => void
}

export function Lines({ state, resumeOff, onResume }: LinesProps) {
  const { mode, safety, open } = state
  return (
    <>
      <Exposure open={open} />
      {mode?.kill_switch ? <Engaged /> : null}
      {safety?.state === 'DEGRADED' ? <Blocks blocks={safety.blocks} /> : null}
      {safety?.halt ? <Halted halt={safety.halt} off={resumeOff} onResume={onResume} /> : null}
    </>
  )
}
