import { useState } from 'react'
import { positionsEngine, type PositionsEngine } from '@/data/positionsEngine'
import { ticketEngine, type TicketEngine } from '@/data/ticketEngine'
import { NeedsApp } from '@/shared/NeedsApp'
import { PageHeader } from '@/shared/PageHeader'
import { useActions } from '@/shared/positions/useActions'
import { SyntheticMark } from '@/shared/SyntheticMark'
import { TRADED } from './logic/market'
import { RouteChips } from './parts/RouteChips'
import { useBook } from './useBook'
import { useEntry } from './useEntry'
import { useMarket } from './useMarket'
import { Workstation } from './Workstation'
import styles from './ManualPage.module.css'

interface Engines { readonly positions: PositionsEngine; readonly orders: TicketEngine }

function Desk({ positions, orders }: Engines) {
  const [symbol, setSymbol] = useState(TRADED[0] ?? 'SPX')
  const [legend, setLegend] = useState(false)
  const market = useMarket()
  const book = useBook(positions)
  const entry = useEntry(positions, orders)
  const actions = useActions(positions, book.seen)
  return (
    <>
      <PageHeader title="Manual Orders" subtitle={symbol}>
        {market.synthetic ? <SyntheticMark /> : null}
        <RouteChips route={book.route} onPick={book.pick} onLegend={() => { setLegend(true) }} />
      </PageHeader>
      <Workstation key={symbol} symbol={symbol} market={market} actions={actions} orders={orders} book={book} entry={entry} onInstrument={setSymbol} legend={legend} onLegend={setLegend} />
    </>
  )
}

/** Place a trade as fast and safely as possible: instrument, chart, option chain, ticket, and the working orders and positions of the instrument on screen. */
export function ManualPage() {
  const [engines] = useState<Engines | null>(() => {
    const positions = positionsEngine()
    const orders = ticketEngine()
    return positions === null || orders === null ? null : { positions, orders }
  })
  return (
    <div className={styles.page}>
      {engines === null ? (
        <>
          <PageHeader title="Manual Orders" subtitle="—" />
          <NeedsApp title="Manual Orders" />
        </>
      ) : <Desk {...engines} />}
    </div>
  )
}
