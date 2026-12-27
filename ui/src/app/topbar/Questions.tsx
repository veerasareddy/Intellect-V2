// What the bar asks before it goes on.
import { simulatedOnly } from '@/app/player/words'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { StopDialog } from '@/shared/StopDialog'
import type { Commands } from './useCommands'

const STOP_WORDS = {
  shutdown: { title: 'Before Intellect closes: check what is open', goOn: 'Shut down anyway' },
  restart: { title: 'Before Intellect restarts: check what is open', goOn: 'Restart anyway' },
} as const

interface QuestionsProps {
  readonly commands: Commands
  /** The engine plays a loaded day. */
  readonly playedDay: boolean
  readonly shutting: boolean
  readonly onShutdown: (go: boolean) => void
}

export function Questions({ commands, playedDay, shutting, onShutdown }: QuestionsProps) {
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
          played={playedDay && (stop.list === null || simulatedOnly(stop.list))} changed={stop.changed} busy={commands.waiting !== null}
          onStay={commands.stay} onGoOn={() => { if (stop.list) void commands.end(stop.of, stop.list.token) }} />
      )}
    </>
  )
}
