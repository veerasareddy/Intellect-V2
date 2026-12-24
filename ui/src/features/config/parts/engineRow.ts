import { createContext } from 'react'

/** The one row whose value the engine holds: whether it takes typing now, and what to say under it. */
export interface EngineRow {
  readonly id: string
  readonly locked: boolean
  readonly note: { readonly tone: 'why' | 'warn'; readonly text: string }
  /** Set while the value cannot be trusted: reads it, and follows the topic, again. */
  readonly retry: (() => void) | null
}

export const EngineRowContext = createContext<EngineRow | null>(null)
