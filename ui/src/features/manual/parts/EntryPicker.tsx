import type { ChainOption } from '@/contract/types'
import { written } from '@/shared/decimal'
import type { Ticket, TicketAction } from '../logic/ticket'
import parts from './TicketParts.module.css'

const PRICES = [['ASK', 'Ask', 'ask'], ['MID', 'Mid', 'mid'], ['BID', 'Bid', 'bid']] as const

interface EntryProps { readonly option: ChainOption | null; readonly ticket: Ticket; readonly problem: string | null; readonly dispatch: (a: TicketAction) => void }

/** How the entry is priced: the ask, the mid or the bid of the chain, or a price typed by the owner. Every entry is a limit order. */
export function EntryPicker({ option, ticket, problem, dispatch }: EntryProps) {
  return (
    <div className={parts.section}>
      <span className={parts.label}>Entry price</span>
      <div className={parts.row} role="group" aria-label="Entry price">
        {PRICES.map(([key, word, field]) => (
          <button key={key} type="button" className={parts.chip} aria-pressed={ticket.entry === key} disabled={(option?.[field] ?? null) === null} onClick={() => { dispatch({ kind: 'entry', entry: key }) }}>{written(option?.[field] ?? null)} <small>{word}</small></button>
        ))}
        <input className={parts.input} aria-label="Custom entry price" placeholder="Custom price" inputMode="decimal" value={ticket.customPrice} aria-invalid={ticket.entry === 'CUSTOM' && problem !== null}
          onFocus={() => { if (ticket.customPrice !== '') dispatch({ kind: 'custom', text: ticket.customPrice }) }} onChange={(e) => { dispatch({ kind: 'custom', text: e.target.value }) }} />
      </div>
      <p className={parts.hint}>Limit orders only. The prices 5, 10 and 15 percent under the mid are not available yet.</p>
    </div>
  )
}
