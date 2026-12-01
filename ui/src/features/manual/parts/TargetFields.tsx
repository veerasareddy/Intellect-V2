import type { PreflightState } from '../usePreflight'
import { dollars } from '../logic/format'
import { targetShown } from '../logic/targetShown'
import { TARGET_PRESETS, type Ticket, type TicketAction } from '../logic/ticket'
import parts from './TicketParts.module.css'
interface TargetProps { readonly ticket: Ticket; readonly currency: string; readonly state: PreflightState; readonly dispatch: (a: TicketAction) => void; readonly problem: boolean }
/** The sell order placed when the buy fills (TRG): by percent above the entry, or by the dollars to make. Whichever you type, the other shows what the engine worked out. Off means no sell order: you manage the position. */
export function TargetFields({ ticket, currency, state, dispatch, problem }: TargetProps) {
  const r = state.status === 'ready' ? state.result.resolved : null
  const shown = targetShown(ticket, r)
  return (
    <div className={parts.section}>
      <div className={parts.row}>
        <span className={parts.label}>Profit target</span>
        <button type="button" className={parts.chip} aria-pressed={ticket.targetOn} onClick={() => { dispatch({ kind: 'target', on: !ticket.targetOn }) }}>{ticket.targetOn ? 'TRG on' : 'TRG off'}</button>
      </div>
      {ticket.targetOn ? (
        <>
          <div className={parts.row} role="group" aria-label="Target percent">
            {TARGET_PRESETS.map((p) => <button key={p} type="button" className={parts.chip} aria-pressed={ticket.targetBy === 'pct' && Number(ticket.targetPct) === p} onClick={() => { dispatch({ kind: 'targetPct', text: String(p) }) }}>{p}%</button>)}
          </div>
          <div className={parts.row}>
            <label className={parts.row}><span className={parts.hint}>%</span><input className={parts.input} aria-label="Target percent" inputMode="decimal" value={shown.pct} aria-invalid={problem && ticket.targetBy === 'pct'} onChange={(e) => { dispatch({ kind: 'targetPct', text: e.target.value }) }} /></label>
            <label className={parts.row}><span className={parts.hint}>{currency === 'USD' ? '$' : currency}</span><input className={parts.input} aria-label="Target dollars" inputMode="decimal" value={shown.usd} placeholder="to make" aria-invalid={problem && ticket.targetBy === 'usd'} onChange={(e) => { dispatch({ kind: 'targetUsd', text: e.target.value }) }} /></label>
          </div>
          {r?.target_px ? <p className={parts.hint}>Sell at <strong>{dollars(r.target_px, currency)}</strong> · would earn <strong>{r.target_gain === null ? '—' : dollars(r.target_gain, currency)}</strong> · most you can lose <strong>{dollars(r.max_loss, currency)}</strong> (the premium)</p> : null}
        </>
      ) : <p className={parts.hint}>No sell order is placed. The position is yours to manage.</p>}
    </div>
  )
}
