// What the card does while a command it sent has no answer yet. The command is never given up,
// because it may still take effect.
import { useEffect, useState } from 'react'
import { STATUS_LIMIT_MS } from '@/data/owner'

/** After this long the card says that the app can be started again. */
const LONG_MS = 60_000

/** The value from before `hold` became true, for as long as it is. */
export function useHeld<T>(value: T, hold: boolean): T {
  const [held, setHeld] = useState(value)
  if (!hold && held !== value) setHeld(value)
  return hold ? held : value
}

/** 0 at first, 1 once a command is as late as a question may be, 2 after a minute. */
export function useWaiting(running: boolean): 0 | 1 | 2 {
  const [waited, setWaited] = useState<0 | 1 | 2>(0)
  useEffect(() => {
    if (!running) return
    const late = setTimeout(() => { setWaited(1) }, STATUS_LIMIT_MS)
    const long = setTimeout(() => { setWaited(2) }, LONG_MS)
    return () => {
      clearTimeout(late)
      clearTimeout(long)
      setWaited(0)
    }
  }, [running])
  return waited
}
