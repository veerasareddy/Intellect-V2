import { useEffect, useRef, type RefObject } from 'react'

/**
 * Gives the focus back to the button that opened a dialog when `open` turns false, or to `fallback`
 * where that button is gone or takes no press. The result is called by the button's press.
 */
export function useFocusBack(open: boolean, fallback?: RefObject<HTMLElement | null>): () => void {
  const opener = useRef<HTMLElement | null>(null)
  useEffect(() => {
    const from = opener.current
    if (open || from === null) return
    opener.current = null
    const to = from.isConnected && !from.matches(':disabled') ? from : fallback?.current
    to?.focus()
  }, [open, fallback])
  return () => { opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null }
}
