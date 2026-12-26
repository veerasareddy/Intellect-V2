import { useEffect, useRef, type RefObject } from 'react'

/** False once the component is gone, so that a late answer opens and moves nothing. */
export function useAlive(): RefObject<boolean> {
  const alive = useRef(true)
  useEffect(() => {
    alive.current = true
    return () => { alive.current = false }
  }, [])
  return alive
}
