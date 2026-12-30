// A Quit that the shell has been asked for, from the tray, from the menu of the app or by the system
// (08 §Platform mode). The shell brings the window forward and sets this flag in it; the page then
// sends `system.shutdown` and shows the engine's list. A page that is not loaded yet finds the flag
// when it is, and one that is locked keeps it until the owner has signed in.
import { useCallback, useEffect, useMemo, useState } from 'react'
const EVENT = 'intellect-quit'
type Flagged = Window & { __intellectQuit?: boolean }
const flagged = (): Flagged => window
export interface ShellQuit {
  readonly asked: boolean
  /** The question has been taken up: the flag is taken down. */
  readonly done: () => void
}
export function useShellQuit(): ShellQuit {
  const [asked, setAsked] = useState(() => flagged().__intellectQuit === true)
  useEffect(() => {
    const on = () => { setAsked(true) }
    window.addEventListener(EVENT, on)
    // Set between the first render and now.
    if (flagged().__intellectQuit === true) on()
    return () => { window.removeEventListener(EVENT, on) }
  }, [])
  const done = useCallback(() => {
    flagged().__intellectQuit = false
    setAsked(false)
  }, [])
  return useMemo(() => ({ asked, done }), [asked, done])
}
