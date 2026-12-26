import { useEffect, useState } from 'react'

/** What a followed topic sends, declared here so that `shared` needs no data import. */
type Heard<T> =
  | { readonly kind: 'snapshot' | 'delta'; readonly data: T }
  | { readonly kind: 'stale' }
  | { readonly kind: 'refused'; readonly refusal: { readonly message: string } }
  | { readonly kind: 'bridge_error'; readonly message: string }

/** Follows one topic and gives the function that stops. */
type Follow<T> = (listener: (event: Heard<T>) => void) => () => unknown

interface Followed<T> {
  /** The newest message; null while none has come. */
  readonly data: T | null
  /** Why what is held may be old; null while the topic is in step. */
  readonly problem: string | null
}

const SILENT: Followed<never> = { data: null, problem: null }

/** What is said of a message held from before the topic was left, until the next one comes. */
export const WAITING = 'Waiting for the price…'

/** How long after a failure that left nothing to show the topic is asked for again. */
const AGAIN_MS = 5000

const why = (event: Exclude<Heard<unknown>, { readonly data: unknown }>): string => {
  if (event.kind === 'refused') return `Intellect refused to answer: ${event.refusal.message}`
  return event.kind === 'stale' ? 'A message was lost.' : 'Intellect gave no answer that this page can read.'
}

/** Follows one topic, and anew should it fail before it gave anything. Gives the function that stops. */
function keep<T>(follow: Follow<T>, heard: (event: Heard<T>) => void): () => void {
  let again: ReturnType<typeof setTimeout> | null = null
  let got = false
  let stop: () => unknown = () => undefined
  const start = (): void => {
    stop = follow((event) => {
      heard(event)
      if ('data' in event) got = true
      else if (!got && again === null) again = setTimeout(() => { again = null; stop(); start() }, AGAIN_MS)
    })
  }
  start()
  return () => {
    if (again !== null) clearTimeout(again)
    stop()
  }
}

/**
 * Follows each topic of `topics` while `active`. The engine sends a change by itself, so nothing
 * is asked again, except where the topic failed before it gave anything.
 */
export function useFollowed<T>(topics: readonly string[], follow: ((topic: string) => Follow<T>) | null, active: boolean): (topic: string) => Followed<T> {
  const [held, setHeld] = useState<ReadonlyMap<string, Followed<T>>>(new Map())
  const names = topics.join(' ')
  useEffect(() => {
    if (follow === null || !active || names === '') return
    // What is held may have changed while nobody listened, so it is old until the engine sends it again.
    setHeld((all) => new Map([...all].map(([topic, one]) => [topic, { ...one, problem: one.problem ?? WAITING }])))
    const stops = names.split(' ').map((topic) => keep<T>((listener) => follow(topic)(listener), (event) => {
      const change = (before: Followed<T>): Followed<T> => ('data' in event ? { data: event.data, problem: null } : { ...before, problem: why(event) })
      setHeld((all) => new Map(all).set(topic, change(all.get(topic) ?? SILENT)))
    }))
    return () => { stops.forEach((stop) => { stop() }) }
  }, [names, follow, active])
  return (topic) => held.get(topic) ?? SILENT
}
