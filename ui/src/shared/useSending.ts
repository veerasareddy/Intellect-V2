// One press, one command. A command is sent once and never again: an answer that does not come is
// said as not known. What it said stays until it is dismissed or the same subject is answered anew.
import { useCallback, useEffect, useRef, useState } from 'react'

export interface Banner { readonly subject: string; readonly kind: 'ok' | 'error'; readonly text: string; /** The answer never came. */ readonly lost?: true }

/** What a command ends in, declared here so that `shared` needs no data import. */
export type Sent =
  | {
    readonly kind: 'answer'
    readonly data: { readonly command_id: string; readonly left_out?: readonly LeftOut[] }
  }
  | { readonly kind: 'refused'; readonly refusal: { readonly reason_code: string; readonly message: string } }
  | { readonly kind: 'bridge_error'; readonly message: string }

/** A position that Close all did not sell, or an order that Cancel all did not cancel (19 §4). */
type LeftOut = { readonly trade_id: string; readonly message: string } | { readonly order_id: string; readonly message: string }
const leftOut = (one: LeftOut): string =>
  'trade_id' in one ? ` Not sold: #${one.trade_id}: ${one.message}.` : ` Not cancelled: #${one.order_id}: ${one.message}.`
interface Sending {
  /** Whether a command about this subject waits for its answer. It locks only that subject. */
  readonly pending: (subject: string) => boolean
  /** One for each subject, the newest last: what one command says never hides what went wrong with another. */
  readonly banners: readonly Banner[]
  /** False where nothing was sent, which a banner says. */
  readonly send: <T extends Sent>(subject: string, label: string, run: () => Promise<T>, then?: (answer: T) => void) => boolean
  readonly clearBanner: (subject: string) => void
}

/** After this long without an answer, the answer counts as lost. */
const ANSWER_MS = 10_000

const LOST = 'no answer from Intellect, so it is not known whether your order arrived. Nothing was sent again. ' +
  'The page has asked Intellect what stands now: look below before you order again.'

const BUSY = 'nothing was sent, because an earlier command about this still waits for its answer.'

function said(subject: string, label: string, sent: Sent): Banner {
  if (sent.kind === 'refused') return { subject, kind: 'error', text: `${label}: ${sent.refusal.message} (${sent.refusal.reason_code})` }
  if (sent.kind === 'bridge_error') return { subject, kind: 'error', text: `${label}: ${LOST}`, lost: true }
  const left = (sent.data.left_out ?? []).map(leftOut).join('')
  return { subject, kind: 'ok', text: `${label}: accepted by Intellect. The list below shows what happens.${left}` }
}

/** The commands on their way, one per subject. `onLost` asks for the state after an answer that never came. */
export function useSending(onLost: () => void): Sending {
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set())
  const [banners, setBanners] = useState<readonly Banner[]>([])
  const flying = useRef(new Set<string>())
  const lost = useRef(onLost)
  useEffect(() => { lost.current = onLost }, [onLost])
  const clearBanner = useCallback((subject: string) => { setBanners((held) => held.filter((one) => one.subject !== subject)) }, [])
  const show = useCallback((next: Banner) => { setBanners((held) => [...held.filter((one) => one.subject !== next.subject), next]) }, [])
  const send = useCallback<Sending['send']>((subject, label, run, then) => {
    // A second press before the page has drawn again sends nothing.
    if (flying.current.has(subject)) {
      show({ subject, kind: 'error', text: `${label}: ${BUSY}` })
      return false
    }
    flying.current.add(subject)
    setPending(new Set(flying.current))
    let open = true
    const end = (sent: Sent) => {
      // An answer that comes after the limit changes nothing: it was already taken as lost.
      if (!open) return false
      open = false
      clearTimeout(limit)
      flying.current.delete(subject)
      setPending(new Set(flying.current))
      show(said(subject, label, sent))
      if (sent.kind === 'bridge_error') lost.current()
      return true
    }
    const limit = setTimeout(() => { end({ kind: 'bridge_error', message: 'no answer' }) }, ANSWER_MS)
    void run().then((answer) => { if (end(answer)) then?.(answer) })
    return true
  }, [show])
  return { pending: useCallback((subject: string) => pending.has(subject), [pending]), banners, send, clearBanner }
}
