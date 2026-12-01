import { useMemo, useSyncExternalStore } from 'react'
import { hashFor, parseHash, type PageKey, type Route } from './route'

function subscribe(onChange: () => void): () => void {
  window.addEventListener('hashchange', onChange)
  return () => { window.removeEventListener('hashchange', onChange) }
}

const read = (): string => window.location.hash

/** The current route, kept in sync with the URL hash. */
export function useRoute(): Route {
  const hash = useSyncExternalStore(subscribe, read)
  return useMemo(() => parseHash(hash), [hash])
}

export function navigate(page: PageKey, params: Readonly<Record<string, string>> = {}): void {
  const query = new URLSearchParams(params).toString()
  window.location.hash = query ? `${hashFor(page)}?${query}` : hashFor(page)
}
