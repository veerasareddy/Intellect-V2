import { useEffect, useRef, useState } from 'react'
import { NOTHING, PATIENCE, why, type Asked, type Reply } from './useAsked'

const RETRY_MS = 3000
/** How often a question that failed is asked again by itself, before it waits for a change. */
const RETRIES = 3

interface Held<T> { readonly of: unknown; readonly state: Asked<T> }

/**
 * Asks `ask` while `active`, and again only when `changes` differs: the engine tells of a change, so
 * nothing is asked on a timer and a page that stands still does not keep the session in use. One
 * question is open at a time, and a change that comes meanwhile is asked about after it. A failed
 * question keeps the last answer, says why, and is tried a few times more.
 */
export function useAskedOnChange<T>(ask: (() => Promise<Reply<T>>) | null, changes: number, active: boolean): Asked<T> {
  const [held, setHeld] = useState<Held<T>>({ of: ask, state: NOTHING })
  const again = useRef<() => void>(() => undefined)
  const seen = useRef(changes)
  useEffect(() => {
    if (ask === null || !active) return
    let alive = true
    let newest = 0
    let failures = 0
    let busy = false
    let due = false
    let retry: ReturnType<typeof setTimeout> | undefined
    let patience: ReturnType<typeof setTimeout> | undefined
    const put = (change: (before: Asked<T>) => Asked<T>): void => {
      setHeld((before) => ({ of: ask, state: change(before.of === ask ? before.state : NOTHING) }))
    }
    const settled = (): void => {
      clearTimeout(patience)
      busy = false
      if (due) run()
    }
    const failed = (problem: string): void => {
      put((before) => ({ ...before, problem }))
      failures += 1
      if (failures <= RETRIES) retry = setTimeout(run, RETRY_MS)
    }
    function run(): void {
      if (ask === null) return
      clearTimeout(retry)
      busy = true
      due = false
      const mine = ++newest
      // A question with no answer is given up, and its answer, should it still come, is left aside.
      patience = setTimeout(() => { newest += 1; failed('Intellect has not answered for a while.'); settled() }, RETRY_MS * PATIENCE)
      void ask().then((reply) => {
        if (!alive || mine !== newest) return
        if (reply.kind === 'answer') { failures = 0; put(() => ({ data: reply.data, at: Date.now(), problem: null })) }
        else failed(why(reply))
        settled()
      })
    }
    again.current = () => { failures = 0; if (busy) due = true; else run() }
    run()
    return () => {
      alive = false
      clearTimeout(retry)
      clearTimeout(patience)
      again.current = () => undefined
    }
  }, [ask, active])
  useEffect(() => {
    if (seen.current === changes) return
    seen.current = changes
    again.current()
  }, [changes])
  return held.of === ask ? held.state : NOTHING
}
