import { useSyncExternalStore } from 'react'

const subscribe = (onChange: () => void): (() => void) => {
  document.addEventListener('visibilitychange', onChange)
  return () => { document.removeEventListener('visibilitychange', onChange) }
}

/** False while the browser tab is hidden. Live feeds and polls pause then, and resume on return. */
export function usePageActive(): boolean {
  return useSyncExternalStore(subscribe, () => document.visibilityState === 'visible')
}
