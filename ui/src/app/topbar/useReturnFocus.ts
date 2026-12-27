// A closed question gives the focus back to the control that asked it. The dialogs cannot do it
// themselves: they leave the page when they close, and the control may have been off meanwhile.
import { useEffect, useRef } from 'react'

export function useReturnFocus(asking: boolean): void {
  const last = useRef<HTMLElement | null>(null)
  useEffect(() => {
    const note = (event: FocusEvent) => {
      const at = event.target
      if (at instanceof HTMLElement && at.closest('dialog') === null) last.current = at
    }
    document.addEventListener('focusin', note)
    return () => { document.removeEventListener('focusin', note) }
  }, [])
  useEffect(() => {
    if (!asking) return
    return () => {
      // Only a focus that went nowhere is given back.
      if (document.activeElement === document.body && last.current?.isConnected) last.current.focus()
    }
  }, [asking])
}
