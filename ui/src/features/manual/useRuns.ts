import { useCallback, useEffect, useRef } from 'react'
/** True while the run that asks is still the current one. After any wait a step goes on only if it is. */
export type Live = () => boolean
interface Runs {
  /** Starts a numbered run, unless one is still on: then this press does nothing. */
  readonly start: (step: (live: Live) => Promise<void>) => void
  /** Ends the run that is on, if any: nothing more comes of it, and the next press is taken. */
  readonly end: () => void
}
/** One confirm or press at a time. Cancel, Esc, a guard dropping the order and leaving the page end its run. */
export function useRuns(): Runs {
  const current = useRef<number | null>(null)
  const last = useRef(0)
  useEffect(() => () => { current.current = null }, [])
  const start: Runs['start'] = (step) => {
    if (current.current !== null) return
    const mine = ++last.current
    const live: Live = () => current.current === mine
    current.current = mine
    void step(live).finally(() => { if (live()) current.current = null })
  }
  const end = useCallback(() => { current.current = null }, [])
  return { start, end }
}
