import type { Manual, OptionView } from '@/data/manual'
import { Panel } from '@/shared/Panel'
import type { TicketSession } from '../useTicketSession'
import { BuyBar } from './BuyBar'
import styles from './TicketPanel.module.css'
import { ChecksList } from './ChecksList'
import { EntryPicker } from './EntryPicker'
import { SizeFields } from './SizeFields'
import { TargetFields } from './TargetFields'
import { PriceTrio } from './PriceTrio'
import { TicketTop } from './TicketTop'
/** Everything to buy one contract: side, strike, price, size, target, the checks, and the BUY button. The engine checks every field again when it is sent. */
const entryLabel = (entry: string, option: OptionView | null): string => (entry === 'CUSTOM' ? 'your price' : (option?.entry_prices.find((e) => e.key === entry)?.label ?? 'limit'))
/** `oldPrices`: the chart and the chain beside the ticket are the engine's, and the ticket is not yet. */
export function TicketPanel({ data, session, oldPrices, onChart }: { data: Manual; session: TicketSession; oldPrices: boolean; onChart: () => void }) {
  const { option, ticket, built, preflight, buy, flow, followed, dispatch } = session
  const problem = built.ok ? null : built.reason
  return (
    <div className={styles.wrap}>
    <Panel title="Order ticket" headerRight={<span>BUY</span>} className={styles.panel} bodyClassName={styles.body}>
      <div className={styles.scroll}>
      {oldPrices ? <p className={styles.old}>The prices in this ticket are old sample prices, not the ones in the option chain. The ticket moves to the engine in a later step.</p> : null}
      <TicketTop option={option} symbol={data.symbol} strike={ticket.strike} right={ticket.right} delta={ticket.delta} oldPrices={oldPrices} onRight={(right) => { dispatch({ kind: 'right', right }) }} onDelta={(d) => { session.pick(d) }} onChart={onChart} />
      <PriceTrio option={option} resolved={preflight.state.status === 'ready' ? preflight.state.result.resolved : null} currency={data.currency} market={ticket.type === 'MKT'} entryLabel={entryLabel(ticket.entry, option)} />
      <EntryPicker option={option} ticket={ticket} problem={problem} dispatch={dispatch} />
      <div className={styles.pair}>
      <SizeFields ticket={ticket} currency={data.currency} state={preflight.state} dispatch={dispatch} capitalProblem={problem?.startsWith('Enter the capital') === true} />
      <TargetFields ticket={ticket} currency={data.currency} state={preflight.state} dispatch={dispatch} problem={problem?.startsWith('Enter the target') === true} />
      </div>
      <ChecksList state={preflight.state} />
      </div>
      <BuyBar buy={buy} flow={flow} route={data.route} quick={ticket.quick} armWindowS={data.defaults.arm_window_s} followed={followed} reason={option === null ? null : problem} onQuick={(on) => { dispatch({ kind: 'quick', on }) }} />
    </Panel>
    </div>
  )
}
