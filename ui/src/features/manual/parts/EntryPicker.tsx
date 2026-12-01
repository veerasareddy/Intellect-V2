import type { OptionView } from '@/data/manual'
import type { Ticket, TicketAction } from '../logic/ticket'
import parts from './TicketParts.module.css'
const SHORT = { ASK: 'Ask', MID: 'Mid', BID: 'Bid', D5: '−5%', D10: '−10%', D15: '−15%' } as const
interface EntryProps { readonly option: OptionView | null; readonly ticket: Ticket; readonly problem: string | null; readonly dispatch: (a: TicketAction) => void }
/** How the entry is priced: the ask, the mid, or 5, 10 or 15 percent under the mid, a price typed by the owner, or at market. The engine moves a price onto the tick grid and says so. */
export function EntryPicker({ option, ticket, problem, dispatch }: EntryProps) {
  const market = ticket.type === 'MKT'
  return (
    <div className={parts.section}>
      <span className={parts.label}>Entry price</span>
      <div className={parts.row} role="group" aria-label="Entry price">
        {(option?.entry_prices ?? []).map((e) => (
          <button key={e.key} type="button" className={parts.chip} aria-pressed={!market && ticket.entry === e.key} disabled={market} onClick={() => { dispatch({ kind: 'entry', entry: e.key }) }} title={e.label} aria-label={`${e.price.toFixed(2)} ${e.label}`}>{e.price.toFixed(2)} <small>{SHORT[e.key]}</small></button>
        ))}
      </div>
      <div className={parts.row} role="group" aria-label="Order type">
        <button type="button" className={parts.chip} aria-pressed={!market} onClick={() => { dispatch({ kind: 'type', type: 'LMT' }) }}>LMT limit</button>
        <button type="button" className={parts.chip} aria-pressed={market} onClick={() => { dispatch({ kind: 'type', type: 'MKT' }) }}>MKT market</button>
        <input className={parts.input} aria-label="Custom entry price" placeholder="Custom price" inputMode="decimal" value={ticket.customPrice} disabled={market} aria-invalid={!market && ticket.entry === 'CUSTOM' && problem !== null}
          onFocus={() => { if (!market && ticket.customPrice !== '') dispatch({ kind: 'custom', text: ticket.customPrice }) }} onChange={(e) => { dispatch({ kind: 'custom', text: e.target.value }) }} />
      </div>
      {market ? <p className={parts.hint}>Priced at the ask when it is sent; the price can move before it fills.</p> : null}
    </div>
  )
}
