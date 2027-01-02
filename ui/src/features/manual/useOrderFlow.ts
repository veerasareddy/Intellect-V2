import { useCallback, useRef, useState } from 'react'
import type { OrderTicket, Preflight } from '@/contract/types'
import { confirmStaged, quickPress, stage, type Desk, type Now } from './orderSteps'
import type { CheckState } from './usePreflight'
import { useRuns } from './useRuns'
import { useStagedGuards } from './useStagedGuards'

/** How long an armed order waits for its second press (18, `manual.arm_window_s`, which is not yet a setting). */
export const ARM_WINDOW_S = 5

/** An order the owner has asked for and has not yet confirmed: shown in a dialog (`confirm`) or armed on the ticket (`armed`). */
export interface Staged {
  readonly mode: 'confirm' | 'armed'
  readonly ticket: OrderTicket
  readonly choices: string
  readonly result: Preflight
  readonly at: number
}

export interface FlowInput {
  readonly ticket: OrderTicket | null
  /** What the owner chose, apart from the price the market gives, or null when the ticket cannot be built. */
  readonly choices: string | null
  readonly check: (ticket: OrderTicket) => Promise<CheckState>
  /** The bid of the chain now. */
  readonly bid: string | null
  readonly quick: boolean
  /** Why no entry may be made now; null where one may. The button and the keys both come through here. */
  readonly lock: string | null
  /** An order is on its way. */
  readonly busy: boolean
  readonly send: Desk['send']
}

export interface OrderFlow {
  readonly staged: Staged | null
  readonly notice: string | null
  readonly error: string | null
  readonly press: () => void
  readonly arm: () => void
  readonly commit: () => void
  readonly cancel: () => void
  readonly dismiss: () => void
}

/**
 * One BUY from press to sending (REQ-UI-019, REQ-UI-020). The order is staged with the numbers the owner saw. At the
 * moment of confirming it is checked again, and if the bid has moved by more than a tick, or the check says something
 * else, nothing is sent: the new numbers are shown and the owner confirms again. Quick mode skips only the confirmation.
 */
export function useOrderFlow(input: FlowInput): OrderFlow {
  const { choices, quick, lock, busy, send } = input
  const [staged, setStaged] = useState<Staged | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const { start, end } = useRuns()
  // Between the call and the redraw only this ref knows of an order on its way.
  const sent = useRef(false)
  sent.current = busy
  // A guard that drops the order ends its run, as Cancel does.
  const clear = useCallback((why: string): void => { end(); setStaged(null); setNotice(why) }, [end])
  useStagedGuards({ staged, sending: busy, choices, armWindowS: ARM_WINDOW_S, lock, clear })
  const latest = useRef<Now>({ input, staged })
  latest.current = { input, staged }
  /** Read at the last moment too: a lock may come while a check is being waited for. */
  const unlocked = (): boolean => {
    const why = latest.current.input.lock
    if (why !== null) setNotice(`${why} Nothing was sent.`)
    return why === null
  }
  const desk: Desk = {
    input, latest, setNotice, setError, setStaged,
    send: (ticket, how) => {
      if (!unlocked() || sent.current) return
      sent.current = true
      setStaged(null); setNotice(null)
      send(ticket, how)
    },
  }
  return {
    staged, notice, error,
    press: () => { if (unlocked() && !sent.current) start((live) => (quick ? quickPress(desk, live) : stage(desk, 'confirm', live))) },
    arm: () => { if (unlocked() && !sent.current) start((live) => stage(desk, 'armed', live)) },
    commit: () => { if (unlocked() && staged && !sent.current) start((live) => confirmStaged(desk, staged, live)) },
    cancel: () => { if (!sent.current) { end(); setStaged(null); setNotice(null) } },
    dismiss: () => { setError(null); setNotice(null) },
  }
}
