// The commands of the player: one is on its way at a time, so a second press sends nothing.
import { useCallback, useEffect, useRef, useState } from 'react'
import type { Accepted, StopList } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import { STOP_NEEDS_CONFIRMATION, stopListOf } from '@/data/stop'
import { useReturnFocus } from './useReturnFocus'

/** A LOAD or a LEAVE that has not started the app again after this long is not going to. */
export const RESTART_WAIT_MS = 30_000

const UNANSWERED = 'Intellect’s engine did not answer. Look at what has happened before you press again.'

/** `token`: of the list the owner has confirmed, null on a first press. */
type Call = (token: string | null) => Promise<Answer<Accepted>>

/** A command that ends this app when the engine accepts it. */
export type Ends = 'LOAD' | 'LEAVE'

/** The engine wants the list of what is open confirmed before it does this. */
export interface Question {
  readonly of: Ends
  readonly message: string
  /** Null where this page cannot read the list. */
  readonly list: StopList | null
  /** A confirmed list was refused and this one came in its place. */
  readonly changed: boolean
  readonly call: Call
}

export interface Commands {
  /** A command is on its way, or the app is about to start again. */
  readonly busy: boolean
  /** The engine accepted a LOAD or a LEAVE: the app closes and opens again. */
  readonly restarting: boolean
  /** Half a minute has passed since a LOAD or a LEAVE and this app is still here. */
  readonly stuck: boolean
  /** Why the last command did nothing, in the engine's words. */
  readonly refused: string | null
  readonly question: Question | null
  /** Sends the same command once more, with the token of the list on screen. */
  readonly goOn: () => void
  readonly stay: () => void
  readonly forget: () => void
  /** `ends`: an accepted answer ends this app. The promise says whether it was accepted. */
  readonly send: (call: Call, ends?: Ends) => Promise<boolean>
}

export function useCommands(): Commands {
  const going = useRef(false)
  const wait = useRef<ReturnType<typeof setTimeout>>(undefined)
  const [busy, setBusy] = useState(false)
  const [restarting, setRestarting] = useState(false)
  const [stuck, setStuck] = useState(false)
  const [refused, setRefused] = useState<string | null>(null)
  const [question, setQuestion] = useState<Question | null>(null)
  useEffect(() => () => { clearTimeout(wait.current) }, [])
  const forget = useCallback(() => { setRefused(null) }, [])
  const { keep, giveBack } = useReturnFocus(question !== null)
  // A command that is on its way cannot be taken back, so the question stays with it.
  const stay = useCallback(() => {
    if (going.current) return
    giveBack()
    setQuestion(null)
  }, [giveBack])
  const run = useCallback(async (call: Call, ends: Ends | null, token: string | null) => {
    if (going.current) return false
    going.current = true
    setBusy(true)
    setRefused(null)
    // From the press: a call that is never answered is waited for no longer than an accepted one.
    // Then the question gives the screen back, or the words behind it would not be seen.
    if (ends) wait.current = setTimeout(() => { setStuck(true); setQuestion(null) }, RESTART_WAIT_MS)
    const answer = await call(token)
    const accepted = answer.kind === 'answer'
    const refusal = answer.kind === 'refused' ? answer.refusal : null
    const asks = ends !== null && refusal?.reason_code === STOP_NEEDS_CONFIRMATION
    setQuestion(asks ? { of: ends, message: refusal.message, list: stopListOf(refusal.evidence), changed: token !== null, call } : null)
    if (accepted && ends) {
      setRestarting(true)
      return true
    }
    going.current = false
    setBusy(false)
    clearTimeout(wait.current)
    setStuck(false)
    if (!accepted && !asks) setRefused(refusal === null ? UNANSWERED : refusal.message)
    return accepted
  }, [])
  const send = useCallback((call: Call, ends?: Ends) => {
    if (ends && !going.current) keep()
    return run(call, ends ?? null, null)
  }, [run, keep])
  const goOn = useCallback(() => {
    if (question?.list) void run(question.call, question.of, question.list.token)
  }, [question, run])
  return { busy, restarting, stuck, refused, question, goOn, stay, forget, send }
}
