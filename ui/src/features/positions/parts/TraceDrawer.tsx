import { useCallback } from 'react'
import type { JournalEvent, OrderTrace } from '@/contract/types'
import type { PositionsEngine } from '@/data/positionsEngine'
import { plainWord } from '@/shared/decimal'
import { Drawer } from '@/shared/Drawer'
import { etClockMs } from '@/shared/etTime'
import { useAsked } from '@/shared/useAsked'
import { usePageActive } from '@/shared/usePageActive'
import { money, price, quoteText } from '@/shared/positions/words'
import styles from './TraceDrawer.module.css'

type Value = JournalEvent['facts'][number]['value']

/** One fact as the engine wrote it. */
function factText(value: Value): string {
  switch (value.kind) {
    case 'PRICE': return price(value.value)
    case 'MONEY': return money(value.value)
    case 'REASON': return value.value.message
    case 'PERCENT': case 'TEXT': case 'QTY': case 'COUNT': return String(value.value)
  }
}

function Events({ events }: { events: OrderTrace['events'] }) {
  return (
    <ol className={styles.events}>
      {events.map((e) => (
        <li key={e.event_id}>
          <time>{etClockMs(e.at)}</time> <strong>{e.event}</strong>
          {e.facts.map((f) => <span key={f.name}> · {plainWord(f.name)} {factText(f.value)}</span>)}
          {e.reject === null ? null : <p>{e.reject.message}</p>}
        </li>
      ))}
    </ol>
  )
}

function Body({ trace }: { trace: OrderTrace }) {
  const said = trace.order.venue_status
  return (
    <>
      <dl className={styles.facts}>
        <dt>Contract at the broker</dt><dd>{trace.native_contract}</dd>
        <dt>Price on the page</dt><dd>{trace.shown === null ? '—' : quoteText(trace.shown)}</dd>
        <dt>Price when it was sent</dt><dd>{trace.checked === null ? '—' : quoteText(trace.checked)}</dd>
        <dt>Could fill at once</dt><dd>{trace.marketable === null ? '—' : trace.marketable ? 'Yes' : 'No'}</dd>
        <dt>Broker status</dt><dd>{said ?? '—'}</dd>
      </dl>
      <Events events={trace.events} />
    </>
  )
}

/** Every record of one order, the oldest first (REQ-UI-048). */
export function TraceDrawer({ engine, order, onClose }: { engine: PositionsEngine; order: string | null; onClose: () => void }) {
  const ask = useCallback(() => engine.trace(order ?? ''), [engine, order])
  const asked = useAsked(order === null ? null : ask, 2000, usePageActive())
  return (
    <Drawer open={order !== null} title="Order record" onClose={onClose}>
      {asked.problem === null ? null : <p role="alert">{asked.problem}</p>}
      {asked.data === null ? <p role="status">Asking Intellect for the record…</p> : <Body trace={asked.data} />}
    </Drawer>
  )
}
