// What may not be done now, and why, as the top bar knows it (REQ-UI-007, 16 §4, §7). One rule for
// every button and every keyboard shortcut; the pages only read it.
import { createContext, useContext } from 'react'

/** One reason why no new entry can be made: what it is, its state, and what it holds up. */
export interface Hold {
  readonly label: string
  readonly text: string
  readonly scope: string
}

export interface Locks {
  /** Why no command at all can be given; null where one can. */
  readonly command: string | null
  /** Why no new exposure may be asked for on `symbol`; null where it may. */
  readonly entry: (symbol: string) => string | null
  /** Everything that keeps the platform from being safe to enter in. */
  readonly holds: readonly Hold[]
}

/** Outside the frame nothing is known to be locked. */
const OPEN: Locks = { command: null, entry: () => null, holds: [] }

export const LocksContext = createContext<Locks>(OPEN)

export const useLocks = (): Locks => useContext(LocksContext)

/** What a command control is given: off with its reason as the title, else as the page wants it. */
export function useCommandLock(): (off?: boolean, title?: string) => { disabled: boolean; title: string | undefined } {
  const { command } = useLocks()
  return (off = false, title) => ({ disabled: off || command !== null, title: command ?? title })
}
