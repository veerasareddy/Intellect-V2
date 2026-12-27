// One copy of each topic and key for the whole app (19 §5): the first reader subscribes, the others
// get the same copy, the last one that leaves ends it. The order of the messages is checked by
// `bridge.ts`; here the snapshot and the changes it lets through become the copy.
import type { TopicEvent } from './bridge'

interface Copy<T> {
  /** As the engine last sent it; null while nothing has come. */
  readonly data: T | null
  /** False while `data` is missing or may be old, also when the engine's messages have stopped. */
  readonly current: boolean
  /** Why the copy could not be kept up, in words. */
  readonly problem: string | null
}

export interface TopicCopy<T> {
  readonly get: () => Copy<T>
  /** A reader joins; the function it gets back takes it out again. */
  readonly subscribe: (told: () => void) => () => void
  /** A new subscription for a copy whose connection failed. It starts from a snapshot. */
  readonly retry: () => void
}

/** Subscribes to the topic of `key` and returns the function that unsubscribes. */
type Open<S, D> = (key: string, listener: (event: TopicEvent<S, D>) => void) => () => Promise<unknown>

const EMPTY = { data: null, current: false, problem: null } as const

type Failure = Extract<TopicEvent<never, never>, { readonly kind: 'refused' | 'bridge_error' }>
const why = (failure: Failure): string => (failure.kind === 'refused' ? `${failure.refusal.message} (${failure.refusal.reason_code})` : failure.message)

/** A change that cannot be put in was missed, so the copy says that it is not current. */
function changed<S, D>(held: Copy<S>, change: D, apply: (held: S, change: D) => S): Copy<S> {
  // Only onto a current copy: nothing newer is applied to one that may have missed a change.
  if (!held.current || held.data === null) return held
  try {
    return { ...held, data: apply(held.data, change) }
  } catch (error) {
    const reason = error instanceof Error ? error.message : 'no reason given'
    return { ...held, current: false, problem: `A change could not be applied: ${reason}` }
  }
}

/** What the copy holds after one message. */
function next<S, D>(held: Copy<S>, event: TopicEvent<S, D>, apply: (held: S, change: D) => S): Copy<S> {
  if (event.kind === 'snapshot') return { data: event.data, current: true, problem: null }
  if (event.kind === 'delta') return changed(held, event.data, apply)
  if (event.kind === 'stale') return { ...held, current: false }
  return { ...held, current: false, problem: why(event) }
}

function copyOf<S, D>(open: (listener: (event: TopicEvent<S, D>) => void) => () => Promise<unknown>, apply: (held: S, change: D) => S): TopicCopy<S> {
  let state: Copy<S> = EMPTY
  let close: (() => Promise<unknown>) | null = null
  let retrying = false
  const readers = new Set<{ readonly told: () => void }>()
  // A reader that throws does not keep the news from the others; its error is still raised.
  const tell = () => {
    readers.forEach((reader) => {
      try {
        reader.told()
      } catch (error) {
        queueMicrotask(() => { throw error })
      }
    })
  }
  const set = (value: Copy<S>) => {
    state = value
    tell()
  }
  const start = () => open((event) => { set(next(state, event, apply)) })

  return {
    get: () => state,
    subscribe: (told) => {
      const reader = { told }
      readers.add(reader)
      close ??= start()
      return () => {
        readers.delete(reader)
        if (readers.size > 0) return
        void close?.()
        close = null
        state = EMPTY
      }
    },
    retry: () => {
      if (close === null || retrying) return
      void close()
      state = { ...state, current: false, problem: null }
      close = start()
      retrying = true // a reader that is told of this one starts no other
      tell() // after the new one stands: a reader that leaves now ends it
      retrying = false
    },
  }
}

/**
 * The copies of one topic, one for each key; a topic without a key has the key ''. `apply` puts one
 * change into the held copy and returns the new one.
 */
export function topicCopies<S, D>(open: Open<S, D>, apply: (held: S, change: D) => S): (key?: string) => TopicCopy<S> {
  const copies = new Map<string, TopicCopy<S>>()
  return (key = '') => {
    let copy = copies.get(key)
    if (copy === undefined) {
      copy = copyOf<S, D>((listener) => open(key, listener), apply)
      copies.set(key, copy)
    }
    return copy
  }
}
