// The top bar, the lines under it and the page below them. It tells the pages what may not be done
// and why (`shared/locks`); the lost link turns every command off (REQ-UI-007).
import { useMemo, useState, type ReactNode } from 'react'
import { usePlayer } from '@/app/player/context'
import type { ControlEngine } from '@/data/controls'
import { LocksContext } from '@/shared/locks'
import { Lines, Notices } from './Lines'
import { commandLock, locksOf } from './locks'
import { Questions } from './Questions'
import { ResumeDialog } from './ResumeDialog'
import { TopBar } from './TopBar'
import { useCommands } from './useCommands'
import { useEngineState, type EngineState } from './useEngineState'
import { useReturnFocus } from './useReturnFocus'
import styles from './TopBar.module.css'

const NO_ENGINE = 'No engine runs in a browser.'

interface TopBarFrameProps {
  /** Null in a browser. */
  readonly engine: ControlEngine | null
  readonly username: string
  readonly signOut: () => void
  /** What stays in sight with the bar, such as the loaded day. */
  readonly banner?: ReactNode
  readonly children: ReactNode
}

/** Why each kind of control of the bar is off. The kill switch waits for no command and no answer (16 §4). */
function barHolds(hasEngine: boolean, state: EngineState, command: string | null, waiting: string | null) {
  if (!hasEngine) return { hold: NO_ENGINE, killHold: NO_ENGINE, resumeOff: NO_ENGINE }
  const resumeOff = command ?? (waiting === null ? null : `Waiting for the engine’s answer to ${waiting}.`)
  return { hold: command, killHold: commandLock(true, state, false), resumeOff }
}

export function TopBarFrame({ engine, username, signOut, banner, children }: TopBarFrameProps) {
  const state = useEngineState(engine)
  const commands = useCommands(engine)
  const playedDay = Boolean(usePlayer()?.loaded)
  const [shutting, setShutting] = useState(false)
  const [resuming, setResuming] = useState(false)
  const lost = state.lost !== null
  const hasEngine = engine !== null
  const ending = commands.ending !== null
  const locks = useMemo(() => locksOf(hasEngine, state, ending), [hasEngine, state, ending])
  // A halt that ends, and a lost link, take the question away for good.
  if (resuming && (lost || !state.safety?.halt)) setResuming(false)
  useReturnFocus(shutting || resuming || commands.asked !== null || commands.stop !== null)
  const { hold, killHold, resumeOff } = barHolds(hasEngine, state, locks.command, commands.waiting)
  return (
    <LocksContext.Provider value={locks}>
      <div className={styles.top}>
        {banner}
        <div className={styles.inset}>
          <TopBar hasEngine={hasEngine} state={state} commands={commands} hold={hold} killHold={killHold} username={username}
            signOut={signOut} onShutdown={() => { setShutting(true) }} />
          {/* In a browser the bar's own chip says why, and the pages keep their room. */}
          <Notices state={state} commands={commands} hold={hasEngine ? locks.command : null} />
        </div>
      </div>
      <div className={styles.under}>
        <Lines state={state} resumeOff={resumeOff} onResume={() => { setResuming(true) }} />
      </div>
      {children}
      {lost ? null : (
        <Questions commands={commands} playedDay={playedDay} shutting={shutting} onShutdown={(go) => {
          setShutting(false)
          if (go) void commands.end('shutdown', null)
        }} />
      )}
      {resuming ? (
        <ResumeDialog onCancel={() => { setResuming(false) }} onResume={(password) => { setResuming(false); commands.resume(password) }} />
      ) : null}
    </LocksContext.Provider>
  )
}
