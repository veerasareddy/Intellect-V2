import { useCallback, useRef, useState } from 'react'
import type { Preflight, TicketRequest } from '@/data/manual'
import type { Placed } from './logic/follow'
import { confirmStaged, quickPress, stage, type Desk, type Now } from './orderSteps'
import type { PreflightState } from './usePreflight'
import { useRuns } from './useRuns'
import { useSend } from './useSend'
import { useStagedGuards } from './useStagedGuards'
/** An order the owner has asked for and has not yet confirmed: shown in a dialog (`confirm`) or armed on the ticket (`armed`). */
export interface Staged { readonly mode: 'confirm' | 'armed'; readonly request: TicketRequest; readonly choices: string; readonly result: Preflight; readonly bid: number; readonly at: number }
export interface FlowInput {
  readonly request: TicketRequest | null
  /** What the owner chose, apart from the price the market gives (see `Built`), or null when the ticket cannot be built. */
  readonly choices: string | null
  readonly preflight: { readonly state: PreflightState; readonly refresh: () => Promise<PreflightState> }
  readonly bid: number | null
  readonly tick: number | null
  readonly quick: boolean
  readonly armWindowS: number
  readonly summary: string
  readonly onPlaced: () => void
  /** Why no entry may be made now (`shared/locks`); null where one may. The button and the keys both come through here. */
  readonly lock: string | null
}
export interface OrderFlow {
  readonly staged: Staged | null
  readonly busy: boolean
  readonly notice: string | null
  readonly error: string | null
  readonly placed: Placed | null
  readonly press: () => void
  readonly arm: () => void
  readonly commit: () => void
  readonly cancel: () => void
  readonly dismiss: () => void
  readonly lock: string | null
}
/**
 * One BUY from press to acknowledgement (REQ-UI-019, REQ-UI-020). The order is staged with the numbers the owner saw. At the
 * moment of confirming, if the bid has moved by more than a tick, or the pre-flight has expired and now says something
 * different, nothing is sent: the new numbers are shown and the owner confirms again. Quick mode skips only the confirmation.
 */
export function useOrderFlow(input: FlowInput): OrderFlow {
  const { choices, bid, quick, armWindowS, summary, onPlaced, lock } = input
  const [staged, setStaged] = useState<Staged | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const { busy, placed, setPlaced, sending, send } = useSend({ summary, onPlaced, setStaged, setNotice, setError })
  const { start, end } = useRuns()
  // A guard that drops the order ends its run, as Cancel does; an order already on its way is nobody's to drop.
  const clear = useCallback((why: string): void => { if (!sending.current) { end(); setStaged(null); setNotice(why) } }, [sending, end])
  useStagedGuards({ staged, sending: busy, choices, armWindowS, lock, clear })
  // Read at the last moment too: a lock may come while a check is being waited for.
  const locked = useRef(lock)
  locked.current = lock
  const unlocked = (): boolean => {
    if (locked.current !== null) setNotice(`${locked.current} Nothing was sent.`)
    return locked.current === null
  }
  const latest = useRef<Now>({ bid, choices, staged })
  latest.current = { bid, choices, staged }
  /** For one press: the time from the press to the acknowledgement counts from `pressedAt`, or from the sending in quick mode. */
  const desk = (pressedAt?: number): Desk => ({
    input, latest, setNotice, setError,
    send: async (r, qty, how) => { if (unlocked()) await send(r, qty, how, pressedAt ?? performance.now()) },
    setStaged: (next) => { if (next !== null) setPlaced(null); setStaged(next) },
  })
  /** Between the call and the redraw only the ref knows of an order on its way; between the answer and the redraw only `busy`. */
  const onItsWay = (): boolean => busy || sending.current
  return {
    staged, busy, notice, error, placed,
    press: () => { if (unlocked()) start((live) => (quick ? quickPress(desk(), live) : stage(desk(), 'confirm', live))) },
    arm: () => { if (unlocked()) start((live) => stage(desk(), 'armed', live)) },
    commit: () => { if (unlocked() && staged && !onItsWay()) start((live) => confirmStaged(desk(performance.now()), staged, live)) },
    lock,
    cancel: () => { if (!onItsWay()) { end(); setStaged(null); setNotice(null) } },
    dismiss: () => { setPlaced(null); setError(null); setNotice(null) },
  }
}
