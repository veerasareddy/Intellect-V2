import { Panel } from '@/shared/Panel'
import type { Contract } from '../logic/market'
import { limitOf } from '../logic/request'
import type { Route } from '../logic/route'
import type { Ticket } from '../logic/ticket'
import type { Entry } from '../useEntry'
import type { TicketSession } from '../useTicketSession'
import { BuyBar } from './BuyBar'
import { ChecksList } from './ChecksList'
import { EntryPicker } from './EntryPicker'
import { PriceTrio } from './PriceTrio'
import { SizeFields } from './SizeFields'
import { TargetFields } from './TargetFields'
import { TicketTop } from './TicketTop'
import styles from './TicketPanel.module.css'

interface TicketPanelProps {
  readonly symbol: string
  readonly session: TicketSession
  readonly route: Route
  readonly entry: Entry
  readonly followed: Parameters<typeof BuyBar>[0]['followed']
  readonly onChart: () => void
}

/** The contract's quote and the limit price of the ticket, or why there is none. */
function priced(ticket: Ticket, contract: Contract | null) {
  const option = contract?.option ?? null
  const limit = option === null ? null : limitOf(ticket, option)
  return { option, price: limit !== null && 'price' in limit ? limit.price : null, problem: limit !== null && 'reason' in limit ? limit.reason : null }
}

/** Everything to buy one contract: side, strike, price, size, target, the checks, and the BUY button. The engine checks every field again when it is sent. */
export function TicketPanel({ symbol, session, route, entry, followed, onChart }: TicketPanelProps) {
  const { contract, ticket, built, check, buy, flow, dispatch } = session
  const { option, price, problem } = priced(ticket, contract)
  const summary = check.status === 'ready' ? check.result.summary : null
  return (
    <div className={styles.wrap}>
      <Panel title="Order ticket" headerRight={<span>BUY</span>} className={styles.panel} bodyClassName={styles.body}>
        <div className={styles.scroll}>
          <TicketTop contract={contract} symbol={symbol} strike={ticket.strike} right={ticket.right} delta={ticket.delta} onRight={(right) => { dispatch({ kind: 'right', right }) }} onDelta={(d) => { session.pick(d) }} onChart={onChart} />
          <PriceTrio option={option} entry={price} entryKey={ticket.entry} summary={summary} />
          <EntryPicker option={option} ticket={ticket} problem={problem} dispatch={dispatch} />
          <div className={styles.pair}>
            <SizeFields ticket={ticket} summary={summary} dispatch={dispatch} />
            <TargetFields ticket={ticket} summary={summary} dispatch={dispatch} />
          </div>
          <ChecksList state={check} old={session.old} />
        </div>
        <BuyBar buy={buy} flow={flow} route={route} entry={entry} quick={ticket.quick} followed={followed} lock={session.lock}
          reason={contract === null || built.ok ? null : built.reason} onQuick={(on) => { dispatch({ kind: 'quick', on }) }} />
      </Panel>
    </div>
  )
}
