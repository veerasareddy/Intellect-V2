// What the banner, the page and the drawer know of the player, inside the signed-in app.
import { createContext, useContext } from 'react'
import type { LoadedSession, PlayedWith, RecentEvents, Refusal } from '@/contract/types'
import type { PlayerEngine } from '@/data/player'

export interface Player {
  readonly engine: PlayerEngine
  /** Null while no day is loaded, and while the engine has not yet said. */
  readonly loaded: LoadedSession | null
  /** True once the engine has said what the player does. */
  readonly known: boolean
  /** False while the figures held may be old. */
  readonly current: boolean
  /** Why the player could not be followed, in words. */
  readonly problem: string | null
  readonly notLoaded: Refusal | undefined
  readonly events: RecentEvents | null
  /** False while the records held may be old, or are not there. */
  readonly eventsCurrent: boolean
  readonly eventsProblem: string | null
  readonly busy: boolean
  readonly restarting: boolean
  readonly stuck: boolean
  readonly refused: string | null
  readonly forget: () => void
  /** The moment the last step was pressed at; null where no step is shown. */
  readonly stepFrom: string | null
  readonly drawer: boolean
  readonly openDrawer: (open: boolean) => void
  readonly load: (session: string, startCapital: string, runs: PlayedWith) => void
  readonly play: () => void
  readonly pause: () => void
  readonly step: () => void
  readonly leave: () => void
}

/** Null in a browser, where there is no engine. */
export const PlayerContext = createContext<Player | null>(null)

export const usePlayer = (): Player | null => useContext(PlayerContext)
