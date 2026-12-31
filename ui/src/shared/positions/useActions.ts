import { useCallback, useEffect, useRef, useState } from 'react'
import { useSending, type Banner, type Sent } from '@/shared/useSending'
import { askedBy, confirmationOf, priceFormOf, sameWords, stillWaiting, subjectOf, toAsk, type Action, type Commands, type Plan, type Seen } from './plan'

/** The commands, and the copies of the topics that are asked anew after an answer that never came. */
export interface ActionEngine extends Commands {
  readonly positions: { readonly retry: () => void }
  readonly orders: { readonly retry: () => void }
}

/** The dialog that is open, with the words it was opened with: only those can be confirmed. */
interface Open {
  readonly action: Action
  readonly shown: Plan | null
  /** The facts moved while the owner read, so the words were replaced and are asked again. */
  readonly changed: boolean
}

export interface Actions {
  readonly action: Action | null
  readonly plan: Plan | null
  readonly changed: boolean
  /** Whether a command about this subject waits for its answer. It locks only that subject. */
  readonly pending: (subject: string) => boolean
  /** One for each subject, the newest last: what one command says never hides what went wrong with another. */
  readonly banners: readonly Banner[]
  readonly ask: (action: Action) => void
  readonly confirm: (ticked: boolean) => void
  /**
   * Sends one command once. A lost answer is never sent again: the state is asked for instead.
   * False where nothing was sent, which a banner says.
   */
  readonly send: (subject: string, label: string, run: (engine: Commands) => Promise<Sent>) => boolean
  readonly dismiss: () => void
  readonly clearBanner: (subject: string) => void
}

export function useActions(engine: ActionEngine, seen: Seen): Actions {
  const [open, setOpen] = useState<Open | null>(null)
  const lost = useCallback(() => { engine.positions.retry(); engine.orders.retry() }, [engine])
  const sending = useSending(lost)
  const { pending, banners, clearBanner } = sending
  const run = sending.send
  const send = useCallback<Actions['send']>((subject, label, command) => run(subject, label, () => command(engine)), [engine, run])
  const asked = useRef(new Set<string>())
  const { data } = seen
  const subjectGone = open !== null && confirmationOf(open.action, seen) === null && priceFormOf(open.action, seen) === null

  useEffect(() => {
    // A trade that stopped waiting is asked about anew when it waits again.
    asked.current = stillWaiting(data, asked.current)
    if (open !== null) {
      if (subjectGone) setOpen(null)
      return
    }
    // A Close all without its answer may be selling any of them: nothing is asked until it has one.
    const trades = pending('sell-all') ? [] : toAsk(data, asked.current).filter((id) => !pending(id))
    if (trades.length === 0) return
    const action: Action = { kind: 'unconfirmed', trades }
    setOpen({ action, shown: confirmationOf(action, seen), changed: false })
  }, [data, seen, open, subjectGone, pending])

  const answered = (action: Action) => { askedBy(action, data).forEach((id) => asked.current.add(id)) }

  return {
    action: open?.action ?? null, plan: open?.shown ?? null, changed: open?.changed ?? false,
    pending, banners, send, clearBanner,
    ask: (action) => { setOpen({ action, shown: confirmationOf(action, seen), changed: false }) },
    confirm: (ticked) => {
      const shown = open?.shown
      if (open === null || shown === null || shown === undefined) return
      const now = confirmationOf(open.action, seen)
      if (now === null) { setOpen(null); return }
      if (!sameWords(shown, now)) { setOpen({ action: open.action, shown: now, changed: true }); return }
      // A press that could not be sent leaves the question standing.
      if (!send(subjectOf(open.action, seen), shown.label, (e) => shown.run(e, ticked))) return
      answered(open.action)
      setOpen(null)
    },
    dismiss: () => {
      if (open !== null) answered(open.action)
      setOpen(null)
    },
  }
}
