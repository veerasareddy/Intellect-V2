// The commands of the top bar. A command only sends: what the bar shows comes from the topics
// alone, so it changes when the engine's event says so and not at the press. One is on its way at a
// time, except the kill switch, which waits for nothing (16 §4).
import { useCallback, useRef, useState } from 'react'
import type { Accepted, Mode, StopList } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { ControlEngine } from '@/data/controls'
import { STOP_NEEDS_CONFIRMATION, stopListOf } from '@/data/stop'
import { confirmationText } from './words'

const UNANSWERED = 'Intellect’s engine did not answer. Look at the bar before you press again.'

type Ending = 'shutdown' | 'restart'

type Send = () => Promise<Answer<Accepted>>

/** The engine asked for a confirmation; `go` sends the command again, confirmed. */
interface Asked {
  readonly text: string
  readonly go: () => void
}

/** The engine wants the list of what is open confirmed before it stops (19 §4). */
interface StopAsked {
  readonly of: Ending
  readonly message: string
  /** Null where this page cannot read the list. */
  readonly list: StopList | null
  readonly changed: boolean
}

export function useCommands(engine: ControlEngine | null) {
  const going = useRef(false)
  // The command whose answer the others wait for, by name.
  const [waiting, setWaiting] = useState<string | null>(null)
  const [refused, setRefused] = useState<string | null>(null)
  const [asked, setAsked] = useState<Asked | null>(null)
  const [stop, setStop] = useState<StopAsked | null>(null)
  const [ending, setEnding] = useState<Ending | null>(null)

  /** Sends one command and shows how it was answered. `again` sends the confirmed one. */
  const send = useCallback(async (call: Send, again?: () => void): Promise<void> => {
    setRefused(null)
    setAsked(null)
    const answer = await call()
    if (answer.kind === 'answer') return
    if (answer.kind === 'bridge_error') {
      setRefused(UNANSWERED)
      return
    }
    const { reason_code, message, evidence } = answer.refusal
    if (reason_code === 'CONFIRMATION_REQUIRED' && again) setAsked({ text: confirmationText(evidence) ?? message, go: again })
    else setRefused(`${message} (${reason_code})`)
  }, [])

  const inTurn = useCallback(async (name: string, call: () => Promise<void>): Promise<void> => {
    if (going.current) return
    going.current = true
    setWaiting(name)
    await call()
    going.current = false
    setWaiting(null)
  }, [])

  // A list that was confirmed is sent with its token, and the engine may answer with a newer one.
  const end = useCallback((of: Ending, token: string | null) => inTurn(of === 'restart' ? 'Restart' : 'Shutdown', async () => {
    if (engine === null) return
    setRefused(null)
    const answer = await engine[of](token)
    const refusal = answer.kind === 'refused' ? answer.refusal : null
    const asks = refusal?.reason_code === STOP_NEEDS_CONFIRMATION
    setStop(asks ? { of, message: refusal.message, list: stopListOf(refusal.evidence), changed: token !== null } : null)
    if (answer.kind === 'answer') setEnding(of)
    else if (!asks) setRefused(refusal === null ? UNANSWERED : `${refusal.message} (${refusal.reason_code})`)
  }), [engine, inTurn])

  const release = (confirm: boolean): void => {
    if (engine) void send(() => engine.killSwitch(false, confirm), confirm ? undefined : () => { release(true) })
  }
  const dryRun = (environment: Mode['environment'], enabled: boolean, confirm = false): void => {
    if (!engine) return
    const again = confirm ? undefined : () => { dryRun(environment, enabled, true) }
    void inTurn('Dry Run', () => send(() => engine.dryRun(environment, enabled, confirm), again))
  }

  return {
    waiting, refused, asked, stop, ending,
    forget: useCallback(() => { setRefused(null) }, []),
    cancel: useCallback(() => { setAsked(null) }, []),
    stay: useCallback(() => { setStop(null) }, []),
    end,
    engage: () => { if (engine) void send(() => engine.killSwitch(true)) },
    release: () => { release(false) },
    dryRun,
    resume: (password: string) => { if (engine) void inTurn('Resume', () => send(() => engine.resume(password))) },
  }
}

export type Commands = ReturnType<typeof useCommands>
