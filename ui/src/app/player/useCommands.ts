// The commands of the player: one is on its way at a time, so a second press sends nothing.
import { useCallback, useEffect, useRef, useState } from 'react'
import type { Accepted } from '@/contract/types'
import type { Answer } from '@/data/bridge'

/** A LOAD or a LEAVE that has not started the app again after this long is not going to. */
export const RESTART_WAIT_MS = 30_000

const UNANSWERED = 'Intellect’s engine did not answer. Look at what has happened before you press again.'

interface Commands {
  /** A command is on its way, or the app is about to start again. */
  readonly busy: boolean
  /** The engine accepted a LOAD or a LEAVE: the app closes and opens again. */
  readonly restarting: boolean
  /** Half a minute has passed since a LOAD or a LEAVE and this app is still here. */
  readonly stuck: boolean
  /** Why the last command did nothing, in the engine's words. */
  readonly refused: string | null
  readonly forget: () => void
  /** `restarts`: an accepted answer ends this app. The promise says whether it was accepted. */
  readonly send: (call: () => Promise<Answer<Accepted>>, restarts?: boolean) => Promise<boolean>
}

export function useCommands(): Commands {
  const going = useRef(false)
  const wait = useRef<ReturnType<typeof setTimeout>>(undefined)
  const [busy, setBusy] = useState(false)
  const [restarting, setRestarting] = useState(false)
  const [stuck, setStuck] = useState(false)
  const [refused, setRefused] = useState<string | null>(null)
  useEffect(() => () => { clearTimeout(wait.current) }, [])
  const forget = useCallback(() => { setRefused(null) }, [])
  const send = useCallback(async (call: () => Promise<Answer<Accepted>>, restarts = false) => {
    if (going.current) return false
    going.current = true
    setBusy(true)
    setRefused(null)
    // From the press: a call that is never answered is waited for no longer than an accepted one.
    if (restarts) wait.current = setTimeout(() => { setStuck(true) }, RESTART_WAIT_MS)
    const answer = await call()
    const accepted = answer.kind === 'answer'
    if (accepted && restarts) {
      setRestarting(true)
      return true
    }
    going.current = false
    setBusy(false)
    clearTimeout(wait.current)
    setStuck(false)
    if (!accepted) setRefused(answer.kind === 'refused' ? answer.refusal.message : UNANSWERED)
    return accepted
  }, [])
  return { busy, restarting, stuck, refused, forget, send }
}
