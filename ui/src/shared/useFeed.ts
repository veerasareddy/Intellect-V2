import { useEffect, useState } from 'react'
type Result<T> = { readonly ok: true; readonly data: T } | { readonly ok: false }
export type Feed<T> =
  | { readonly state: 'loading' }
  | { readonly state: 'failed' }
  | { readonly state: 'ready'; readonly value: T; readonly stale: boolean }
/**
 * Polls `load` while `active`. A failed poll keeps the last good value but marks it stale, so the
 * screen says the data is old instead of passing it off as current. Before the first success a
 * failure is `failed`, never an empty list. Changing `refreshKey` fetches again at once.
 */
export function useFeed<T>(load: () => Promise<Result<T>>, everyMs: number, active: boolean, refreshKey = 0): Feed<T> {
  const [feed, setFeed] = useState<Feed<T>>({ state: 'loading' })
  useEffect(() => {
    if (!active) return
    let alive = true
    const tick = (): void => {
      void load().then((result) => {
        if (!alive) return
        if (result.ok) setFeed({ state: 'ready', value: result.data, stale: false })
        else setFeed((prev) => (prev.state === 'ready' ? { ...prev, stale: true } : { state: 'failed' }))
      })
    }
    tick()
    const id = setInterval(tick, everyMs)
    return () => { alive = false; clearInterval(id) }
  }, [load, everyMs, active, refreshKey])
  return feed
}
/** Applies `pick` to a successful result and passes a failure through. */
export function mapResult<T, U>(result: Result<T>, pick: (data: T) => U): Result<U> {
  return result.ok ? { ok: true, data: pick(result.data) } : { ok: false }
}
