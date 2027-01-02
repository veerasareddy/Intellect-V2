// The top bar, the lines under it and the page below them. It tells the pages what may not be done
// and why (`shared/locks`); only the lost link turns every command off (REQ-UI-007).
import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { usePlayer } from '@/app/player/context'
import type { ShellQuit } from '@/app/stop/shellQuit'
import type { ControlEngine } from '@/data/controls'
import { LocksContext } from '@/shared/locks'
import { Lines, Notices } from './Lines'
import { locksOf, NO_ENVIRONMENT, reducingLock, STOPPING } from './locks'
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
  /** The alert bell, which stands in the bar. */
  readonly bell?: ReactNode
  /** A Quit that the shell has asked for: the engine's list is asked as if Shutdown had been pressed. */
  readonly quit?: ShellQuit | undefined
  readonly children: ReactNode
}

/**
 * Why each control of the bar is off. Dry Run needs a known environment and a stop needs that none
 * runs; the kill switch and Resume have the one lock of the lost link (`locks.ts`).
 */
function barHolds(hasEngine: boolean, state: EngineState, waiting: string | null) {
  // In a browser the bar's own chip says why, so no line under it does and the pages keep their room.
  if (!hasEngine) return { notice: null, dryHold: NO_ENGINE, stopHold: NO_ENGINE, killHold: NO_ENGINE, resumeOff: NO_ENGINE }
  const lost = reducingLock(true, state)
  return {
    // The lost link has its own banner.
    notice: lost === null && state.mode === null ? NO_ENVIRONMENT : null,
    dryHold: lost ?? (state.mode === null ? NO_ENVIRONMENT : null),
    stopHold: lost ?? (state.stopping === null ? null : STOPPING),
    killHold: lost,
    resumeOff: lost ?? (waiting === null ? null : `Waiting for the engine’s answer to ${waiting}.`),
  }
}

export function TopBarFrame({ engine, username, signOut, banner, bell, quit, children }: TopBarFrameProps) {
  const state = useEngineState(engine)
  const commands = useCommands(engine)
  const playedDay = Boolean(usePlayer()?.loaded)
  const [shutting, setShutting] = useState(false)
  const [resuming, setResuming] = useState(false)
  const lost = state.lost !== null
  const hasEngine = engine !== null
  const locks = useMemo(() => locksOf(hasEngine, state), [hasEngine, state])
  // A Quit waits for the answer to the command before it, and for a link that is back.
  const { end, waiting: busy } = commands
  useEffect(() => {
    if (quit?.asked !== true || engine === null || lost || busy !== null) return
    quit.done()
    void end('shutdown', null)
  }, [quit, engine, lost, busy, end])
  // A halt that ends, and a lost link, take the question away for good.
  if (resuming && (lost || !state.safety?.halt)) setResuming(false)
  // A button that waits for its answer is off and cannot take the focus until then.
  useReturnFocus(shutting || resuming || commands.waiting !== null || commands.asked !== null || commands.stop !== null)
  const { notice, dryHold, stopHold, killHold, resumeOff } = barHolds(hasEngine, state, commands.waiting)
  return (
    <LocksContext.Provider value={locks}>
      <div className={styles.top}>
        {banner}
        <div className={styles.inset}>
          <TopBar hasEngine={hasEngine} state={state} commands={commands} dryHold={dryHold} stopHold={stopHold} killHold={killHold} username={username}
            signOut={signOut} bell={bell} onShutdown={() => { setShutting(true) }} />
          <Notices state={state} commands={commands} hold={notice} />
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
