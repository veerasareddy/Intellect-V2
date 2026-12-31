// What the lower half and the ticket read from the engine: what is held and working, where orders go and
// which account is there. A value that is not current is not used.
import { useMemo, useState } from 'react'
import type { Mode, Order, Position, Positions, PositionTotals, Venue } from '@/contract/types'
import { modeCopy } from '@/data/mode'
import type { PositionsEngine } from '@/data/positionsEngine'
import { tradesEngine } from '@/data/trades'
import { isOld, useAsked } from '@/shared/useAsked'
import { useCopy } from '@/shared/useCopy'
import { useNow } from '@/shared/useNow'
import { usePageActive } from '@/shared/usePageActive'
import { routeFor, type Route } from './logic/route'

const BOOK_MS = 2000

const NO_TOTALS: PositionTotals = {
  positions: 0, working_orders: 0, contracts: 0, covered: 0, cost: null, value: null, net_pnl: null,
  if_targets_fill: null, max_loss: null, reward_to_risk: null,
}
/** Stands in while nothing has come, so that the dialogs have something to look in. It is never shown. */
const NOTHING_HELD: Positions = { positions: [], totals: { real: NO_TOTALS, dry_run: NO_TOTALS }, unassigned: [] }

export interface Book {
  /** What the engine sent; null while nothing has come, which is not "none". */
  readonly data: Positions | null
  readonly seen: { readonly data: Positions; readonly orders: readonly Order[] }
  readonly orders: readonly Order[] | null
  readonly positions: readonly Position[]
  /** What is shown of positions and orders may be old. */
  readonly old: boolean
  readonly mode: Mode | null
  readonly venues: readonly Venue[] | null
  readonly route: Route
  readonly pick: (account: string) => void
}

/** The brokers and their accounts, only while the answer is current. */
function useVenues(engine: PositionsEngine): readonly Venue[] | null {
  const active = usePageActive()
  const [trades] = useState(() => tradesEngine())
  const status = useAsked(trades?.status ?? null, BOOK_MS, active)
  const session = status.data?.session?.session ?? null
  // Another session, or none, is another question: the accounts of the last one are never used.
  const ask = useMemo(() => async () => {
    const answer = await engine.venues()
    return answer.kind === 'answer' ? { ...answer, data: { ...answer.data, session } } : answer
  }, [engine, session])
  const venues = useAsked(ask, BOOK_MS, active)
  const now = useNow(1000).getTime()
  if (venues.data?.session !== session || isOld(venues, BOOK_MS, now) || isOld(status, BOOK_MS, now)) return null
  return venues.data.venues
}

export function useBook(engine: PositionsEngine): Book {
  const [mode] = useState(() => modeCopy())
  const [picked, setPicked] = useState<string | null>(null)
  const positions = useCopy(engine.positions)
  const orders = useCopy(engine.orders)
  const modes = useCopy(mode)
  const venues = useVenues(engine)
  const known = modes.current ? modes.data : null
  const route = useMemo(() => routeFor(known, venues, picked), [known, venues, picked])
  const old = [positions, orders].some((topic) => topic.data !== null && !topic.current)
  const { data } = positions
  const working = orders.data === null ? null : orders.data.orders
  return {
    data, orders: working, positions: data === null ? [] : data.positions, old, mode: known, venues, route, pick: setPicked,
    seen: { data: data ?? NOTHING_HELD, orders: working ?? [] },
  }
}
