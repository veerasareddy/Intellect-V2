import { useEffect, useState } from 'react'
/** What a poll returns: a value or a failure. Same shape as the data layer's result, declared here so `shared` needs no data import. */
type PollResult<T> = { readonly ok: true; readonly data: T } | { readonly ok: false }
/** Polls `load` every `everyMs` while `active`. A failed poll keeps the last good value. */
export function usePolled<T>(load: () => Promise<PollResult<T>>, everyMs: number, active: boolean): T | null {
  const [value, setValue] = useState<T | null>(null)
  useEffect(() => {
    if (!active) return
    let alive = true
    const tick = (): void => {
      void load().then((result) => { if (alive && result.ok) setValue(result.data) })
    }
    tick()
    const id = setInterval(tick, everyMs)
    return () => { alive = false; clearInterval(id) }
  }, [load, everyMs, active])
  return value
}
