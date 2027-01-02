// The ticket in one place: the choice, whether it can be built, its check, and the order flow after BUY.
import { useReducer } from 'react'
import type { OptionChain } from '@/contract/types'
import type { TicketEngine } from '@/data/ticketEngine'
import { useLocks } from '@/shared/locks'
import { useNow } from '@/shared/useNow'
import { usePageActive } from '@/shared/usePageActive'
import { buyState } from './logic/buyButton'
import { neighbourStrike, pickByDelta } from './logic/chain'
import { atStrike, type Contract } from './logic/market'
import { buildTicket, type Built } from './logic/request'
import type { Route } from './logic/route'
import { INITIAL_TICKET, ticketReducer, type Right } from './logic/ticket'
import type { Entry } from './useEntry'
import { useOrderFlow } from './useOrderFlow'
import { STALE_MS, usePreflight } from './usePreflight'

interface Deps {
  readonly symbol: string
  /** Null while there is no chain to choose from, or the figures' source is not known. */
  readonly chain: OptionChain | null
  readonly engine: TicketEngine
  readonly route: Route
  readonly entry: Entry
}

/** The check of the ticket as it stands, and whether it is older than a check counts for. */
function useChecked(engine: TicketEngine, built: Built, contract: Contract | null, busy: boolean) {
  const quote = `${contract?.option.bid ?? ''}|${contract?.option.ask ?? ''}`
  const checker = usePreflight(engine, built.ok ? built.ticket : null, quote, usePageActive() && !busy)
  const now = useNow(1000).getTime()
  return { checker, old: checker.state.status === 'ready' && now - checker.state.at > STALE_MS }
}

export function useTicketSession({ symbol, chain, engine, route, entry }: Deps) {
  const [ticket, dispatch] = useReducer(ticketReducer, INITIAL_TICKET)
  const contract = atStrike(chain, ticket.strike, ticket.right)
  const built = buildTicket(ticket, contract?.option ?? null, route.account)
  const { checker, old } = useChecked(engine, built, contract, entry.busy)
  const lock = useLocks().opening(symbol) ?? route.problem ?? entry.lock
  const label = contract?.label ?? null
  const flow = useOrderFlow({
    ticket: built.ok ? built.ticket : null, choices: built.ok ? built.choices : null, check: checker.check, bid: contract?.option.bid ?? null,
    quick: ticket.quick && !route.real, lock, busy: entry.busy,
    send: (order, how) => { checker.drop(); entry.send(order, how, `BUY ${label ?? ''}`) },
  })
  const buy = buyState({ built, state: checker.state, old, contract: label, busy: entry.busy })
  const pick = (delta: number, right: Right = ticket.right): void => { dispatch({ kind: 'delta', delta, strike: pickByDelta(chain, right, delta) }) }
  const move = (step: 1 | -1): void => { const strike = neighbourStrike(chain, ticket.strike, step); if (strike !== null) dispatch({ kind: 'strike', strike }) }
  return { ticket, dispatch, contract, built, check: checker.state, old, lock, flow, buy, pick, move }
}

export type TicketSession = ReturnType<typeof useTicketSession>
