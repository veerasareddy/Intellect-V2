// Follows the topic `player`, and `events` only while a day is loaded. It decides nothing.
import { useState, useSyncExternalStore, type ReactNode } from 'react'
import type { PlayerEngine } from '@/data/player'
import { PlayerContext, type Player } from './context'
import { StopQuestion } from './StopQuestion'
import { useCommands } from './useCommands'

const never = () => () => undefined
const NOTHING = { data: null, current: false, problem: null } as const
const nothing = () => NOTHING

function useTopics(engine: PlayerEngine) {
  const player = useSyncExternalStore(engine.player.subscribe, engine.player.get)
  const loaded = player.data?.loaded ?? null
  const events = useSyncExternalStore(loaded ? engine.events.subscribe : never, loaded ? engine.events.get : nothing)
  return { player, loaded, events }
}

export function PlayerProvider({ engine, children }: { engine: PlayerEngine; children: ReactNode }) {
  const { player, loaded, events } = useTopics(engine)
  const commands = useCommands()
  const [stepFrom, setStepFrom] = useState<string | null>(null)
  const [drawer, openDrawer] = useState(false)
  const value: Player = {
    engine,
    loaded,
    known: player.data !== null,
    current: player.current,
    problem: player.problem,
    notLoaded: player.data?.not_loaded,
    events: events.data,
    eventsCurrent: events.current,
    eventsProblem: events.problem,
    busy: commands.busy,
    restarting: commands.restarting,
    stuck: commands.stuck,
    refused: commands.refused,
    forget: commands.forget,
    stepFrom,
    drawer: drawer && loaded !== null,
    openDrawer,
    load: (session, startCapital, runs) => { void commands.send((token) => engine.load(session, startCapital, runs, token), 'LOAD') },
    play: () => { if (!commands.busy) setStepFrom(null); void commands.send(() => engine.drive('PLAY')) },
    pause: () => { void commands.send(() => engine.drive('PAUSE')) },
    step: () => {
      if (commands.busy || loaded === null) return
      setStepFrom(loaded.position)
      void commands.send(() => engine.drive('STEP')).then((accepted) => { if (!accepted) setStepFrom(null) })
    },
    leave: () => { void commands.send((token) => engine.leave(token), 'LEAVE') },
  }
  return (
    <PlayerContext.Provider value={value}>
      {children}
      <StopQuestion {...commands} />
    </PlayerContext.Provider>
  )
}
