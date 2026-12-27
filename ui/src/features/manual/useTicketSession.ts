import { useEffect, useMemo, useReducer } from 'react'
import type { Manual, OptionView } from '@/data/manual'
import type { Positions } from '@/data/positions'
import { buyState } from './logic/buyButton'
import { neighbourStrike, optionAt, pickByDelta } from './logic/chain'
import { followOrder } from './logic/follow'
import { buildRequest } from './logic/request'
import { initialTicket, ticketReducer, type Right } from './logic/ticket'
import { useLocks } from '@/shared/locks'
import { useOrderFlow } from './useOrderFlow'
import { usePreflight } from './usePreflight'
/** What the owner has chosen and the contract it loads. The first strike is picked from the configured delta; after that only the owner changes it. */
function useChoice(data: Manual) {
  const [ticket, dispatch] = useReducer(ticketReducer, data.defaults, initialTicket)
  const rows = useMemo(() => data.chain?.rows ?? [], [data.chain])
  const option = optionAt(rows, ticket.strike, ticket.right)
  useEffect(() => {
    if (ticket.strike !== null || rows.length === 0) return
    const strike = pickByDelta(rows, ticket.right, ticket.delta)
    if (strike !== null) dispatch({ kind: 'strike', strike })
  }, [rows, ticket.strike, ticket.right, ticket.delta])
  const pick = (delta: number, right: Right = ticket.right): void => { dispatch({ kind: 'delta', delta, strike: pickByDelta(rows, right, delta) }) }
  const move = (step: 1 | -1): void => { const strike = neighbourStrike(rows, ticket.strike, step); if (strike !== null) dispatch({ kind: 'strike', strike }) }
  return { ticket, dispatch, option, pick, move }
}
interface Facts { readonly bid: number | null; readonly quoteKey: string; readonly tick: number | null; readonly label: string | null; readonly contractId: string | null }
/** What the flow and the button need to know about the loaded contract, or nothing for each when none is loaded. */
function factsOf(option: OptionView | null): Facts {
  if (option === null) return { bid: null, quoteKey: 'none', tick: null, label: null, contractId: null }
  return { bid: option.bid, quoteKey: `${String(option.bid)}|${String(option.ask)}`, tick: option.tick, label: option.label, contractId: option.contract_id }
}
/** The ticket in one place: the choice, whether it can be built, its pre-flight, and the order flow after BUY. */
export function useTicketSession(data: Manual, strip: Positions | null, onPlaced: () => void) {
  const { ticket, dispatch, option, pick, move } = useChoice(data)
  const facts = factsOf(option)
  const built = buildRequest(ticket, option, data.route.venue_id)
  const request = built.ok ? built.request : null
  const preflight = usePreflight(request, facts.quoteKey)
  const tick = preflight.state.status === 'ready' ? preflight.state.result.quote.tick : facts.tick
  const lock = useLocks().opening(data.instruments.find((i) => i.selected)?.symbol ?? '')
  const flow = useOrderFlow({ lock, request,choices: built.ok ? built.choices : null, preflight, bid: facts.bid, tick, quick: ticket.quick && !data.route.real_money, armWindowS: data.defaults.arm_window_s, summary: `BUY ${facts.label ?? ''}`, onPlaced })
  const buy = buyState({ built, state: preflight.state, contract: facts.label, busy: flow.busy, bid: facts.bid })
  const followed = flow.placed && strip ? followOrder(flow.placed, strip.orders, strip.positions) : null
  return { ticket, dispatch, option, contractId: facts.contractId, built, preflight, flow, buy, followed, pick, move }
}
export type TicketSession = ReturnType<typeof useTicketSession>
