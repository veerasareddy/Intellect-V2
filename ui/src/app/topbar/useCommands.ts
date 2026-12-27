// The commands of the top bar, one on its way at a time. A command only sends: what the bar shows
// comes from the topics alone, so it changes when the engine's event says so and not at the press.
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
  const [busy, setBusy] = useState(false)
  const [refused, setRefused] = useState<string | null>(null)
  const [asked, setAsked] = useState<Asked | null>(null)
  const [stop, setStop] = useState<StopAsked | null>(null)
  const [ending, setEnding] = useState<Ending | null>(null)

  /** `again`: the confirmed command. Resolves to whether the engine accepted it. */
  const send = useCallback(async function run(call: Send, again?: Send): Promise<boolean> {
    if (going.current) return false
    going.current = true
    setBusy(true)
    setRefused(null)
    setAsked(null)
    const answer = await call()
    going.current = false
    setBusy(false)
    if (answer.kind === 'answer') return true
    if (answer.kind === 'bridge_error') {
      setRefused(UNANSWERED)
      return false
    }
    const { reason_code, message, evidence } = answer.refusal
    if (reason_code === 'CONFIRMATION_REQUIRED' && again) {
      setAsked({ text: confirmationText(evidence) ?? message, go: () => { void run(again) } })
    } else setRefused(`${message} (${reason_code})`)
    return false
  }, [])

  // A list that was confirmed is sent with its token, and the engine may answer with a newer one.
  const end = useCallback(async (of: Ending, token: string | null) => {
    if (engine === null || going.current) return
    going.current = true
    setBusy(true)
    setRefused(null)
    const answer = await engine[of](token)
    going.current = false
    setBusy(false)
    const refusal = answer.kind === 'refused' ? answer.refusal : null
    const asks = refusal?.reason_code === STOP_NEEDS_CONFIRMATION
    setStop(asks ? { of, message: refusal.message, list: stopListOf(refusal.evidence), changed: token !== null } : null)
    if (answer.kind === 'answer') setEnding(of)
    else if (!asks) setRefused(refusal === null ? UNANSWERED : `${refusal.message} (${refusal.reason_code})`)
  }, [engine])

  return {
    busy, refused, asked, stop, ending,
    forget: useCallback(() => { setRefused(null) }, []),
    cancel: useCallback(() => { setAsked(null) }, []),
    stay: useCallback(() => { setStop(null) }, []),
    end,
    engage: () => { if (engine) void send(() => engine.killSwitch(true)) },
    release: () => { if (engine) void send(() => engine.killSwitch(false), () => engine.killSwitch(false, true)) },
    dryRun: (environment: Mode['environment'], enabled: boolean) => {
      if (engine) void send(() => engine.dryRun(environment, enabled), () => engine.dryRun(environment, enabled, true))
    },
    resume: (password: string) => { if (engine) void send(() => engine.resume(password)) },
  }
}

export type Commands = ReturnType<typeof useCommands>
