// One copy of a topic on a page. The type is declared here so that `shared` needs no data import.
import { useEffect, useSyncExternalStore } from 'react'

interface Copy<T> {
  readonly get: () => T
  readonly subscribe: (changed: () => void) => () => void
  readonly retry: () => void
}

export function useCopy<T extends { readonly problem: unknown }>(copy: Copy<T>): T {
  const held = useSyncExternalStore(copy.subscribe, copy.get)
  // A copy that failed before the page was opened is asked for anew.
  useEffect(() => { if (copy.get().problem !== null) copy.retry() }, [copy])
  return held
}
