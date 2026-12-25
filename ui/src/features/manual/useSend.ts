import { useRef, useState } from 'react'
import { placeOrder, type TicketRequest } from '@/data/manual'
import { failureText } from '@/shared/failureText'
import type { Placed } from './logic/follow'
interface Screen {
  readonly summary: string
  readonly onPlaced: () => void
  readonly setStaged: (staged: null) => void
  readonly setNotice: (notice: null) => void
  readonly setError: (error: string | null) => void
}
/**
 * Sends one order and shows how it was answered. `busy` reaches the screen with the next redraw; `sending` is true from before
 * the call until the answer is in, for whatever happens in between.
 */
export function useSend({ summary, onPlaced, setStaged, setNotice, setError }: Screen) {
  const [busy, setBusy] = useState(false)
  const [placed, setPlaced] = useState<Placed | null>(null)
  const sending = useRef(false)
  const send = async (r: TicketRequest, qty: number, how: { token: string } | { quick: true }, pressedAt: number): Promise<void> => {
    sending.current = true
    setBusy(true); setError(null); setNotice(null); setPlaced(null)
    const result = await placeOrder(r, qty, how)
    sending.current = false
    setBusy(false); setStaged(null)
    if (!result.ok) { setError(failureText(result.failure)); return }
    setPlaced({ orderId: result.data.order_id ?? '', tradeId: result.data.trade_id, ackMs: Math.round(performance.now() - pressedAt), summary })
    onPlaced()
  }
  return { busy, placed, setPlaced, sending, send }
}
