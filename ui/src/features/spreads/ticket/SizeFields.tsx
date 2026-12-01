import type { SpreadPreflight, SpreadSetup } from '@/data/spreads'
import { formatMoney } from '@/shared/money'
import { spreadCount } from '../logic/format'
import { sizeProblem, type SizeMode, type TicketForm } from '../logic/ticketForm'
import styles from './Section.module.css'
interface Props { readonly setup: SpreadSetup; readonly form: TicketForm; readonly result: SpreadPreflight | null; readonly currency: string; readonly onChange: (patch: Partial<TicketForm>) => void }
const MODES: readonly { key: SizeMode; text: string }[] = [{ key: 'AMOUNT', text: 'My amount' }, { key: 'MAN', text: 'Number of spreads' }, { key: 'AUTO', text: 'Wealth plan' }]
const ABOUT: Readonly<Record<SizeMode, string>> = {
  AMOUNT: 'The most you are willing to lose on this spread. The engine buys as many spreads as fit inside it, rounding down.',
  MAN: 'Exactly this many spreads. The engine shows what they can lose.',
  AUTO: 'Sized from the capital of the wealth plan you pick, rounding down.',
}
function Outcome({ result, currency, form }: { result: SpreadPreflight | null; currency: string; form: TicketForm }) {
  const r = result?.resolved
  if (!r) return null
  const capped = r.capped ? ' Cut down to the most allowed in one order.' : ''
  const left = r.left_over === null || r.left_over < 0 ? '' : `, ${formatMoney(r.left_over, currency)} of your ${form.sizeMode === 'AMOUNT' ? 'amount' : 'plan capital'} left over`
  return <p className={styles.hint} role="status"><strong>{spreadCount(r.qty)}</strong> · can lose {formatMoney(r.max_loss, currency)}{left}.{capped}</p>
}
/** How much to trade: the dollars you will risk, a number of spreads, or the wealth plan. The engine turns the choice into a quantity and shows what it risks. */
export function SizeFields({ setup, form, result, currency, onChange }: Props) {
  const problem = sizeProblem(form)
  return (
    <div className={styles.section}>
      <h3 className={styles.title}>4 · How much?</h3>
      <div className={styles.chips} role="group" aria-label="Size by">{MODES.map((m) => <button key={m.key} type="button" className={styles.chip} aria-pressed={form.sizeMode === m.key} onClick={() => { onChange({ sizeMode: m.key }) }}>{m.text}</button>)}</div>
      {form.sizeMode === 'AMOUNT' ? (
        <>
          <div className={styles.chips} role="group" aria-label="Amount presets">{setup.sizing.amounts.map((a) => <button key={a} type="button" className={styles.chip} aria-pressed={form.amount === String(a)} onClick={() => { onChange({ amount: String(a) }) }}>{formatMoney(a, currency, { whole: true })}</button>)}</div>
          <input className={styles.input} inputMode="decimal" aria-label={`Most you are willing to lose, in ${currency}`} placeholder={`Amount to risk (${currency})`} value={form.amount} onChange={(e) => { onChange({ amount: e.target.value.trim() }) }} />
        </>
      ) : null}
      {form.sizeMode === 'MAN' ? (
        <>
          <div className={styles.chips} role="group" aria-label="Quantity presets">{setup.sizing.quantities.map((q) => <button key={q} type="button" className={styles.chip} aria-pressed={form.qty === String(q)} onClick={() => { onChange({ qty: String(q) }) }}>{q}</button>)}</div>
          <input className={styles.input} inputMode="numeric" aria-label="Number of spreads" value={form.qty} onChange={(e) => { onChange({ qty: e.target.value.trim() }) }} />
        </>
      ) : null}
      {form.sizeMode === 'AUTO' ? <select className={styles.select} aria-label="Wealth plan" value={form.plan} onChange={(e) => { onChange({ plan: e.target.value }) }}>{setup.wealth_plans.map((p) => <option key={p.plan} value={p.plan}>{p.plan}{p.active ? ' (active)' : ''}</option>)}</select> : null}
      <p className={styles.hint}>{ABOUT[form.sizeMode]}</p>
      {problem ? <p className={styles.problem} role="status">{problem}</p> : <Outcome result={result} currency={currency} form={form} />}
      {form.sizeMode === 'AUTO' ? null : (
        <label className={styles.field}><span className={styles.label}>The result counts toward wealth plan</span><select className={styles.select} value={form.plan} onChange={(e) => { onChange({ plan: e.target.value }) }}>{setup.wealth_plans.map((p) => <option key={p.plan} value={p.plan}>{p.plan}{p.active ? ' (active)' : ''}</option>)}</select></label>
      )}
    </div>
  )
}
