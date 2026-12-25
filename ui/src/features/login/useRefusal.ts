// The last refusal as the engine worded it, the shake that goes with it, and the wait it told of.
import { useCallback, useEffect, useState } from 'react'
import type { Answer } from '@/data/bridge'

const SHAKE_MS = 500
const UNANSWERED = 'Intellect did not answer. Try again. If this stays, quit Intellect and open it again.'

type Failure = Exclude<Answer<unknown>, { readonly kind: 'answer' }>

/** `untilTheWaitEnds`: the words speak of a wait, so they end with it. */
interface Told { readonly words: string; readonly untilTheWaitEnds: boolean }
const NOTHING: Told = { words: '', untilTheWaitEnds: false }

/** The wait the engine told in a refusal, and nothing for any other answer. */
function secondsIn(failure: Failure): number {
  if (failure.kind !== 'refused' || failure.refusal.reason_code !== 'SIGN_IN_WAIT') return 0
  const seconds = failure.refusal.evidence.seconds_left
  return typeof seconds === 'number' ? seconds : 0
}

interface Refusals {
  /** Empty when there is nothing to say. */
  readonly error: string
  readonly shake: boolean
  /** Seconds until the engine takes another entry, counted down from what it said. */
  readonly wait: number
  readonly refused: (failure: Failure) => void
  /** Puts the last refusal away, but not one whose wait still runs. */
  readonly typed: () => void
}

export function useRefusal(): Refusals {
  const [told, setTold] = useState<Told>(NOTHING)
  const [shake, setShake] = useState(false)
  const [wait, setWait] = useState(0)

  useEffect(() => {
    if (!shake) return
    const id = setTimeout(() => { setShake(false) }, SHAKE_MS)
    return () => { clearTimeout(id) }
  }, [shake])

  useEffect(() => {
    if (wait <= 0) return
    const id = setTimeout(() => { setWait((n) => n - 1) }, 1000)
    return () => { clearTimeout(id) }
  }, [wait])

  const refused = useCallback((failure: Failure) => {
    const seconds = secondsIn(failure)
    setTold({ words: failure.kind === 'refused' ? failure.refusal.message : UNANSWERED, untilTheWaitEnds: seconds > 0 })
    setShake(true)
    setWait(seconds)
  }, [])

  const typed = useCallback(() => { if (wait === 0) setTold(NOTHING) }, [wait])

  return { error: told.untilTheWaitEnds && wait === 0 ? '' : told.words, shake, wait, refused, typed }
}
