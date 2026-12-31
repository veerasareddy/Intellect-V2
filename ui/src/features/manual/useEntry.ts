// The sending of one order and what was answered. It lives above the instrument on screen, so a change of
// instrument never forgets an order on its way or its refusal.
import { useState } from 'react'
import type { OrderTicket } from '@/contract/types'
import type { PositionsEngine } from '@/data/positionsEngine'
import type { TicketEngine } from '@/data/ticketEngine'
import { useSending, type Banner } from '@/shared/useSending'
import type { Placed } from './logic/follow'

const SUBJECT = 'entry'
const LOST_LOCK = 'The answer to your last order was lost. Look at the orders below, then close that message.'

export interface Entry {
  readonly busy: boolean
  /** What the last order was answered when that was no success; it stays until dismissed or answered anew. */
  readonly refusal: Banner | null
  /** No entry while the answer of the last one is lost. */
  readonly lock: string | null
  readonly placed: Placed | null
  readonly send: (ticket: OrderTicket, how: { readonly preflight_token: string } | { readonly quick: true }, summary: string) => void
  readonly clearRefusal: () => void
  readonly clearPlaced: () => void
}

export function useEntry(engine: PositionsEngine, orders: TicketEngine): Entry {
  const sending = useSending(() => { engine.positions.retry(); engine.orders.retry() })
  const [placed, setPlaced] = useState<Placed | null>(null)
  const banner = sending.banners.find((b) => b.kind === 'error') ?? null
  return {
    busy: sending.pending(SUBJECT), refusal: banner, lock: banner?.lost === true ? LOST_LOCK : null, placed,
    send: (ticket, how, summary) => {
      const pressed = performance.now()
      setPlaced(null)
      sending.send(SUBJECT, summary, () => orders.place({ ...ticket, ...how }), (answer) => {
        if (answer.kind !== 'answer') return
        setPlaced({ orderId: answer.data.order_id, tradeId: answer.data.trade_id, ackMs: Math.round(performance.now() - pressed), summary })
      })
    },
    clearRefusal: () => { sending.clearBanner(SUBJECT) },
    clearPlaced: () => { setPlaced(null) },
  }
}
