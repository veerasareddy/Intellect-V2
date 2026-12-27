// Where the focus goes after "Do not close": to what was pressed to ask. That button was off while
// the command was on its way, so the dialog cannot give the focus back by itself, and WebKit does
// not focus a button on a click.
import { useCallback, useEffect, useRef } from 'react'

export function useReturnFocus(asking: boolean): { readonly keep: () => void; readonly giveBack: () => void } {
  const pressed = useRef<HTMLButtonElement | null>(null)
  const opener = useRef<HTMLButtonElement | null>(null)
  const due = useRef(false)
  useEffect(() => {
    const note = (event: Event) => {
      const button = event.target instanceof Element ? event.target.closest('button') : null
      if (button !== null) pressed.current = button
    }
    document.addEventListener('click', note, true)
    return () => { document.removeEventListener('click', note, true) }
  }, [])
  useEffect(() => {
    if (asking || !due.current) return
    due.current = false
    opener.current?.focus()
  }, [asking])
  const keep = useCallback(() => { opener.current = pressed.current }, [])
  const giveBack = useCallback(() => { due.current = true }, [])
  return { keep, giveBack }
}
