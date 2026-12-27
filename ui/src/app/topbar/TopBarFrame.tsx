// The top bar, the lines under it and the page below them. While the engine link is lost, every
// command control of the page is off (REQ-UI-007).
import { useState, type ReactNode } from 'react'
import type { ControlEngine } from '@/data/controls'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { StopDialog } from '@/shared/StopDialog'
import { Lines } from './Lines'
import { ResumeDialog } from './ResumeDialog'
import { TopBar } from './TopBar'
import { useCommands, type Commands } from './useCommands'
import { useEngineState, type EngineState } from './useEngineState'
import styles from './TopBar.module.css'

const STOP_WORDS = {
  shutdown: { title: 'Before Intellect closes: check what is open', goOn: 'Shut down anyway' },
  restart: { title: 'Before Intellect restarts: check what is open', goOn: 'Restart anyway' },
} as const

/** Why a control that needs the engine is off; null where it can be used. */
function holdOf(engine: ControlEngine | null, state: EngineState, commands: Commands): string | null {
  if (engine === null) return 'No engine runs in a browser.'
  if (state.lost !== null) return 'The engine link is lost.'
  if (commands.ending !== null) return 'Intellect is stopping.'
  return state.mode === null ? 'Waiting for the engine to say which environment it is in.' : null
}

function Questions({ commands, shutting, onShutdown }: { commands: Commands; shutting: boolean; onShutdown: (go: boolean) => void }) {
  const { asked, stop } = commands
  return (
    <>
      {shutting ? (
        <ConfirmDialog open title="Shutdown the system?" message="All services will stop." confirmLabel="Shut down" danger
          onConfirm={() => { onShutdown(true) }} onCancel={() => { onShutdown(false) }} />
      ) : null}
      {asked === null ? null : <ConfirmDialog open title="Confirm" message={asked.text} confirmLabel="Confirm" onConfirm={asked.go} onCancel={commands.cancel} />}
      {stop === null ? null : (
        <StopDialog title={STOP_WORDS[stop.of].title} goOn={STOP_WORDS[stop.of].goOn} stay="Keep running" message={stop.message} list={stop.list}
          played={false} changed={stop.changed} busy={commands.busy} onStay={commands.stay}
          onGoOn={() => { if (stop.list) void commands.end(stop.of, stop.list.token) }} />
      )}
    </>
  )
}

interface TopBarFrameProps {
  /** Null in a browser. */
  readonly engine: ControlEngine | null
  readonly username: string
  readonly signOut: () => void
  /** What stays in sight with the bar, such as the loaded day. */
  readonly banner?: ReactNode
  readonly children: ReactNode
}

export function TopBarFrame({ engine, username, signOut, banner, children }: TopBarFrameProps) {
  const state = useEngineState(engine)
  const commands = useCommands(engine)
  const [shutting, setShutting] = useState(false)
  const [resuming, setResuming] = useState(false)
  const lost = state.lost !== null
  const hold = holdOf(engine, state, commands)
  return (
    <>
      <div className={styles.top}>
        <TopBar hasEngine={engine !== null} state={state} commands={commands} hold={hold} username={username} signOut={signOut}
          onShutdown={() => { setShutting(true) }} />
        <fieldset className={styles.page} disabled={lost}>{banner}</fieldset>
      </div>
      {/* In a browser the bar's own chip says why, and the pages keep their room. */}
      <Lines state={state} commands={commands} hold={engine === null ? null : hold} onResume={() => { setResuming(true) }} />
      <fieldset className={styles.page} disabled={lost}>{children}</fieldset>
      {lost ? null : <Questions commands={commands} shutting={shutting} onShutdown={(go) => {
        setShutting(false)
        if (go) void commands.end('shutdown', null)
      }} />}
      {resuming && !lost && state.safety?.halt ? (
        <ResumeDialog onCancel={() => { setResuming(false) }} onResume={(password) => { setResuming(false); commands.resume(password) }} />
      ) : null}
    </>
  )
}
