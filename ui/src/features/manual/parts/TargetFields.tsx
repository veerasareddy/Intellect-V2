import type { Preflight } from '@/contract/types'
import { money, price } from '@/shared/positions/words'
import { share } from '../logic/request'
import { TARGET_PRESETS, type Ticket, type TicketAction } from '../logic/ticket'
import parts from './TicketParts.module.css'

interface TargetProps { readonly ticket: Ticket; readonly summary: Preflight['summary'] | null; readonly dispatch: (a: TicketAction) => void }

/** The sell order placed when the buy fills (TRG), by percent above the entry. Off means no sell order: you manage the position. */
export function TargetFields({ ticket, summary, dispatch }: TargetProps) {
  return (
    <div className={parts.section}>
      <div className={parts.row}>
        <span className={parts.label}>Profit target</span>
        <button type="button" className={parts.chip} aria-pressed={ticket.targetOn} onClick={() => { dispatch({ kind: 'target', on: !ticket.targetOn }) }}>{ticket.targetOn ? 'TRG on' : 'TRG off'}</button>
      </div>
      {ticket.targetOn ? (
        <>
          <div className={parts.row} role="group" aria-label="Target percent">
            {TARGET_PRESETS.map((p) => <button key={p} type="button" className={parts.chip} aria-pressed={Number(ticket.targetPct) === p} onClick={() => { dispatch({ kind: 'targetPct', text: String(p) }) }}>{p}%</button>)}
          </div>
          <div className={parts.row}>
            <label className={parts.row}><span className={parts.hint}>%</span><input className={parts.input} aria-label="Target percent" inputMode="decimal" value={ticket.targetPct} aria-invalid={ticket.targetPct !== '' && share(ticket.targetPct) === null} onChange={(e) => { dispatch({ kind: 'targetPct', text: e.target.value }) }} /></label>
          </div>
          <p className={parts.hint}>A target in dollars is not available yet.</p>
          {summary?.target_px ? <p className={parts.hint}>Sell at <strong>{price(summary.target_px)}</strong> · would earn <strong>{money(summary.target_gain)}</strong> · most you can lose <strong>{money(summary.max_loss)}</strong></p> : null}
        </>
      ) : <p className={parts.hint}>No sell order is placed. The position is yours to manage.</p>}
    </div>
  )
}
