import { useEffect, useState } from 'react'

/** What a question to the engine ends in, declared here so that `shared` needs no data import. */
export type Reply<T> =
  | { readonly kind: 'answer'; readonly data: T }
  | { readonly kind: 'refused'; readonly refusal: { readonly message: string } }
  | { readonly kind: 'bridge_error'; readonly message: string }
  | { readonly kind: 'unfit' }

/** An answer that names something else than what was asked for is not kept. */
export const fitted = <T,>(reply: Reply<T>, fits: (data: T) => boolean): Reply<T> => (reply.kind === 'answer' && !fits(reply.data) ? { kind: 'unfit' } : reply)

export interface Asked<T> {
  /** The last answer; null while none has come. */
  readonly data: T | null
  /** When that answer arrived, in the page's milliseconds: the ages in it count from here. */
  readonly at: number
  /** Why the newest question has no answer; null while the last one was answered. */
  readonly problem: string | null
}

export const NOTHING: Asked<never> = { data: null, at: 0, problem: null }

/** A question that is open this many intervals long is taken as not answered. */
export const PATIENCE = 3

export const why = (reply: Exclude<Reply<unknown>, { readonly kind: 'answer' }>): string => {
  if (reply.kind === 'refused') return `Intellect refused to answer: ${reply.refusal.message}`
  return reply.kind === 'unfit' ? 'The answer of Intellect did not fit what was asked.' : 'Intellect gave no answer that this page can read.'
}

/** Whether an answer is to be shown as old: the newest question failed, or no newer one has come. */
export const isOld = (asked: Asked<unknown>, everyMs: number, now: number): boolean =>
  asked.data !== null && (asked.problem !== null || now - asked.at > everyMs * PATIENCE)

/**
 * Asks `ask` now and every `everyMs` while `active`, one question at a time. A question that is
 * open for three intervals is given up: it is asked anew and the old answer, should it still come,
 * is left aside. A failed question keeps the last answer and says why. Another `ask` starts from nothing, so the
 * figures of one instrument never stand under the name of another.
 */
export function useAsked<T>(ask: (() => Promise<Reply<T>>) | null, everyMs: number, active: boolean): Asked<T> {
  const [held, setHeld] = useState<{ readonly of: unknown; readonly state: Asked<T> }>({ of: ask, state: NOTHING })
  useEffect(() => {
    if (ask === null || !active) return
    let alive = true
    let open: number | null = null
    let newest = 0
    const put = (change: (before: Asked<T>) => Asked<T>): void => {
      setHeld((before) => ({ of: ask, state: change(before.of === ask ? before.state : NOTHING) }))
    }
    const tick = (): void => {
      if (open !== null) {
        if (Date.now() - open < everyMs * PATIENCE) return
        put((before) => ({ ...before, problem: 'Intellect has not answered for a while.' }))
      }
      open = Date.now()
      const mine = ++newest
      void ask().then((reply) => {
        if (!alive || mine !== newest) return
        open = null
        put((before) => (reply.kind === 'answer' ? { data: reply.data, at: Date.now(), problem: null } : { ...before, problem: why(reply) }))
      })
    }
    tick()
    const id = setInterval(tick, everyMs)
    return () => { alive = false; clearInterval(id) }
  }, [ask, everyMs, active])
  return held.of === ask ? held.state : NOTHING
}
