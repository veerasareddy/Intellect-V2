import { formatMoney } from '@/shared/money'
import { awayText, stepPrice, toMicro } from '../logic/price'
import styles from './PriceControl.module.css'
interface Props {
  readonly label: string
  readonly text: string
  readonly tick: number
  readonly mid: number
  readonly natural: number
  readonly currency: string
  readonly onText: (text: string) => void
}
/**
 * A net price you can change on the spot: type it, step it by ticks, or jump to the market's mid or natural price for the whole combo, which
 * stay live while you edit. It only keeps the text readable; the engine checks the price against the width and the tick grid.
 */
export function PriceControl({ label, text, tick, mid, natural, currency, onText }: Props) {
  const typed = toMicro(text)
  const step = (n: number): void => { onText(stepPrice(text, tick, n, mid)) }
  return (
    <div className={styles.control}>
      <span className={styles.label}>{label}</span>
      <div className={styles.line}>
        <button type="button" className={styles.step} aria-label="Lower the price by one tick" onClick={() => { step(-1) }}>−</button>
        <input className={styles.input} inputMode="decimal" aria-label={`${label} in ${currency}`} aria-invalid={typed === null} value={text} onChange={(e) => { onText(e.target.value) }} />
        <button type="button" className={styles.step} aria-label="Raise the price by one tick" onClick={() => { step(1) }}>+</button>
      </div>
      <div className={styles.chips}>
        <button type="button" className={styles.chip} onClick={() => { onText(stepPrice(String(mid), tick, 0, mid)) }}>Mid {formatMoney(mid, currency)}</button>
        <button type="button" className={styles.chip} onClick={() => { onText(stepPrice(String(natural), tick, 0, natural)) }}>Natural {formatMoney(natural, currency)}</button>
        <button type="button" className={styles.chip} onClick={() => { step(-5) }}>−5 ticks</button>
        <button type="button" className={styles.chip} onClick={() => { step(5) }}>+5 ticks</button>
      </div>
      <p className={styles.gap}>{typed === null ? 'Type the net price, for example 1.20.' : `${awayText(typed / 1_000_000, mid, currency)}. Tick ${formatMoney(tick, currency)}.`}</p>
    </div>
  )
}
