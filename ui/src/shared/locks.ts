// What may not be done now, and why, as the top bar knows it (REQ-UI-007, 16 §4, §7). One rule for
// every button and every keyboard shortcut; the pages only read it. A command is of one of two
// kinds: it opens or raises, or it reduces or reads.
import { createContext, useContext } from 'react'


export interface Locks {
  /** The one lock of a command that reduces or reads: the lost link. Null where it can be given. */
  readonly reducing: string | null
  /** Why no new exposure may be asked for on `symbol`; null where it may. */
  readonly opening: (symbol: string) => string | null
}

/** Outside the frame nothing is known to be locked. */
const OPEN: Locks = { reducing: null, opening: () => null }

export const LocksContext = createContext<Locks>(OPEN)

export const useLocks = (): Locks => useContext(LocksContext)

/**
 * What a control of a command that is not an entry is given: off with its reason as the title, else
 * as the page wants it. An entry asks `useLocks().opening`.
 */
export function useCommandLock(): (off?: boolean, title?: string) => { disabled: boolean; title: string | undefined } {
  const { reducing } = useLocks()
  return (off = false, title) => ({ disabled: off || reducing !== null, title: reducing ?? title })
}
