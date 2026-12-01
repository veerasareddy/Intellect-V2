import type { Preflight } from '@/data/manual'
import { Bar } from '@/shared/Bar'
import { formatMoney } from '@/shared/money'
import { dollars } from '../logic/format'
import { CAPITAL_PRESETS, QTY_PRESETS, type Ticket, type TicketAction } from '../logic/ticket'
import type { PreflightState } from '../usePreflight'
import parts from './TicketParts.module.css'
interface SizeProps { readonly ticket: Ticket; readonly currency: string; readonly state: PreflightState; readonly dispatch: (a: TicketAction) => void; readonly capitalProblem: boolean }
const resolvedOf = (s: PreflightState): Preflight['resolved'] | null => (s.status === 'ready' ? s.result.resolved : null)
/**
 * How much to spend: the capital for this ticket, and how many contracts it buys. In automatic mode the engine works the quantity
 * out, exactly, and rounds down so the cost never goes over the capital. One tap sets a common capital or quantity.
 */
export function SizeFields({ ticket, currency, state, dispatch, capitalProblem }: SizeProps) {
  const r = resolvedOf(state)
  const capital = Number(ticket.capital)
  const used = r && capital > 0 ? (Number(r.cost) / capital) * 100 : 0
  return (
    <div className={parts.section}>
      <span className={parts.label}>Size</span>
      <label className={parts.row}><span className={parts.hint}>Capital ({currency})</span><input className={parts.input} inputMode="decimal" value={ticket.capital} aria-invalid={capitalProblem} aria-label="Capital" onChange={(e) => { dispatch({ kind: 'capital', text: e.target.value }) }} /></label>
      <div className={parts.row} role="group" aria-label="Capital presets">
        {CAPITAL_PRESETS.map((c) => <button key={c} type="button" className={parts.chip} aria-pressed={Number(ticket.capital) === c} onClick={() => { dispatch({ kind: 'capital', text: String(c) }) }}>{formatMoney(c, null, { whole: true })}</button>)}
      </div>
      <div className={parts.row} role="group" aria-label="Quantity">
        <button type="button" className={parts.chip} aria-pressed={ticket.qtyMode === 'AUTO'} onClick={() => { dispatch({ kind: 'qtyMode', mode: 'AUTO' }) }}>AUTO</button>
        {QTY_PRESETS.map((q) => <button key={q} type="button" className={parts.chip} aria-pressed={ticket.qtyMode === 'MAN' && Number(ticket.qty) === q} onClick={() => { dispatch({ kind: 'qty', text: String(q) }) }}>{q}</button>)}
        {ticket.qtyMode === 'MAN' ? <input className={parts.input} inputMode="numeric" aria-label="Quantity" value={ticket.qty} onChange={(e) => { dispatch({ kind: 'qty', text: e.target.value }) }} /> : null}
      </div>
      {r ? (
        <>
          <p className={parts.hint} aria-live="polite"><strong>{r.qty}</strong> {r.qty === 1 ? 'contract' : 'contracts'} at {dollars(r.price, currency)} · cost <strong>{dollars(r.cost, currency)}</strong>{r.left_over === null ? '' : ` · ${dollars(r.left_over, currency)} left over`}{r.capped ? ' · capped at the maximum quantity' : ''}</p>
          <p className={parts.hint}>Per contract: {dollars(r.one_contract, currency)}</p>
          <Bar pct={used} tone={used > 100 ? 'bad' : 'gold'} />
        </>
      ) : null}
    </div>
  )
}
