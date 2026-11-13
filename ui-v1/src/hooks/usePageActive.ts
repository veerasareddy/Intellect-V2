import { createContext, useContext, useEffect, type DependencyList, type EffectCallback } from 'react'

/**
 * PageActiveContext — tells child components whether their page is currently visible.
 *
 * Used by useApi/useFastQuery to pause polling when a page is hidden (keep-alive
 * pattern hides pages with display:none but keeps them mounted). Without this,
 * every visited page would keep polling the backend simultaneously.
 */
export const PageActiveContext = createContext<boolean>(true)

export function usePageActive(): boolean {
  return useContext(PageActiveContext)
}

/**
 * useEffect for a page's own poll, clock or socket: it runs only while the page
 * is active (KIRO-06).
 *
 * Hiding the page runs the effect's cleanup (interval cleared, socket disposed).
 * Activating it runs the effect again, so its first fetch happens immediately.
 * Nothing else changes: state is kept, so data age shown on return is the real age.
 *
 * Never use it for order, position or risk feeds; those run on every page.
 */
export function useActivePageEffect(effect: EffectCallback, deps: DependencyList): void {
  const isActive = usePageActive()
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => (isActive ? effect() : undefined), [isActive, ...deps])
}
