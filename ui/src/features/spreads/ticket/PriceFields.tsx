import type { SpreadPreflight } from '@/data/spreads'
import { formatMoney } from '@/shared/money'
import { stepPrice } from '../logic/price'
import type { TicketForm } from '../logic/ticketForm'
import styles from './Section.module.css'
import local from './PriceFields.module.css'
interface Props { readonly form: TicketForm; readonly result: SpreadPreflight | null; readonly currency: string; readonly onChange: (patch: Partial<TicketForm>) => void }
/**
 * The net price of the whole combo. The big number is what the engine will send; the arrows step it by ticks (which makes it a custom
 * price), and Natural and Mid jump to the market's own prices for the whole combo, kept live.
 */
export function PriceFields({ form, result, currency, onChange }: Props) {
  const r = result?.resolved ?? null
  const tick = result?.tick ?? 0.05
  const step = (n: number): void => { if (r) onChange({ priceMode: 'CUSTOM', customNet: stepPrice(form.priceMode === 'CUSTOM' ? form.customNet : String(r.net), tick, n, r.net) }) }
  return (
    <div className={styles.section}>
      <h3 className={styles.title}>3 · At what price?<small>{r ? (r.credit ? 'you collect a credit' : 'you pay a debit') : ''}</small></h3>
      <div className={local.price}>
        <button type="button" className={local.step} aria-label="Lower the price by one tick" disabled={!r} onClick={() => { step(-1) }}>−</button>
        <output className={local.value} aria-live="off">{r ? formatMoney(r.net, currency) : '—'}</output>
        <button type="button" className={local.step} aria-label="Raise the price by one tick" disabled={!r} onClick={() => { step(1) }}>+</button>
      </div>
      <div className={styles.chips} role="group" aria-label="Net price">
        <button type="button" className={styles.chip} aria-pressed={form.priceMode === 'NATURAL'} onClick={() => { onChange({ priceMode: 'NATURAL' }) }}>Natural{r ? ` ${formatMoney(r.natural, currency)}` : ''}</button>
        <button type="button" className={styles.chip} aria-pressed={form.priceMode === 'MID'} onClick={() => { onChange({ priceMode: 'MID' }) }}>Mid{r ? ` ${formatMoney(r.mid, currency)}` : ''}</button>
        <button type="button" className={styles.chip} aria-pressed={form.priceMode === 'CUSTOM'} onClick={() => { onChange({ priceMode: 'CUSTOM', customNet: form.customNet === '' && r ? String(r.net) : form.customNet }) }}>Custom</button>
      </div>
      {form.priceMode === 'CUSTOM' ? <input className={styles.input} inputMode="decimal" aria-label={`Net price in ${currency}`} placeholder={`Net price (${currency})`} value={form.customNet} onChange={(e) => { onChange({ customNet: e.target.value.trim() }) }} /> : null}
      <p className={styles.hint}>Natural crosses every leg and fills at once. Mid sits in the middle and may wait a moment as a working order, which you can change or cancel.</p>
    </div>
  )
}
