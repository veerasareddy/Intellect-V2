import { useCallback, useEffect, useRef, useState } from 'react'
import type { PositionsEngine } from '@/data/positionsEngine'
import { askedBy, confirmationOf, priceFormOf, sameWords, stillWaiting, subjectOf, toAsk, type Action, type Plan, type Seen, type Sent } from './logic/plan'

export interface Banner { readonly subject: string; readonly kind: 'ok' | 'error'; readonly text: string }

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
  readonly send: (subject: string, label: string, run: (engine: PositionsEngine) => Promise<Sent>) => boolean
  readonly dismiss: () => void
  readonly clearBanner: (subject: string) => void
}

/** After this long without an answer, the answer counts as lost. */
const ANSWER_MS = 10_000

const LOST = 'no answer from Intellect, so it is not known whether your order arrived. Nothing was sent again. ' +
  'The page has asked Intellect what stands now: look below before you order again.'

const BUSY = 'nothing was sent, because an earlier command about this still waits for its answer.'

function said(subject: string, label: string, sent: Sent): Banner {
  if (sent.kind === 'refused') return { subject, kind: 'error', text: `${label}: ${sent.refusal.message} (${sent.refusal.reason_code})` }
  if (sent.kind === 'bridge_error') return { subject, kind: 'error', text: `${label}: ${LOST}` }
  const left = (sent.data.left_out ?? []).map((one) => ` Not sold: #${one.trade_id}: ${one.message}.`).join('')
  return { subject, kind: 'ok', text: `${label}: accepted by Intellect. The list below shows what happens.${left}` }
}

/** The commands on their way, one per subject. A second press before the page has drawn again sends nothing. */
function useSending(engine: PositionsEngine) {
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set())
  const [banners, setBanners] = useState<readonly Banner[]>([])
  const flying = useRef(new Set<string>())
  const clearBanner = useCallback((subject: string) => { setBanners((held) => held.filter((one) => one.subject !== subject)) }, [])
  const show = useCallback((next: Banner) => { setBanners((held) => [...held.filter((one) => one.subject !== next.subject), next]) }, [])
  const send = useCallback<Actions['send']>((subject, label, run) => {
    if (flying.current.has(subject)) {
      show({ subject, kind: 'error', text: `${label}: ${BUSY}` })
      return false
    }
    flying.current.add(subject)
    setPending(new Set(flying.current))
    let open = true
    const end = (sent: Sent) => {
      // An answer that comes after the limit changes nothing: it was already taken as lost.
      if (!open) return
      open = false
      clearTimeout(limit)
      flying.current.delete(subject)
      setPending(new Set(flying.current))
      show(said(subject, label, sent))
      if (sent.kind === 'bridge_error') {
        engine.positions.retry()
        engine.orders.retry()
      }
    }
    const limit = setTimeout(() => { end({ kind: 'bridge_error', message: 'no answer' }) }, ANSWER_MS)
    void run(engine).then(end)
    return true
  }, [engine, show])
  return { pending, banners, send, clearBanner }
}

export function useActions(engine: PositionsEngine, seen: Seen): Actions {
  const [open, setOpen] = useState<Open | null>(null)
  const { pending, banners, send, clearBanner } = useSending(engine)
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
    const trades = pending.has('sell-all') ? [] : toAsk(data, asked.current).filter((id) => !pending.has(id))
    if (trades.length === 0) return
    const action: Action = { kind: 'unconfirmed', trades }
    setOpen({ action, shown: confirmationOf(action, seen), changed: false })
  }, [data, seen, open, subjectGone, pending])

  const answered = (action: Action) => { askedBy(action, data).forEach((id) => asked.current.add(id)) }

  return {
    action: open?.action ?? null, plan: open?.shown ?? null, changed: open?.changed ?? false,
    pending: (subject) => pending.has(subject), banners, send, clearBanner,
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
