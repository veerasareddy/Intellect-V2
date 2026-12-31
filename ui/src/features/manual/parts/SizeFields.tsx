import type { Preflight } from '@/contract/types'
import { money } from '@/shared/positions/words'
import { QTY_PRESETS, type Ticket, type TicketAction } from '../logic/ticket'
import parts from './TicketParts.module.css'

interface SizeProps { readonly ticket: Ticket; readonly summary: Preflight['summary'] | null; readonly dispatch: (a: TicketAction) => void }

/** How many contracts, and what the engine says they cost. */
export function SizeFields({ ticket, summary, dispatch }: SizeProps) {
  return (
    <div className={parts.section}>
      <span className={parts.label}>Size</span>
      <div className={parts.row} role="group" aria-label="Quantity">
        <button type="button" className={parts.chip} disabled>AUTO</button>
        {QTY_PRESETS.map((q) => <button key={q} type="button" className={parts.chip} aria-pressed={Number(ticket.qty) === q} onClick={() => { dispatch({ kind: 'qty', text: String(q) }) }}>{q}</button>)}
        <input className={parts.input} inputMode="numeric" aria-label="Quantity" value={ticket.qty} onChange={(e) => { dispatch({ kind: 'qty', text: e.target.value }) }} />
      </div>
      <p className={parts.hint}>A quantity worked out from a capital (AUTO) is not available yet.</p>
      {summary ? <p className={parts.hint} aria-live="polite">Cost <strong>{money(summary.cost)}</strong> · per contract {money(summary.one_contract)}</p> : null}
    </div>
  )
}
