import { useEffect, useState, useSyncExternalStore } from 'react'
import type { StudioEngine } from '@/data/studioEngine'
import { createStudio, type Studio } from './logic/store'

let shared: Studio | null = null
/** Lets the store go with the session, so that the next sign-in subscribes anew (21 §5). */
export function forgetStudio(): void {
  shared?.end()
  shared = null
}

/** The one store of the session, which outlives the screen: a command that waits still waits. */
export function useStudio(engine: StudioEngine) {
  const [studio] = useState(() => (shared ??= createStudio(engine)))
  const state = useSyncExternalStore(studio.subscribe, studio.get)
  useEffect(() => {
    studio.attach()
    return () => { studio.detach() }
  }, [studio])
  return { studio, state }
}
