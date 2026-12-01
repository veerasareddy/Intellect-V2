import { useEffect, useState } from 'react'
import { placeSpread, preflightSpread, type SpreadPreflight, type SpreadRequest, type SpreadSetup } from '@/data/spreads'
import { failureText } from '@/shared/failureText'
import { hasMoved } from '../logic/confirm'
import { initialForm, toRequest, withSymbol, type TicketForm } from '../logic/ticketForm'
import { usePreflightSpread, type SpreadCheckState } from './usePreflightSpread'
const PRICE_REFRESH_MS = 1000
export interface Staged { readonly request: SpreadRequest; readonly result: SpreadPreflight }
interface Ticket {
  readonly form: TicketForm
  readonly check: SpreadCheckState
  readonly staged: Staged | null
  readonly busy: boolean
  readonly notice: string | null
  readonly change: (patch: Partial<TicketForm>) => void
  readonly changeSymbol: (symbol: string) => void
  readonly review: () => void
  readonly back: () => void
  readonly send: () => void
}
/** The request that sends exactly what the owner reviewed: the reviewed net price and quantity, whatever the live price is now. */
const exactly = (s: Staged): SpreadRequest => ({ ...s.request, price_mode: 'CUSTOM', custom_net: s.result.resolved.net.toFixed(6), qty_mode: 'MAN', qty: s.result.resolved.qty, amount: 0 })
const ready = (s: SpreadCheckState): s is Extract<SpreadCheckState, { status: 'ready' }> => s.status === 'ready'
/**
 * The ticket's state: the form, the engine's checks on it (renewed every second as prices move), and the two presses. The first press
 * reviews the spread; the second sends it, and only if the engine's answer is still close to the one reviewed. If it moved, nothing is sent.
 */
export function useTicket(setup: SpreadSetup, onPlaced: (tradeId: string | null) => void): Ticket {
  const [form, setForm] = useState(() => initialForm(setup))
  const [tick, setTick] = useState(0)
  const [staged, setStaged] = useState<Staged | null>(null)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const { state: check, refresh } = usePreflightSpread(toRequest(form), tick)
  useEffect(() => {
    const id = setInterval(() => { setTick((t) => t + 1) }, PRICE_REFRESH_MS)
    return () => { clearInterval(id) }
  }, [])
  const edited = (next: TicketForm): void => { setForm(next); setStaged(null); setNotice(null) }
  const stop = (text: string): void => { setBusy(false); setStaged(null); setNotice(text) }
  const review = (): void => {
    void refresh().then((s) => {
      if (ready(s) && s.result.can_submit) { setNotice(null); setStaged({ request: s.request, result: s.result }) }
      else setNotice(ready(s) ? 'The checks no longer pass. Nothing was sent.' : 'The spread could not be checked. Nothing was sent.')
    })
  }
  const send = (): void => {
    if (!staged) return
    setBusy(true)
    void refresh().then(async (s) => {
      if (!ready(s) || !s.result.can_submit) { stop('The checks no longer pass. Nothing was sent.'); return }
      if (hasMoved(staged.result.resolved, s.result.resolved, s.result.tick)) { setBusy(false); setStaged({ request: s.request, result: s.result }); setNotice('The market moved while you were reviewing. Nothing was sent. These are the new numbers: confirm again to send.'); return }
      const exact = exactly(staged)
      const checked = await preflightSpread(exact)
      if (!checked.ok || !checked.data.can_submit) { stop('The spread you reviewed no longer passes its checks. Nothing was sent.'); return }
      const placed = await placeSpread(exact, checked.data.token)
      setBusy(false)
      if (placed.ok) { setStaged(null); setNotice(null); onPlaced(placed.data.trade_id); return }
      stop(`${failureText(placed.failure)} Nothing was sent.`)
    })
  }
  return {
    form, check, staged, busy, notice,
    change: (patch) => { edited({ ...form, ...patch }) },
    changeSymbol: (symbol) => { edited(withSymbol(form, setup, symbol)) },
    review, back: () => { setStaged(null); setNotice(null) }, send,
  }
}
